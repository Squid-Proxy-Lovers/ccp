"""Exercise artifact integrity, publication recovery, and the actual installer."""

import fcntl
import hashlib
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest.mock import patch

import tomllib
from managed_bundle_tests import ManagedBundleTests as ManagedBundleTests
from managed_install_tests import ManagedInstallTests as ManagedInstallTests
from managed_install_tests import ManagedOperationalTests as ManagedOperationalTests
from managed_update_tests import ManagedNetworkTests as ManagedNetworkTests
from managed_update_tests import ManagedUpdateTests as ManagedUpdateTests

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
SPEC = importlib.util.spec_from_file_location("nightly", ROOT / "scripts/nightly.py")
nightly = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(nightly)
SHA = "a" * 40
TAG = "nightly-2026-10-12-" + SHA[:12]


def release(sha=SHA, *, draft=False, tag=TAG, published="2026-10-12T06:40:00Z"):
    return {
        "tag_name": tag,
        "target_commitish": sha,
        "draft": draft,
        "prerelease": True,
        "published_at": published,
    }


class PublicationTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.dist = Path(self.directory.name)
        for name in nightly.ASSETS:
            (self.dist / name).write_bytes(name.encode())
        nightly.prepare(self.dist, SHA)
        (self.dist / "ccp-provenance.json").write_text("fixture boundary bundle")
        self.calls = []

    def publish(self, *, releases=(), failure=(), revision=SHA, ancestor=False):
        # ARG001: the fake mirrors nightly.run's keyword interface.
        def command(*args, capture=False, check=True):  # noqa: ARG001
            self.calls.append(args)
            if failure and args[: len(failure)] == failure:
                raise subprocess.CalledProcessError(1, args)
            output = ""
            code = 0
            if args[:2] == ("gh", "api"):
                output = json.dumps([list(releases)])
            elif args[:3] == ("docker", "image", "inspect"):
                output = revision
            elif args[:2] == ("git", "merge-base"):
                code = 0 if ancestor else 1
            return subprocess.CompletedProcess(args, code, stdout=output)

        with (
            patch.dict(
                os.environ,
                GITHUB_SHA=SHA,
                GITHUB_REPOSITORY="Squid-Proxy-Lovers/ccp",
                GITHUB_REF="refs/heads/main",
                GITHUB_EVENT_NAME="schedule",
            ),
            patch.object(nightly, "run", side_effect=command),
            patch.object(nightly.release_contract.subprocess, "run") as provenance,
            patch.object(nightly, "datetime") as clock,
        ):
            clock.now.return_value = datetime(2026, 10, 12, tzinfo=timezone.utc)
            nightly.publish(self.dist, self.dist / "image.tar.gz")
            self.assertEqual(provenance.call_count, 1)

    def test_missing_platform_prevents_packaging(self):
        (self.dist / "ccp-server-darwin-aarch64").unlink()
        with self.assertRaisesRegex(ValueError, "Missing"):
            nightly.prepare(self.dist, SHA)

    def test_changed_artifact_cannot_be_published(self):
        (self.dist / "ccp-mcp.tar.gz").write_bytes(b"different commit")
        with self.assertRaisesRegex(ValueError, "Invalid release artifact"):
            self.publish()
        self.assertEqual(self.calls, [])

    def test_publication_requires_exact_producer_platforms_and_assets(self):
        path = self.dist / nightly.release_contract.MANIFEST
        original = json.loads(path.read_bytes())
        for change in ("order", "platform", "extra-asset", "missing-asset"):
            data = json.loads(json.dumps(original))
            if change == "order":
                data["platforms"].reverse()
            elif change == "platform":
                data["platforms"].append("freebsd-x86_64")
            elif change == "extra-asset":
                data["artifacts"]["release-notes.txt"] = {"size": 1, "sha256": "a" * 64}
            else:
                del data["artifacts"]["ccp-server-linux-x86_64"]
            path.write_text(json.dumps(data))
            names = (*nightly.ASSETS, "build-info.json", nightly.release_contract.MANIFEST)
            (self.dist / "SHA256SUMS").write_text(
                "".join(f"{nightly.digest(self.dist / name)}  {name}\n" for name in names)
            )
            reason = (
                "Producer release platforms differ"
                if change in ("order", "platform")
                else "Producer release artifacts differ"
            )
            with (
                self.subTest(change=change),
                self.assertRaisesRegex(ValueError, "^" + reason + "$"),
            ):
                self.publish()
            self.assertEqual(self.calls, [])

    def test_complete_assets_and_pinned_image_precede_release_visibility(self):
        self.publish()
        create = next(call for call in self.calls if call[:3] == ("gh", "release", "create"))
        self.assertIn("--draft", create)
        self.assertIn("--prerelease", create)
        self.assertIn("--latest=false", create)
        self.assertEqual(create[create.index("--target") + 1], SHA)
        upload = next(call for call in self.calls if call[:3] == ("gh", "release", "upload"))
        self.assertIn(str(self.dist / "ccp-mcp.tar.gz"), upload)
        self.assertIn(str(self.dist / "SHA256SUMS"), upload)
        edit = next(call for call in self.calls if call[:3] == ("gh", "release", "edit"))
        pushes = [call for call in self.calls if call[:2] == ("docker", "push")]
        self.assertLess(self.calls.index(upload), self.calls.index(edit))
        self.assertLess(self.calls.index(pushes[0]), self.calls.index(edit))
        self.assertGreater(self.calls.index(pushes[-1]), self.calls.index(edit))
        self.assertTrue(pushes[-1][-1].endswith(":nightly"))
        self.assertFalse(any(":latest" in str(call) for call in self.calls))

    def test_upload_or_image_failure_keeps_release_hidden(self):
        for failure in (("gh", "release", "upload"), ("docker", "push")):
            with self.subTest(failure=failure):
                self.calls.clear()
                with self.assertRaises(subprocess.CalledProcessError):
                    self.publish(failure=failure)
                self.assertFalse(any(call[:3] == ("gh", "release", "edit") for call in self.calls))
                self.assertFalse(any(call[-1].endswith(":nightly") for call in self.calls))

    def test_release_failure_does_not_move_alias(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.publish(failure=("gh", "release", "edit"))
        self.assertFalse(any(call[-1].endswith(":nightly") for call in self.calls))

    def test_published_release_is_reused_and_alias_can_be_repaired(self):
        self.publish(releases=(release(),))
        self.assertFalse(any(call[:2] == ("gh", "release") for call in self.calls))
        self.assertIn(("docker", "pull", f"ghcr.io/squid-proxy-lovers/ccp:{TAG}"), self.calls)
        self.assertEqual(
            self.calls[-1], ("docker", "push", "ghcr.io/squid-proxy-lovers/ccp:nightly")
        )

    def test_old_successful_rerun_does_not_rewind_alias(self):
        newer = release(
            "b" * 40, tag="nightly-2026-10-13-" + "b" * 12, published="2026-10-13T06:40:00Z"
        )
        self.publish(releases=(release(), newer))
        self.assertEqual(len(self.calls), 1)

    def test_partial_draft_resumes_without_recreating_release(self):
        self.publish(releases=(release(draft=True),))
        self.assertFalse(any(call[:3] == ("gh", "release", "create") for call in self.calls))
        upload = next(call for call in self.calls if call[:3] == ("gh", "release", "upload"))
        self.assertIn("--clobber", upload)
        self.assertTrue(any(call[:3] == ("gh", "release", "edit") for call in self.calls))

    def test_alias_failure_leaves_published_release_recoverable(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.publish(failure=("docker", "push", "ghcr.io/squid-proxy-lovers/ccp:nightly"))
        self.assertTrue(any(call[:3] == ("gh", "release", "edit") for call in self.calls))
        self.calls.clear()
        self.publish(releases=(release(),))
        self.assertFalse(any(call[:2] == ("gh", "release") for call in self.calls))
        self.assertEqual(
            self.calls[-1], ("docker", "push", "ghcr.io/squid-proxy-lovers/ccp:nightly")
        )

    def test_old_queued_commit_cannot_replace_newer_nightly(self):
        newer = release("b" * 40, tag="nightly-2026-10-13-" + "b" * 12)
        self.publish(releases=(newer,), ancestor=True)
        self.assertEqual([call[0] for call in self.calls], ["gh", "git"])

    def test_wrong_image_commit_prevents_release_creation(self):
        with self.assertRaisesRegex(ValueError, "Container image"):
            self.publish(revision="b" * 40)
        self.assertFalse(any(call[:2] == ("gh", "release") for call in self.calls))

    def test_pull_requests_cannot_invoke_publisher(self):
        with (
            patch.dict(
                os.environ,
                GITHUB_SHA=SHA,
                GITHUB_REPOSITORY="owner/repo",
                GITHUB_REF="refs/pull/10/merge",
                GITHUB_EVENT_NAME="pull_request",
            ),
            self.assertRaisesRegex(ValueError, "scheduled/manual main"),
        ):
            nightly.publish(self.dist, self.dist / "image.tar.gz")

    def test_missing_or_failed_provenance_prevents_every_publication_call(self):
        with (
            patch.dict(
                os.environ,
                GITHUB_SHA=SHA,
                GITHUB_REPOSITORY="Squid-Proxy-Lovers/ccp",
                GITHUB_REF="refs/heads/main",
                GITHUB_EVENT_NAME="schedule",
            ),
            patch.object(nightly, "run") as publisher,
            patch.object(
                nightly.release_contract.subprocess,
                "run",
                side_effect=FileNotFoundError("verifier unavailable"),
            ),
            self.assertRaises(ValueError),
        ):
            nightly.publish(self.dist, self.dist / "image.tar.gz")
        publisher.assert_not_called()
        (self.dist / "ccp-provenance.json").unlink()
        with self.assertRaises(OSError):
            self.publish()
        self.assertEqual(self.calls, [])

    def test_fork_cannot_publish_under_the_official_contract(self):
        with (
            patch.dict(
                os.environ,
                GITHUB_SHA=SHA,
                GITHUB_REPOSITORY="someone/fork",
                GITHUB_REF="refs/heads/main",
                GITHUB_EVENT_NAME="schedule",
            ),
            patch.object(nightly, "run") as command,
            self.assertRaisesRegex(ValueError, "official repository"),
        ):
            nightly.publish(self.dist, self.dist / "image.tar.gz")
        command.assert_not_called()


class ReleaseContractTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.dist = Path(self.directory.name)
        self.contract = nightly.release_contract
        for name in nightly.ASSETS:
            (self.dist / name).write_bytes((name + "-exact-source").encode())
        nightly.prepare(self.dist, SHA)
        (self.dist / self.contract.PROVENANCE).write_bytes(b"fixture verifier boundary")
        self.raw = (self.dist / self.contract.MANIFEST).read_bytes()
        self.manifest = self.contract.decode(self.raw)
        self.version = tomllib.loads((ROOT / "crates/client/Cargo.toml").read_text())["package"][
            "version"
        ]
        self.tag = f"v{self.version}"
        self.channel = "rc" if "-rc." in self.version else "stable"

    def future_manifest(self):
        data = json.loads(self.raw)
        data["platforms"].append("freebsd-x86_64")
        item = {"size": 1, "sha256": "a" * 64}
        data["artifacts"]["ccp-client-freebsd-x86_64.exe"] = item
        data["artifacts"]["release-notes.txt"] = item
        return data

    def pre_compatibility_output(self, root=ROOT):
        # Independent reconstruction of 2b945c1's inventory and encoding rules.
        platforms = ["linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64"]
        assets = [
            f"ccp-{binary}-{platform}" for platform in platforms for binary in ("client", "server")
        ] + ["ccp-mcp.tar.gz"]
        toolchain = re.search(
            r'^channel\s*=\s*"([^"]+)"', (root / "rust-toolchain.toml").read_text(), re.M
        ).group(1)
        build = {
            "source_sha": SHA,
            "rust_toolchain": toolchain,
            "platforms": platforms,
            "artifacts": assets,
        }
        output = {"build-info.json": (json.dumps(build, indent=2) + "\n").encode()}
        numbers = {
            "native_wire": ("crates/protocol/src/lib.rs", "PROTOCOL_VERSION"),
            "workspace_api": ("crates/protocol/src/workspace.rs", "API_VERSION"),
            "client_profile_read_min": (
                "crates/client/src/workspace/store.rs",
                "PROFILE_MIN_FORMAT",
            ),
            "client_profile_write": ("crates/client/src/workspace/store.rs", "PROFILE_FORMAT"),
            "server_schema_write": ("crates/server/src/init.rs", "SCHEMA_VERSION"),
        }
        bodies = {name: (self.dist / name).read_bytes() for name in assets}
        bodies.update(output)
        manifest = {
            "format": 1,
            "repository": "Squid-Proxy-Lovers/ccp",
            "source_sha": SHA,
            "package_version": self.contract.source_version(root),
            "platforms": platforms,
            "contracts": {
                key: self.contract.source_number(root, *source) for key, source in numbers.items()
            },
            "artifacts": {
                name: {"size": len(body), "sha256": hashlib.sha256(body).hexdigest()}
                for name, body in bodies.items()
            },
        }
        output["ccp-release.json"] = (
            json.dumps(manifest, sort_keys=True, indent=2) + "\n"
        ).encode()
        bodies["ccp-release.json"] = output["ccp-release.json"]
        output["SHA256SUMS"] = "".join(
            f"{hashlib.sha256(body).hexdigest()}  {name}\n" for name, body in bodies.items()
        ).encode()
        return output

    def prepare_legacy_inventory(self, root=ROOT):
        # Retain the original byte-identity regression for the old producer inventory.
        platforms = ("linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64")
        assets = tuple(
            f"ccp-{binary}-{platform}" for platform in platforms for binary in ("client", "server")
        ) + ("ccp-mcp.tar.gz",)
        with (
            patch.object(nightly, "ROOT", root),
            patch.object(nightly, "PLATFORMS", platforms),
            patch.object(nightly, "ASSETS", assets),
            patch.object(self.contract, "PLATFORMS", platforms),
            patch.object(self.contract, "ASSETS", (*assets, "build-info.json")),
            patch.object(sys.modules[self.contract.decode.__module__], "PLATFORMS", platforms),
            patch.object(
                sys.modules[self.contract.decode.__module__], "ASSETS", (*assets, "build-info.json")
            ),
        ):
            nightly.prepare(self.dist, SHA)

    def test_producer_bytes_match_pre_forward_compatibility_output(self):
        self.prepare_legacy_inventory()
        for name, expected in self.pre_compatibility_output().items():
            with self.subTest(name=name):
                self.assertEqual((self.dist / name).read_bytes(), expected)

    def test_producer_byte_identity_survives_package_and_contract_version_bumps(self):
        source = self.dist / "release-source"
        files = {
            "crates/client/Cargo.toml",
            "crates/server/Cargo.toml",
            "crates/protocol/Cargo.toml",
            "crates/update/Cargo.toml",
            "mcp/pyproject.toml",
            "rust-toolchain.toml",
            "crates/protocol/src/lib.rs",
            "crates/protocol/src/workspace.rs",
            "crates/client/src/workspace/store.rs",
            "crates/server/src/init.rs",
        }
        for name in files:
            target = source / name
            target.parent.mkdir(parents=True, exist_ok=True)
            raw = (ROOT / name).read_text()
            if name.endswith("Cargo.toml") or name == "mcp/pyproject.toml":
                # Rust and Python spell release candidates differently.
                raw = re.sub(r'^version = "[^"]+"$', 'version = "0.3.0"', raw, flags=re.M)
            raw = re.sub(
                r"(const (?:PROTOCOL_VERSION|API_VERSION|PROFILE_MIN_FORMAT|PROFILE_FORMAT|SCHEMA_VERSION): u32 = )([0-9]+)",
                lambda match: match[1] + str(int(match[2]) + 1),
                raw,
            )
            target.write_text(raw)
        self.prepare_legacy_inventory(source)
        self.assertEqual(
            self.contract.decode((self.dist / self.contract.MANIFEST).read_bytes()).package_version,
            "0.3.0",
        )
        for name, expected in self.pre_compatibility_output(source).items():
            with self.subTest(name=name):
                self.assertEqual((self.dist / name).read_bytes(), expected)

    def test_packaged_windows_client_verifies_and_remains_opaque_to_an_older_consumer(self):
        name = "ccp-client-windows-x86_64.exe"
        self.assertIn(name, nightly.ASSETS)
        self.assertNotIn("ccp-server-windows-x86_64.exe", self.manifest.artifacts)
        self.assertIn(name, (self.dist / "SHA256SUMS").read_text())
        nightly.verify(self.dist, SHA)
        with patch.object(self.contract.subprocess, "run"):
            result = self.contract.verify(self.dist, self.channel, self.tag, "windows-x86_64")
        self.assertEqual(result.client_assets("windows-x86_64")[0], name)
        platforms = tuple(p for p in self.contract.PLATFORMS if p != "windows-x86_64")
        assets = tuple(a for a in self.contract.ASSETS if a != name)
        with (
            patch.object(self.contract, "PLATFORMS", platforms),
            patch.object(self.contract, "ASSETS", assets),
            patch.object(sys.modules[self.contract.decode.__module__], "PLATFORMS", platforms),
            patch.object(sys.modules[self.contract.decode.__module__], "ASSETS", assets),
            patch.object(self.contract.subprocess, "run"),
        ):
            older = self.contract.verify(self.dist, self.channel, self.tag, "linux-x86_64")
            self.assertEqual(older.value(), self.manifest.value())
            self.assertNotIn(name, older.artifacts)
            self.assertIn(name, older.unknown_artifacts)
            with self.assertRaisesRegex(ValueError, "Unsupported client platform"):
                older.client_assets("windows-x86_64")
        data = json.loads(self.raw)
        data["artifacts"][name] = {"url": "https://untrusted.invalid/windows"}
        with self.assertRaisesRegex(ValueError, "Invalid release fields"):
            self.contract.decode(json.dumps(data).encode())

    def test_future_client_only_platform_and_assets_verify_for_every_known_platform(self):
        data = self.future_manifest()
        raw = json.dumps(data).encode()
        (self.dist / self.contract.MANIFEST).write_bytes(raw)
        for platform in self.contract.PLATFORMS:
            with (
                self.subTest(platform=platform),
                patch.object(self.contract.subprocess, "run") as proof,
            ):
                result = self.contract.verify(self.dist, "nightly", TAG, platform)
                self.assertEqual(result.value(), data)
                self.assertEqual(proof.call_count, 1)
        with (
            patch.object(self.contract.subprocess, "run") as proof,
            self.assertRaisesRegex(ValueError, "^Unsupported client platform$"),
        ):
            self.contract.verify(self.dist, "nightly", TAG, "freebsd-x86_64")
        proof.assert_not_called()

    def test_checkout_cli_preserves_future_platforms_in_verified_output(self):
        data = self.future_manifest()
        (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
        with (
            patch.object(
                sys,
                "argv",
                [
                    "release_contract.py",
                    "--directory",
                    str(self.dist),
                    "--channel",
                    "nightly",
                    "--tag",
                    TAG,
                    "--platform",
                    "linux-x86_64",
                ],
            ),
            patch.object(self.contract.subprocess, "run"),
            patch("builtins.print") as output,
        ):
            self.contract.main()
        self.assertEqual(json.loads(output.call_args.args[0]), data)

    def test_future_manifest_keeps_provenance_source_and_version_policy_strict(self):
        data = self.future_manifest()
        path = self.dist / self.contract.MANIFEST
        path.write_text(json.dumps(data))
        with (
            patch.object(self.contract.subprocess, "run", side_effect=FileNotFoundError),
            self.assertRaisesRegex(ValueError, "provenance"),
        ):
            self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")
        for channel, tag, reason in (
            ("stable", "v0.2.0", "Tag and package version differ"),
            ("nightly", TAG.replace("a" * 12, "b" * 12), "Nightly tag and source differ"),
            ("custom", TAG, "Unsupported release channel"),
        ):
            with (
                self.subTest(channel=channel),
                patch.object(self.contract.subprocess, "run") as proof,
                self.assertRaisesRegex(ValueError, "^" + reason + "$"),
            ):
                self.contract.verify(self.dist, channel, tag, "linux-x86_64")
            proof.assert_not_called()
        for key, value, reason in (
            ("repository", "attacker/repo", "Unexpected release source"),
            ("source_sha", "b" * 40, "Nightly tag and source differ"),
            ("package_version", "malformed", "Invalid release identity"),
        ):
            path.write_text(json.dumps({**data, key: value}))
            with (
                self.subTest(key=key),
                patch.object(self.contract.subprocess, "run") as proof,
                self.assertRaisesRegex(ValueError, "^" + reason + "$"),
            ):
                self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")
            proof.assert_not_called()

    def test_future_asset_payloads_are_opaque_and_never_verified_as_installable_files(self):
        future = "ccp-client-freebsd-x86_64.exe"
        for payload in (
            {"size": self.contract.MAX_ARTIFACT + 1, "sha256": "a" * 64},
            {"size": 0, "sha256": "a" * 64},
            {"url": "https://attacker.invalid/client", "signature": {"future-format": 2}},
            {"size": "unknown", "sha256": None, "url": "file:///outside"},
            None,
        ):
            data = self.future_manifest()
            data["artifacts"][future] = payload
            (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
            with (
                self.subTest(payload=payload),
                patch.object(self.contract.subprocess, "run") as proof,
            ):
                manifest = self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")
                self.assertEqual(manifest.value(), data)
                self.assertNotIn(future, manifest.artifacts)
                self.assertEqual(proof.call_count, 1)
                with self.assertRaisesRegex(ValueError, "^Unexpected release artifact$"):
                    manifest.verify_files(self.dist, (future,))

    def test_known_asset_payloads_and_format_one_envelope_remain_strict(self):
        for name in self.contract.ASSETS:
            for payload, reason in (
                ({"size": 0, "sha256": "a" * 64}, "Release integer out of bounds"),
                (
                    {"size": self.contract.MAX_ARTIFACT + 1, "sha256": "a" * 64},
                    "Release integer out of bounds",
                ),
                (
                    {"size": 1, "sha256": "a" * 64, "url": "https://attacker.invalid"},
                    "Invalid release fields",
                ),
                ({"size": 1, "sha256": "a" * 64, "signature": "unused"}, "Invalid release fields"),
                ({"size": 1, "sha256": "bad"}, "Invalid release identity"),
            ):
                data = self.future_manifest()
                data["artifacts"][name] = payload
                with (
                    self.subTest(name=name, payload=payload),
                    self.assertRaisesRegex(ValueError, "^" + reason + "$"),
                ):
                    self.contract.decode(json.dumps(data).encode())
        for scope in ("top-level", "contracts"):
            data = self.future_manifest()
            parent = data if scope == "top-level" else data["contracts"]
            parent["future_key"] = {"url": "https://attacker.invalid"}
            with (
                self.subTest(scope=scope),
                self.assertRaisesRegex(ValueError, "^Invalid release fields$"),
            ):
                self.contract.decode(json.dumps(data).encode())

    def test_opaque_future_metadata_stays_bound_to_manifest_integrity_and_duplicate_checks(self):
        data = self.future_manifest()
        data["artifacts"]["release-notes.txt"] = {"url": "https://attacker.invalid/first"}
        raw = json.dumps(data).encode()
        manifest = self.contract.decode(raw)
        data["artifacts"]["release-notes.txt"]["url"] = "https://attacker.invalid/second"
        (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
        with (
            patch.object(self.contract.subprocess, "run") as proof,
            self.assertRaisesRegex(ValueError, "^Release manifest changed$"),
        ):
            self.contract.verify_provenance(self.dist, manifest, "refs/heads/main")
        proof.assert_not_called()
        for duplicate in (
            raw.replace(b'"url":', b'"url": null, "url":'),
            raw.replace(b'"release-notes.txt":', b'"ccp-mcp.tar.gz":'),
            raw.replace(b'"release-notes.txt":', b'"ccp-client-freebsd-x86_64.exe":'),
        ):
            with (
                self.subTest(raw=duplicate),
                self.assertRaisesRegex(ValueError, "^Duplicate release field$"),
            ):
                self.contract.decode(duplicate)

    def test_opaque_metadata_type_substitution_cannot_bypass_manifest_integrity(self):
        for before, after in ((True, 1), (1, 1.0), ({"flag": False}, {"flag": 0})):
            data = self.future_manifest()
            data["artifacts"]["release-notes.txt"] = before
            manifest = self.contract.decode(json.dumps(data).encode())
            data["artifacts"]["release-notes.txt"] = after
            (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
            with (
                self.subTest(before=before, after=after),
                patch.object(self.contract.subprocess, "run") as proof,
                self.assertRaisesRegex(ValueError, "^Release manifest changed$"),
            ):
                self.contract.verify_provenance(self.dist, manifest, "refs/heads/main")
            proof.assert_not_called()

    def test_ascii_multicomponent_platform_names_and_non_ascii_rejection(self):
        data = self.future_manifest()
        data["platforms"].append("futureos-x86_64-v3-musl")
        self.assertEqual(self.contract.decode(json.dumps(data).encode()).value(), data)
        for platform in ("9os-x86_64", "línux-x86_64", "linux-ｘ86_64", "linux-x86__64"):
            data = self.future_manifest()
            data["platforms"].append(platform)
            with (
                self.subTest(platform=platform),
                self.assertRaisesRegex(ValueError, "^Invalid release identity$"),
            ):
                self.contract.decode(json.dumps(data).encode())
        for name in ("rélease.txt", "ccp-client-ｗindows.exe"):
            data = self.future_manifest()
            data["artifacts"][name] = None
            with (
                self.subTest(asset=name),
                self.assertRaisesRegex(ValueError, "^Invalid release identity$"),
            ):
                self.contract.decode(json.dumps(data).encode())

    def test_client_assets_directly_refuses_a_declared_future_platform(self):
        manifest = self.contract.decode(json.dumps(self.future_manifest()).encode())
        with self.assertRaisesRegex(ValueError, "^Unsupported client platform$"):
            manifest.client_assets("freebsd-x86_64")

    def test_client_only_known_platform_does_not_require_a_server(self):
        data = json.loads(self.raw)
        del data["artifacts"]["ccp-server-linux-x86_64"]
        (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
        with patch.object(self.contract.subprocess, "run"):
            self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")

    def test_future_manifest_still_rejects_missing_local_assets_and_tampered_hashes(self):
        for platform in self.contract.PLATFORMS:
            for name in (
                self.contract.client_filename(platform),
                "ccp-mcp.tar.gz",
                "build-info.json",
            ):
                for change in ("missing", "hash"):
                    data = self.future_manifest()
                    if change == "missing":
                        del data["artifacts"][name]
                    else:
                        data["artifacts"][name]["sha256"] = "0" * 64
                    (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
                    with (
                        self.subTest(platform=platform, name=name, change=change),
                        patch.object(self.contract.subprocess, "run"),
                        self.assertRaisesRegex(
                            ValueError,
                            "^Missing client release artifact$"
                            if change == "missing"
                            else "^Release artifact differs from manifest$",
                        ),
                    ):
                        self.contract.verify(self.dist, "nightly", TAG, platform)

    def test_future_manifest_rejects_duplicate_and_malformed_entries(self):
        for name in ("../freebsd-x86_64", "Windows-x86_64", "windows", "freebsd-x86_64\n", 1):
            data = self.future_manifest()
            data["platforms"].append(name)
            with (
                self.subTest(platform=name),
                self.assertRaisesRegex(
                    ValueError,
                    "^Invalid release text$"
                    if isinstance(name, int)
                    else "^Invalid release identity$",
                ),
            ):
                self.contract.decode(json.dumps(data).encode())
        data = self.future_manifest()
        data["platforms"].append("linux-x86_64")
        with self.assertRaisesRegex(ValueError, "^Duplicate release platform$"):
            self.contract.decode(json.dumps(data).encode())
        for name in ("../client", ".client", "client..exe", "client/extra", "client\n", ""):
            data = self.future_manifest()
            data["artifacts"][name] = {"size": 1, "sha256": "a" * 64}
            with (
                self.subTest(asset=name),
                self.assertRaisesRegex(ValueError, "^Invalid release identity$"),
            ):
                self.contract.decode(json.dumps(data).encode())
        raw = json.dumps(self.future_manifest()).encode()
        for key, value in (
            (b'"size": 1', b'"size": 1, "size": 1'),
            (b'"release-notes.txt":', b'"ccp-mcp.tar.gz":'),
        ):
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                self.contract.decode(raw.replace(key, value))

    def test_platform_list_changes_remain_part_of_manifest_integrity(self):
        manifest = self.contract.decode(self.raw)
        data = json.loads(self.raw)
        data["platforms"].reverse()
        (self.dist / self.contract.MANIFEST).write_text(json.dumps(data))
        with (
            patch.object(self.contract.subprocess, "run") as proof,
            self.assertRaisesRegex(ValueError, "manifest changed"),
        ):
            self.contract.verify_provenance(self.dist, manifest, "refs/heads/main")
        proof.assert_not_called()

    def test_workspace_versions_and_local_requirements_match_the_release(self):
        members = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["members"]
        packages = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
        locked = {p["name"]: p["version"] for p in packages if "source" not in p}
        for member in members:
            with self.subTest(member=member):
                manifest = tomllib.loads((ROOT / member / "Cargo.toml").read_text())
                package = manifest["package"]
                self.assertEqual(package["version"], self.version)
                self.assertEqual(locked[package["name"]], self.version)
                for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                    for name, dep in manifest.get(section, {}).items():
                        if isinstance(dep, dict) and "path" in dep:
                            self.assertEqual(dep["version"], self.version, name)
        mcp = tomllib.loads((ROOT / "mcp/pyproject.toml").read_text())
        self.assertEqual(mcp["project"]["version"], self.version.replace("-rc.", "rc"))

    def test_producer_binds_all_bytes_and_actual_source_versions_contracts(self):
        value = self.manifest.value()
        self.assertEqual(value["repository"], "Squid-Proxy-Lovers/ccp")
        self.assertEqual(value["source_sha"], SHA)
        self.assertEqual(value["package_version"], self.version)
        self.assertEqual(
            value["contracts"],
            {
                "native_wire": 1,
                "workspace_api": 1,
                "client_profile_read_min": 1,
                "client_profile_write": 5,
                "server_schema_write": 28,
            },
        )
        self.assertEqual(set(value["artifacts"]), set(nightly.ASSETS) | {"build-info.json"})
        for name, item in self.manifest.artifacts.items():
            self.assertEqual(
                item.sha256, hashlib.sha256((self.dist / name).read_bytes()).hexdigest()
            )
            self.assertEqual(item.size, (self.dist / name).stat().st_size)
        self.assertIn(self.contract.MANIFEST, (self.dist / "SHA256SUMS").read_text())

    def test_strict_manifest_rejects_unknown_duplicate_future_and_claimed_sources(self):
        original = json.loads(self.raw)
        for key, value in [
            ("format", True),
            ("format", 2),
            ("repository", "attacker/repo"),
            ("source_sha", "a" * 39),
            ("source_sha", "A" * 40),
            ("url", "https://instance.invalid/download"),
            ("platforms", ["windows"]),
            ("package_version", "--source-ref=attacker"),
        ]:
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                self.contract.decode(json.dumps({**original, key: value}).encode())
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            self.contract.decode(self.raw.replace(b'"format": 1', b'"format": 1, "format": 1'))
        with self.assertRaises(ValueError):
            self.contract.decode(b"x" * (65536 + 1))
        for raw in [b"\xff", b"[" * 2000 + b"]" * 2000]:
            with self.assertRaises(ValueError):
                self.contract.decode(raw)

    def test_nested_contract_and_artifact_numbers_hashes_names_are_bounded(self):
        for path, value in [
            (("contracts", "workspace_api"), True),
            (("contracts", "client_profile_write"), 0),
            (("contracts", "native_wire"), 2**32),
            (("contracts", "extra"), 1),
            (("contracts", "client_profile_read_min"), 6),
            (("artifacts", "ccp-mcp.tar.gz", "size"), -1),
            (("artifacts", "ccp-mcp.tar.gz", "size"), self.contract.MAX_ARTIFACT + 1),
            (("artifacts", "ccp-mcp.tar.gz", "sha256"), "f" * 63),
            (("artifacts", "../../client"), {"size": 1, "sha256": "a" * 64}),
        ]:
            data = json.loads(self.raw)
            parent = data
            for part in path[:-1]:
                parent = parent[part]
            parent[path[-1]] = value
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.contract.decode(json.dumps(data).encode())

    def test_release_selection_pins_stable_version_or_main_nightly_source(self):
        self.assertEqual(
            self.contract.source_ref(self.channel, self.tag, self.manifest), f"refs/tags/{self.tag}"
        )
        self.assertEqual(self.contract.source_ref("nightly", TAG, self.manifest), "refs/heads/main")
        for channel, tag in [
            ("stable", "latest"),
            ("stable", "v0.2.0"),
            ("nightly", "nightly"),
            ("nightly", TAG.replace("a" * 12, "b" * 12)),
            ("custom", TAG),
        ]:
            with self.assertRaises(ValueError):
                self.contract.source_ref(channel, tag, self.manifest)

    def test_verifier_enforces_exact_publisher_ref_commit_workflow_and_hosted_runner(self):
        captured = []

        def verified(command, **options):
            captured.append(command)
            self.assertEqual(command[:3], ["gh", "attestation", "verify"])
            path = Path(command[3])
            self.assertEqual(path.read_bytes(), self.raw)
            self.assertNotEqual(path.parent, self.dist)
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(
                Path(command[command.index("--bundle") + 1]).stat().st_mode & 0o777, 0o600
            )
            self.assertTrue(options["check"] and options["capture_output"])
            self.assertEqual(options["timeout"], 60)
            return subprocess.CompletedProcess(command, 0)

        with patch.object(self.contract.subprocess, "run", side_effect=verified):
            result = self.contract.verify(self.dist, "nightly", TAG, "darwin-aarch64")
        self.assertEqual(result, self.manifest)
        self.assertEqual(len(captured), 1)
        command = captured[0]
        for flag, value in [
            ("--repo", "Squid-Proxy-Lovers/ccp"),
            ("--hostname", "github.com"),
            (
                "--cert-identity",
                "https://github.com/Squid-Proxy-Lovers/ccp/.github/workflows/ci.yml@refs/heads/main",
            ),
            ("--cert-oidc-issuer", "https://token.actions.githubusercontent.com"),
            ("--source-ref", "refs/heads/main"),
            ("--source-digest", SHA),
            ("--signer-digest", SHA),
        ]:
            self.assertEqual(command[command.index(flag) + 1], value)
        self.assertIn("--deny-self-hosted-runners", command)
        self.assertNotIn(
            "--signer-workflow", command, "exact certificate identity excludes prefix signer policy"
        )
        self.assertFalse(Path(command[3]).exists(), "private verification copies are removed")

    def test_failed_missing_or_timed_out_provenance_never_falls_back_to_checksums(self):
        before = {p.name: p.read_bytes() for p in self.dist.iterdir()}
        for error in [
            FileNotFoundError("PRIVATE_VERIFIER"),
            subprocess.CalledProcessError(1, "gh", stderr=b"PRIVATE_VERIFIER"),
            subprocess.TimeoutExpired("gh", 60),
        ]:
            with (
                patch.object(self.contract.subprocess, "run", side_effect=error),
                self.assertRaises(ValueError) as caught,
            ):
                self.contract.verify(self.dist, self.channel, self.tag, "linux-x86_64")
            self.assertNotIn("PRIVATE_VERIFIER", str(caught.exception))
            self.assertIn("no checksum fallback", str(caught.exception))
        self.assertEqual({p.name: p.read_bytes() for p in self.dist.iterdir()}, before)
        (self.dist / self.contract.PROVENANCE).unlink()
        with patch.object(self.contract.subprocess, "run") as verifier, self.assertRaises(OSError):
            self.contract.verify(self.dist, self.channel, self.tag, "linux-x86_64")
        verifier.assert_not_called()

    def test_corrupt_pair_or_symlink_is_refused_even_after_publisher_verification(self):
        with patch.object(self.contract.subprocess, "run"):
            (self.dist / "ccp-mcp.tar.gz").write_bytes(b"wrong MCP revision")
            with self.assertRaisesRegex(ValueError, "differs"):
                self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")
        (self.dist / "ccp-mcp.tar.gz").unlink()
        (self.dist / "ccp-mcp.tar.gz").symlink_to(self.dist / "build-info.json")
        with (
            patch.object(self.contract.subprocess, "run"),
            self.assertRaisesRegex(ValueError, "Invalid artifact"),
        ):
            self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")

    def test_manifest_or_bundle_path_substitution_and_unknown_platform_refuse_before_verifier(self):
        for name in [self.contract.MANIFEST, self.contract.PROVENANCE]:
            path = self.dist / name
            saved = path.read_bytes()
            path.unlink()
            path.symlink_to(self.dist / "build-info.json")
            with (
                patch.object(self.contract.subprocess, "run") as verifier,
                self.assertRaises(ValueError),
            ):
                self.contract.verify(self.dist, "nightly", TAG, "linux-x86_64")
            verifier.assert_not_called()
            path.unlink()
            path.write_bytes(saved)
        with (
            patch.object(self.contract.subprocess, "run") as verifier,
            self.assertRaises(ValueError),
        ):
            self.contract.verify(self.dist, "nightly", TAG, "unsupported")
        verifier.assert_not_called()

    def test_producer_rejects_mismatched_package_versions_and_missing_constants(self):
        other = self.dist / "source"
        for name in ["client", "server", "protocol", "update"]:
            path = other / "crates" / name / "Cargo.toml"
            path.parent.mkdir(parents=True)
            path.write_text('version = "0.2.0"\n')
        path = other / "mcp/pyproject.toml"
        path.parent.mkdir()
        path.write_text('version = "0.3.0"\n')
        with self.assertRaisesRegex(ValueError, "versions differ"):
            self.contract.source_version(other)
        path.write_text("const SOMETHING_ELSE: u32 = 5;\n")
        with self.assertRaisesRegex(ValueError, "source contract"):
            self.contract.source_number(other, "mcp/pyproject.toml", "MISSING")

    def test_exact_rust_and_python_version_pairs(self):
        from ccp_mcp_server.release_contract import python_version

        source = self.dist / "source"
        paths = [
            source / "crates" / name / "Cargo.toml"
            for name in ["client", "server", "protocol", "update"]
        ]
        paths.append(source / "mcp/pyproject.toml")
        for path in paths:
            path.parent.mkdir(parents=True, exist_ok=True)
        for rust, python in [("0.2.0", "0.2.0"), ("0.2.0-rc.1", "0.2.0rc1")]:
            for path in paths[:-1]:
                path.write_text(f'version = "{rust}"\n')
            paths[-1].write_text(f'version = "{python}"\n')
            self.assertEqual(self.contract.source_version(source), rust)
            self.assertEqual(python_version(rust), python)
            updater = source / "crates/update/Cargo.toml"
            updater.write_text('version = "0.2.1"\n')
            with self.subTest(rust=rust), self.assertRaisesRegex(ValueError, "versions differ"):
                self.contract.source_version(source)
            updater.write_text(f'version = "{rust}"\n')
        for python in [
            "0.2.0-rc.1",
            "0.2.0rc2",
            "0.2.1rc1",
            "0.2.0",
            "0.2.0RC1",
            "0.2.0rc01",
            "0.2.0rc1+local",
        ]:
            paths[-1].write_text(f'version = "{python}"\n')
            with self.subTest(python=python), self.assertRaises(ValueError):
                self.contract.source_version(source)
        paths[-1].write_text('version = "0.2.0rc1"\n')
        paths[1].write_text('version = "0.2.1-rc.1"\n')
        with self.assertRaises(ValueError):
            self.contract.source_version(source)
        for rust in ["0.2.0-rc.01", "00.2.0-rc.1", "0.2.0rc1", "0.2.0-beta.1", "0.2.0-rc.1+local"]:
            with self.subTest(rust=rust), self.assertRaises(ValueError):
                python_version(rust)

    def test_provenance_publication_has_no_self_download_and_both_publishers_get_the_bundle(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        jobs = dict(re.findall(r"^  ([a-z-]+):\n(.*?)(?=^  [a-z-]+:\n|\Z)", workflow, re.M | re.S))
        proof = jobs["provenance"]
        self.assertNotIn("name: release-provenance\n          path: dist\n", proof)
        self.assertIn("path: dist/ccp-provenance.json", proof)
        for name in ["nightly", "release"]:
            self.assertIn("provenance]", jobs[name].splitlines()[0])
            self.assertIn("name: release-provenance\n          path: dist\n", jobs[name])
        for name, body in jobs.items():
            if name != "provenance":
                self.assertNotIn("id-token: write", body)
                self.assertNotIn("attestations: write", body)


class ReleaseTagTests(unittest.TestCase):
    def setUp(self):
        from importlib import import_module

        self.tags = import_module("release_tag")
        self.contract = nightly.release_contract
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        self.jobs = dict(
            re.findall(r"^  ([a-z-]+):\n(.*?)(?=^  [a-z-]+:\n|\Z)", self.workflow, re.M | re.S)
        )

    def source(self, rust="0.2.0-rc.1", python="0.2.0rc1"):
        for name in ["client", "server", "protocol", "update"]:
            path = self.root / "crates" / name / "Cargo.toml"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f'version = "{rust}"\n')
        path = self.root / "mcp/pyproject.toml"
        path.parent.mkdir(exist_ok=True)
        path.write_text(f'version = "{python}"\n')

    def test_classification_matches_source_and_preserves_stable_policy(self):
        for version, python, channel, prerelease, latest in [
            ("0.2.0", "0.2.0", "stable", "false", ""),
            ("0.2.0-rc.1", "0.2.0rc1", "rc", "true", "false"),
        ]:
            self.source(version, python)
            self.assertEqual(
                self.tags.classify(self.root, "v" + version),
                {
                    "tag": "v" + version,
                    "channel": channel,
                    "prerelease": prerelease,
                    "make_latest": latest,
                },
            )

    def test_unsupported_tags_and_version_mismatches_fail_closed(self):
        self.source()
        for tag in [
            "v0.2.0",
            "v0.2.0-rc.2",
            "v0.2.1-rc.1",
            "v0.2.0rc1",
            "v0.2.0-rc.01",
            "v00.2.0-rc.1",
            "v0.2.0-beta.1",
            "v0.2.0+local",
            "v0.2.0-rc.1+local",
            "latest",
            TAG,
            "v0.2.0-rc.1\n",
        ]:
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                self.tags.classify(self.root, tag)
        self.source(python="0.2.0rc2")
        with self.assertRaises(ValueError):
            self.tags.classify(self.root, "v0.2.0-rc.1")

    def test_cli_emits_outputs_only_after_successful_validation(self):
        self.source()
        output = self.root / "outputs"
        command = [
            sys.executable,
            str(ROOT / "scripts/release_tag.py"),
            "--root",
            str(self.root),
            "--output",
            str(output),
            "--tag",
        ]
        # Fixed checkout CLI and owned temporary source/output paths.
        success = subprocess.run([*command, "v0.2.0-rc.1"], capture_output=True, check=False)  # noqa: S603
        self.assertEqual(success.returncode, 0, success.stderr)
        self.assertEqual(
            output.read_text(), "tag=v0.2.0-rc.1\nchannel=rc\nprerelease=true\nmake_latest=false\n"
        )
        output.unlink()
        # Same CLI must not enable publication after a mismatch.
        failure = subprocess.run([*command, "v0.2.0"], capture_output=True, check=False)  # noqa: S603
        self.assertNotEqual(failure.returncode, 0)
        self.assertFalse(output.exists())

    def test_rc_source_manifest_and_verifier_contract(self):
        self.source()
        for filename in [
            "crates/protocol/src/lib.rs",
            "crates/protocol/src/workspace.rs",
            "crates/client/src/workspace/store.rs",
            "crates/server/src/init.rs",
        ]:
            path = self.root / filename
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / filename, path)
        dist = self.root / "dist"
        dist.mkdir()
        for name in self.contract.ASSETS:
            (dist / name).write_bytes(name.encode())
        self.contract.prepare(self.root, dist, SHA)
        manifest = self.contract.decode((dist / self.contract.MANIFEST).read_bytes())
        self.assertEqual(manifest.package_version, "0.2.0-rc.1")
        (dist / self.contract.PROVENANCE).write_bytes(b"mocked verifier bundle")
        with patch.object(self.contract.subprocess, "run") as verifier:
            self.assertEqual(
                self.contract.verify(dist, "rc", "v0.2.0-rc.1", "linux-x86_64"), manifest
            )
        command = verifier.call_args.args[0]
        self.assertEqual(command[command.index("--source-ref") + 1], "refs/tags/v0.2.0-rc.1")
        self.assertTrue(
            command[command.index("--cert-identity") + 1].endswith("@refs/tags/v0.2.0-rc.1")
        )
        for channel, tag in [("stable", "v0.2.0-rc.1"), ("rc", "v0.2.0"), ("rc", "v0.2.0-rc.2")]:
            with (
                self.subTest(channel=channel, tag=tag),
                patch.object(self.contract.subprocess, "run") as verifier,
                self.assertRaises(ValueError),
            ):
                self.contract.verify(dist, channel, tag, "linux-x86_64")
            verifier.assert_not_called()

    def test_publication_jobs_require_identity_and_provenance_success(self):
        for name in ["release", "docker-publish"]:
            body = self.jobs[name]
            self.assertIn("release-identity", body.splitlines()[0])
            self.assertIn("provenance", body.splitlines()[0])
            self.assertNotIn("always()", body)
        self.assertIn("release-identity", self.jobs["provenance"].splitlines()[0])
        self.assertIn(
            'python scripts/release_tag.py --tag "${GITHUB_REF#refs/tags/}" --output "$GITHUB_OUTPUT"',
            self.jobs["release-identity"],
        )
        self.assertIn(
            "CHANNEL: ${{ needs.release-identity.outputs.channel }}", self.jobs["provenance"]
        )
        self.assertIn('--channel "$CHANNEL" --tag "$RELEASE_TAG"', self.jobs["provenance"])
        self.assertIn(
            "prerelease: ${{ needs.release-identity.outputs.prerelease == 'true' }}",
            self.jobs["release"],
        )
        self.assertIn(
            "make_latest: ${{ needs.release-identity.outputs.make_latest }}", self.jobs["release"]
        )
        self.assertIn("startsWith(github.ref, 'refs/tags/v')", self.jobs["docker-publish"])

    def test_actual_docker_step_pushes_sha_and_release_tags(self):
        body = self.jobs["docker-publish"]
        script = body.split("        run: |\n", 1)[1]
        script = "\n".join(line.removeprefix("          ") for line in script.splitlines())
        docker = self.root / "docker"
        docker.write_text(
            "#!"
            + sys.executable
            + "\nimport json,os,sys\nwith open(os.environ['DOCKER_LOG'],'a') as stream: stream.write(json.dumps(sys.argv[1:])+'\\n')\n"
        )
        docker.chmod(0o700)
        log = self.root / "docker-log"
        for channel, tag, expected in [
            ("stable", "v0.2.0", ["v0.2.0", "latest"]),
            ("rc", "v0.2.0-rc.1", ["v0.2.0-rc.1"]),
            ("nightly", "nightly-2026-01-01-abcdef123456", None),
            ("", "v0.2.0", None),
        ]:
            log.write_text("")
            environment = {
                **os.environ,
                "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
                "GITHUB_SHA": SHA,
                "CHANNEL": channel,
                "RELEASE_TAG": tag,
                "DOCKER_LOG": str(log),
            }
            # Execute the workflow's real shell with an owned recording Docker stub.
            result = subprocess.run(  # noqa: S603 -- fixed shell and checked-in workflow, with an owned Docker stub.
                ["/bin/bash", "-euo", "pipefail", "-c", script],
                env=environment,
                capture_output=True,
                check=False,
            )
            if expected is None:
                self.assertNotEqual(result.returncode, 0, result.stderr)
                self.assertEqual(log.read_text(), "")
                continue
            self.assertEqual(result.returncode, 0, result.stderr)
            calls = [json.loads(line) for line in log.read_text().splitlines()]
            pushes = [call[1] for call in calls if call[0] == "push"]
            self.assertEqual(
                pushes,
                [
                    f"ghcr.io/squid-proxy-lovers/ccp:{SHA}",
                    *(f"ghcr.io/squid-proxy-lovers/ccp:{tag}" for tag in expected),
                ],
            )


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.bin_dir = self.root / "bin"
        self.bin_dir.mkdir()
        self.home_dir = self.root / "home"
        self.install_dir = self.root / "installed"
        self.install_dir.mkdir()
        self.fixtures = self.root / "fixtures"
        self.fixtures.mkdir()
        self.log = self.root / "commands.jsonl"
        self.installer = self.root / "install.sh"
        shutil.copyfile(ROOT / "install.sh", self.installer)
        for name in ("ccp-client-linux-x86_64", "ccp-server-linux-x86_64", "ccp-mcp.tar.gz"):
            (self.fixtures / name).write_bytes(name.encode())
        (self.fixtures / "build-info.json").write_text(json.dumps({"source_sha": SHA}))
        names = [path.name for path in self.fixtures.iterdir()]
        (self.fixtures / "SHA256SUMS").write_text(
            "".join(
                f"{hashlib.sha256((self.fixtures / name).read_bytes()).hexdigest()}  {name}\n"
                for name in names
            )
        )
        # A stable release and a draft are deliberately ahead of the valid nightly.
        stable = dict(release(), tag_name="v0.2.0", prerelease=False)
        stable["assets"] = [{"name": "ccp-mcp.tar.gz"}]
        (self.fixtures / "latest").write_text(json.dumps(stable))
        (self.fixtures / "releases-1.json").write_text(json.dumps([stable, release(draft=True)]))
        (self.fixtures / "releases-2.json").write_text(json.dumps([release()]))
        stub = (
            f"#!{sys.executable}\n"
            + """import json, os, pathlib, shutil, sys
from urllib.parse import urlparse, parse_qs
name = pathlib.Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ['NIGHTLY_TEST_LOG'], 'a') as log:
    log.write(json.dumps([name, *args]) + '\\n')
if name == 'uname':
    print('Linux' if args == ['-s'] else 'x86_64')
elif name == 'curl':
    url = next(arg for arg in args if arg.startswith('https://'))
    parsed = urlparse(url)
    fixture = pathlib.Path(parsed.path).name
    if fixture == 'releases':
        fixture = 'releases-' + parse_qs(parsed.query)['page'][0] + '.json'
    if fixture == os.environ.get('NIGHTLY_TEST_FAILURE'):
        pathlib.Path(args[args.index('-o') + 1]).write_bytes(b'partial-download')
        sys.exit(1)
    shutil.copyfile(pathlib.Path(os.environ['NIGHTLY_TEST_FIXTURES']) / fixture,
                    args[args.index('-o') + 1])
elif name == 'git':
    sys.exit('Unexpected source clone')
elif name == 'cargo':
    assert args == ['build', '--release', '--locked', '-p', 'client']
elif name == 'mktemp':
    import tempfile
    root = pathlib.Path(os.environ['NIGHTLY_TEST_FIXTURES']).parent.resolve()
    if args == ['-d']:
        print(tempfile.mkdtemp(dir=root))
    else:
        target = pathlib.Path(args[0])
        assert target.parent.resolve() == root or root in target.parent.resolve().parents
        fd, value = tempfile.mkstemp(prefix=target.name.replace('XXXXXX', ''), dir=target.parent)
        os.close(fd)
        print(value)
elif name in ('cp', 'chmod', 'mv', 'mkdir'):
    root = pathlib.Path(os.environ['NIGHTLY_TEST_FIXTURES']).parent.resolve()
    for value in args:
        if not value.startswith('-') and value not in ('+x', '0755', '0644'):
            target = pathlib.Path(value).resolve()
            assert target == root or root in target.parents
    if name == os.environ.get('NIGHTLY_TEST_FAILURE'):
        if name == 'cp': pathlib.Path(args[-1]).write_bytes(b'partial-copy')
        sys.exit(1)
    if name == 'mv' and os.environ.get('NIGHTLY_TEST_FAILURE') == 'race:' + pathlib.Path(args[-1]).name:
        destination = pathlib.Path(args[-1])
        if destination.is_file(): destination.unlink()
        destination.mkdir()
    import subprocess
    subprocess.run([shutil.which(name, path='/usr/bin:/bin'), *args], check=True)
elif name == 'pip' and os.environ.get('NIGHTLY_TEST_FAILURE') == 'pip':
    sys.exit(1)
elif name == 'cat':
    # Every "cat" call in install.sh takes no positional arguments; it
    # only ever copies a heredoc on stdin to stdout (or a redirected
    # file). Failing it here simulates a write failure that no amount
    # of privilege can bypass, unlike a chmod-based permission denial.
    data = sys.stdin.buffer.read()
    if os.environ.get('NIGHTLY_TEST_FAILURE') == 'cat':
        sys.exit(1)
    sys.stdout.buffer.write(data)
"""
        )
        for command in (
            "curl",
            "uname",
            "docker",
            "git",
            "cargo",
            "cp",
            "chmod",
            "mv",
            "mkdir",
            "mktemp",
            "cat",
        ):
            path = self.bin_dir / command
            path.write_text(stub)
            path.chmod(0o755)
        pip = self.home_dir / ".ccp-mcp/venv/bin/pip"
        pip.parent.mkdir(parents=True)
        pip.write_text(stub)
        pip.chmod(0o755)

    def source_fixture(self):
        (self.root / "Cargo.toml").write_text("# private build fixture")
        (self.root / "mcp").mkdir()
        release_dir = self.root / "target/release"
        release_dir.mkdir(parents=True)
        (release_dir / "client").write_bytes(b"replacement-client")
        (release_dir / "server").write_bytes(b"replacement-server")

    def test_installer_runs_python_in_isolated_mode(self):
        # This fixture reuses a venv. NativeSourceInstallTests covers venv creation.
        self.workspace_fixture()
        profiles = self.home_dir / ".ccp-client/workspace-mcp.json"
        profiles.parent.mkdir()
        profiles.write_text("{}")
        # Record each real invocation, including helpers whose failures only produce warnings.
        python = self.bin_dir / "python3"
        python.write_text(
            f"#!{sys.executable}\n"
            """import json, os, sys
with open(os.environ['NIGHTLY_TEST_LOG'], 'a') as log:
    log.write(json.dumps(['python3', *sys.argv[1:]]) + '\\n')
os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
"""
        )
        python.chmod(0o755)
        for args in (
            ("--client", "--workspace-mcp"),
            ("--client", "--channel", "nightly"),
            ("--uninstall",),
        ):
            with self.subTest(args=args):
                self.log.unlink(missing_ok=True)
                result, calls = self.install(*args, env_changes={"CCP_CLIENT_HOME": None})
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                launches = [call for call in calls if call[0] == "python3"]
                self.assertTrue(launches)
                for call in launches:
                    self.assertEqual(call[1], "-I", call)
                if "--workspace-mcp" in args:
                    self.assertIn(["-I", "-c"], [call[1:3] for call in launches])

    def test_stable_success_preserves_readable_executable_mode(self):
        (self.root / "mcp").mkdir()
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        target = self.install_dir / "ccp-client"
        self.assertEqual(target.read_bytes(), b"ccp-client-linux-x86_64")
        self.assertEqual(target.stat().st_mode & 0o777, 0o755)

    def test_stable_install_refuses_directory_destination(self):
        (self.root / "mcp").mkdir()
        target = self.install_dir / "ccp-client"
        target.mkdir()
        marker = target / "do-not-move-me"
        marker.write_text("placeholder")
        result, _ = self.install("--client")
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Done.", result.stdout)
        self.assertTrue(target.is_dir())
        self.assertEqual(list(target.iterdir()), [marker])

    def test_nightly_install_refuses_directory_destination(self):
        (self.root / "mcp").mkdir()
        target = self.install_dir / "ccp-client"
        target.mkdir()
        marker = target / "do-not-move-me"
        marker.write_text("placeholder")
        result, _ = self.install("--client", "--channel", "nightly", "--version", TAG)
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Done.", result.stdout)
        self.assertTrue(target.is_dir())
        self.assertEqual(list(target.iterdir()), [marker])

    def install_modes(self):
        self.source_fixture()
        return (
            ("stable", ()),
            ("nightly", ("--channel", "nightly", "--version", TAG)),
            ("source", ("--from-source",)),
        )

    def clear_install_dir(self):
        for path in self.install_dir.iterdir():
            if path.is_dir() and not path.is_symlink():
                shutil.rmtree(path)
            else:
                path.unlink()

    def test_directory_created_during_publish_is_rejected_and_cleaned(self):
        for mode, args in self.install_modes():
            with self.subTest(mode=mode):
                target = self.install_dir / "ccp-client"
                target.write_bytes(b"working-client")
                # The mv double replaces this file with a directory just
                # before executing the real rename.
                result, _ = self.install("--client", *args, failure="race:ccp-client")
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertNotIn("Done.", result.stdout)
                self.assertEqual(list(target.iterdir()), [])
                self.assertEqual(list(self.install_dir.glob("*.stage.*")), [])
                self.assertEqual(list(self.install_dir.glob("*.download.*")), [])
            self.clear_install_dir()

    def test_nightly_metadata_directory_is_rejected_before_binary_publish(self):
        self.source_fixture()
        target = self.install_dir / "ccp-nightly.json"
        target.mkdir()
        marker = target / "keep"
        marker.write_text("untouched")
        client = self.install_dir / "ccp-client"
        client.write_bytes(b"working-client")
        result, _ = self.install("--client", "--channel", "nightly", "--version", TAG)
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Done.", result.stdout)
        self.assertEqual(list(target.iterdir()), [marker])
        self.assertEqual(client.read_bytes(), b"working-client")

    def test_nightly_metadata_directory_race_is_rejected_and_cleaned(self):
        self.source_fixture()
        result, _ = self.install(
            "--client", "--channel", "nightly", "--version", TAG, failure="race:ccp-nightly.json"
        )
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Done.", result.stdout)
        self.assertEqual(list((self.install_dir / "ccp-nightly.json").iterdir()), [])
        self.assertEqual(list(self.install_dir.glob("*.stage.*")), [])

    def test_both_mode_preflights_every_binary_destination(self):
        for mode, args in self.install_modes():
            for invalid in ("ccp-client", "ccp-server"):
                with self.subTest(mode=mode, invalid=invalid):
                    target = self.install_dir / invalid
                    target.mkdir()
                    other = self.install_dir / (
                        "ccp-server" if invalid == "ccp-client" else "ccp-client"
                    )
                    other.write_bytes(b"working-binary")
                    result, _ = self.install(*args)
                    self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                    self.assertNotIn("Done.", result.stdout)
                    self.assertEqual(other.read_bytes(), b"working-binary")
                    self.assertEqual(list(target.iterdir()), [])
                self.clear_install_dir()

    def test_symlinks_publish_to_resolved_targets_in_the_target_directory(self):
        target_dir = self.root / "targets"
        target_dir.mkdir()
        target = target_dir / "client"
        intermediate = self.install_dir / "client-link"
        intermediate.symlink_to("../targets/client")
        client = self.install_dir / "ccp-client"
        client.symlink_to("client-link")
        metadata = target_dir / "metadata.json"
        metadata.write_text("old metadata")
        metadata_link = self.install_dir / "ccp-nightly.json"
        for mode, args in self.install_modes():
            with self.subTest(mode=mode):
                self.log.unlink(missing_ok=True)
                client.unlink(missing_ok=True)
                client.symlink_to("client-link")
                target.write_bytes(b"working-client")
                if mode == "nightly":
                    metadata_link.symlink_to(metadata)
                result, calls = self.install("--client", *args)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(client.is_symlink())
                self.assertTrue(intermediate.is_symlink())
                expected = b"replacement-client" if mode == "source" else b"ccp-client-linux-x86_64"
                self.assertEqual(target.read_bytes(), expected)
                self.assertEqual(target.stat().st_mode & 0o777, 0o755)
                stages = [call[1] for call in calls if call[0] == "mktemp" and call[1] != "-d"]
                self.assertTrue(stages)
                self.assertTrue(all(Path(stage).parent == target_dir.resolve() for stage in stages))
                self.assertEqual(
                    sorted(p.name for p in target_dir.iterdir()), ["client", "metadata.json"]
                )
                if mode == "nightly":
                    self.assertTrue(metadata_link.is_symlink())
                    self.assertEqual(json.loads(metadata.read_text()), {"source_sha": SHA})
                    self.assertEqual(metadata.stat().st_mode & 0o777, 0o644)
                self.log.unlink()

    def test_symlinked_install_dir_resolves_relative_links_physically(self):
        real = self.root / "real"
        logical = self.root / "logical"
        for directory in (real / "bin", real / "lib", logical / "lib"):
            directory.mkdir(parents=True)
        (logical / "bin").symlink_to(real / "bin", target_is_directory=True)
        binary = real / "bin/ccp-client"
        binary.symlink_to("../lib/ccp-client")
        target = real / "lib/ccp-client"
        unrelated = logical / "lib/ccp-client"
        for mode, args in self.install_modes():
            with self.subTest(mode=mode), patch.object(self, "install_dir", logical / "bin"):
                target.write_bytes(b"old-client")
                unrelated.write_bytes(b"unrelated-client")
                result, _ = self.install("--client", *args)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                expected = b"replacement-client" if mode == "source" else b"ccp-client-linux-x86_64"
                self.assertEqual(target.read_bytes(), expected)
                self.assertEqual(unrelated.read_bytes(), b"unrelated-client")
                self.assertTrue(binary.is_symlink())

    def test_relative_install_dir_ignores_cdpath(self):
        self.source_fixture()
        intended = self.root / "relative-bin"
        hijack = self.root / "search-path"
        (hijack / "relative-bin").mkdir(parents=True)
        unrelated = hijack / "relative-bin/ccp-client"
        unrelated.write_bytes(b"unrelated-client")
        with (
            patch.object(self, "install_dir", Path("relative-bin")),
            patch.dict(os.environ, CDPATH=str(hijack)),
        ):
            result, _ = self.install("--client", "--from-source")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((intended / "ccp-client").read_bytes(), b"replacement-client")
        self.assertEqual(unrelated.read_bytes(), b"unrelated-client")

    def test_stable_failed_transfer_preserves_installed_bytes(self):
        target = self.install_dir / "ccp-client"
        target.write_bytes(b"working-client")
        target.chmod(0o755)
        result, _ = self.install("--client", failure="ccp-client-linux-x86_64")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(target.read_bytes(), b"working-client")
        self.assertNotIn("Done.", result.stdout)
        self.assertEqual(sorted(p.name for p in self.install_dir.iterdir()), ["ccp-client"])

    def test_source_publish_failures_preserve_old_binary_and_refuse_success(self):
        self.source_fixture()
        for failure in ("cp", "chmod", "mv", "mkdir"):
            with self.subTest(failure=failure):
                target = self.install_dir / "ccp-client"
                target.write_bytes(b"working-client")
                target.chmod(0o755)
                result, _ = self.install("--client", "--from-source", failure=failure)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(target.read_bytes(), b"working-client")
                self.assertNotIn("Done.", result.stdout)
                self.assertNotIn("Installed ", result.stdout)
                self.assertEqual(sorted(p.name for p in self.install_dir.iterdir()), ["ccp-client"])

    def test_stable_mcp_failure_refuses_completion(self):
        (self.root / "mcp").mkdir()
        result, calls = self.install("--client", failure="pip")
        self.assertTrue(any(call[0] == "pip" for call in calls))
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("MCP bridge installed", result.stdout)
        self.assertNotIn("Done.", result.stdout)

    def test_missing_python3_refuses_mcp_bridge_and_completion(self):
        (self.root / "mcp").mkdir()
        bash = shutil.which("bash")
        self.assertIsNotNone(bash, "bash must exist on the test host")
        # Build an allowlist directory holding only the few real binaries
        # install.sh needs before it reaches the python3 check (cat for the
        # banner heredoc, rm for the post-install cleanup); every other
        # command it runs is already one of the stub overrides in
        # self.bin_dir. A denylist approach (e.g. keeping "/bin" on PATH)
        # is not portable: on Debian/Ubuntu "/bin" is a symlink to
        # "/usr/bin", which also contains python3.
        safe_bin = self.root / "no-python-bin"
        safe_bin.mkdir()
        for tool in ("cat", "rm"):
            resolved = shutil.which(tool)
            self.assertIsNotNone(resolved, f"{tool} must exist on the test host")
            os.symlink(resolved, safe_bin / tool)
        env = dict(
            os.environ,
            HOME=str(self.home_dir),
            TMPDIR=str(self.root),
            PATH=f"{self.bin_dir}:{safe_bin}",
            NIGHTLY_TEST_LOG=str(self.log),
            NIGHTLY_TEST_FIXTURES=str(self.fixtures),
            NIGHTLY_TEST_FAILURE="",
        )
        argv = [bash, str(self.installer), "--install-dir", str(self.install_dir), "--client"]
        # Run the checkout installer with a fixed argv and an isolated command path.
        result = subprocess.run(  # noqa: S603
            argv, cwd=self.root, env=env, capture_output=True, text=True, start_new_session=True
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Python 3 is required", result.stdout + result.stderr)
        self.assertNotIn("Done.", result.stdout)

    def mcp_bridge_fixture(self):
        (self.root / "mcp").mkdir()
        mcp_cmd = self.home_dir / ".ccp-mcp/venv/bin/ccp-mcp-server"
        mcp_cmd.write_text("stub")
        mcp_cmd.chmod(0o755)

    def test_codex_other_entries_do_not_block_native_entry(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        for original in (
            '[mcp_servers.ccp-workspace]\ncommand = "workspace"\n',
            '[mcp_servers.ccp_extra]\ncommand = "extra"\n',
            "# [mcp_servers.ccp]\n",
        ):
            with self.subTest(original=original):
                config.write_text(original)
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(config.read_text().startswith(original))
                self.assertIn("[mcp_servers.ccp]\n", config.read_text())
                self.assertIn("ccp", tomllib.loads(config.read_text())["mcp_servers"])

    def test_existing_native_codex_entry_is_retained(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        for original in (
            '  [mcp_servers.ccp] # existing\ncommand = "custom"\n',
            'mcp_servers.ccp.command = "c"\n',
            '[mcp_servers.ccp.env]\nA = "1"\n',
            '[ mcp_servers.ccp ]\ncommand = "c"\n',
            '[mcp_servers."ccp"]\ncommand = "c"\n',
            "[mcp_servers.'ccp']\ncommand = 'c'\n",
            '[mcp_servers]\nccp = { command = "c" }\n',
            '[mcp_servers.ccp]\r\ncommand = "c"\r\n',
        ):
            with self.subTest(original=original):
                config.write_bytes(original.encode())
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_bytes(), original.encode())
                self.assertIn("ccp", tomllib.loads(original)["mcp_servers"])

    def test_unparseable_codex_config_is_retained_with_warning(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        for original in ("[mcp_servers\n", 'mcp_servers = "invalid"\n'):
            with self.subTest(original=original):
                config.write_text(original)
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_text(), original)
                self.assertIn("the Codex MCP config was not written", result.stdout)
                self.assertNotIn(f"Added to {config}", result.stdout)

    def test_inline_codex_servers_table_is_retained_with_warning(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = 'mcp_servers = { other = { command = "o" } }\n'
        config.write_text(original)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertEqual(tomllib.loads(config.read_text()), tomllib.loads(original))
        self.assertIn(
            f"Cannot add [mcp_servers.ccp] to {config} safely: mcp_servers or mcp_servers.ccp is not a table",
            result.stdout,
        )
        self.assertIn("the Codex MCP config was not written", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)

    def assert_codex_config_retained_with_unsafe_warning(self, config, original):
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertIn(
            f"Cannot add [mcp_servers.ccp] to {config} safely: mcp_servers or mcp_servers.ccp is not a table",
            result.stdout,
        )
        self.assertEqual(
            re.sub(r"\x1b\[[0-9;]*m", "", result.stdout).splitlines()[-1],
            "Done, with warnings: the Codex MCP config was not written; see above.",
        )
        self.assertNotIn("already configured", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)
        self.assertFalse(Path(f"{config}.ccp-lock").exists())

    def test_non_table_codex_ccp_entry_is_retained_with_warning(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        for original in (
            'mcp_servers = { ccp = "x" }\n',
            '[mcp_servers]\nccp = "x"\n',
            "[mcp_servers]\nccp = 7\n",
            '[mcp_servers]\nccp = ["x"]\n',
        ):
            with self.subTest(original=original):
                config.write_bytes(original.encode())
                self.assert_codex_config_retained_with_unsafe_warning(config, original)

    def test_non_table_codex_servers_value_is_retained_with_warning(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        for original in ('mcp_servers = "x"\n', "mcp_servers = 3\n", 'mcp_servers = ["ccp"]\n'):
            with self.subTest(original=original):
                config.write_bytes(original.encode())
                self.assert_codex_config_retained_with_unsafe_warning(config, original)

    def codex_lock_holder(self, lock):
        holder = subprocess.Popen(  # noqa: S603 -- fixed interpreter and a test-owned lock path.
            [
                sys.executable,
                "-c",
                "import fcntl, sys, time\n"
                "fd = open(sys.argv[1], 'a')\n"
                "fcntl.flock(fd, fcntl.LOCK_EX)\n"
                "print('ready', flush=True)\n"
                "time.sleep(60)\n",
                str(lock),
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        self.addCleanup(holder.stdout.close)
        self.addCleanup(holder.wait)
        self.addCleanup(holder.kill)
        self.assertEqual(holder.stdout.readline().strip(), "ready")
        return holder

    def codex_config_without_ccp(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = '[mcp_servers.other]\ncommand = "o"\n'
        config.write_bytes(original.encode())
        return config, original

    def test_held_codex_lock_prevents_write_and_warns(self):
        config, original = self.codex_config_without_ccp()
        lock = Path(f"{config}.ccp-lock")
        with open(lock, "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            result, _ = self.install("--client")
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(config.read_bytes(), original.encode())
            self.assertIn(f"Another installer is updating {config}", result.stdout)
            self.assertIn(f"lock file {lock} is held", result.stdout)
            self.assertIn("retry later or add [mcp_servers.ccp] manually", result.stdout)
            self.assertIn("the Codex MCP config was not written", result.stdout)
            self.assertNotIn(f"Added to {config}", result.stdout)
        # Once released, the append succeeds and leaves the plain lock file behind.
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_text().count("[mcp_servers.ccp]"), 1)
        self.assertIn(f"Added to {config}", result.stdout)
        self.assertTrue(lock.is_file())

    def test_killed_codex_lock_holder_does_not_block_the_next_run(self):
        config, original = self.codex_config_without_ccp()
        lock = Path(f"{config}.ccp-lock")
        holder = self.codex_lock_holder(lock)
        holder.kill()
        holder.wait()
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"Added to {config}", result.stdout)
        self.assertTrue(config.read_text().startswith(original))
        self.assertEqual(config.read_text().count("[mcp_servers.ccp]"), 1)
        self.assertTrue(lock.is_file(), "the lock is a file; only the kernel lock matters")

    def codex_python_hooks(self):
        """Wrap python3 so the installer's Codex process reports contention and can fail its append."""
        python = self.bin_dir / "python3"
        python.write_text(
            f"#!{sys.executable}\n"
            """import os, sys, time
if sys.argv[1:3] == ['-I', '-'] and sys.argv[3] in ('check', 'append'):
    source = sys.stdin.read()
    marker = os.environ.get('CODEX_TEST_CONTENDED')
    if marker:
        real_sleep = time.sleep
        def sleep(seconds):
            open(marker, 'w').close()
            real_sleep(seconds)
        time.sleep = sleep
    short_write = os.environ.get('CODEX_TEST_SHORT_WRITE')
    if short_write:
        real_write = os.write
        calls = []
        def failing_write(fd, data):
            if calls:
                raise OSError(28, 'injected ENOSPC after a short write')
            calls.append(fd)
            concurrent = os.environ.get('CODEX_TEST_CONCURRENT_APPEND')
            if concurrent:
                path, _, text = concurrent.partition('|')
                with open(path, 'ab') as other:
                    other.write(text.encode())
            written = real_write(fd, bytes(data[:12]))
            open(short_write, 'w').close()
            return written
        os.write = failing_write
    zero_write = os.environ.get('CODEX_TEST_ZERO_WRITE_PATH')
    if zero_write:
        def failing_zero_write(fd, data):
            with open(zero_write, 'ab') as other:
                other.write(bytes(data))
            raise OSError(27, 'injected EFBIG with nothing written')
        os.write = failing_zero_write
    real_os_open = os.open
    def hooked_open(path, flags, *args, **kwargs):
        writable = flags & (os.O_WRONLY | os.O_RDWR)
        if not writable or str(path).endswith('.ccp-lock'):
            return real_os_open(path, flags, *args, **kwargs)
        if os.environ.get('CODEX_TEST_DENY_WRITE'):
            raise PermissionError(13, 'injected denial', path)
        fd = real_os_open(path, flags, *args, **kwargs)
        opened = os.environ.get('CODEX_TEST_OPENED')
        if opened:
            open(opened, 'w').close()
            for _ in range(1500):
                if os.path.exists(opened + '.go'):
                    break
                time.sleep(0.02)
        return fd
    os.open = hooked_open
    read_marker = os.environ.get('CODEX_TEST_READ')
    if read_marker:
        real_pread = os.pread
        reads = []
        def hooked_pread(fd, length, offset):
            data = real_pread(fd, length, offset)
            if not reads:
                reads.append(fd)
                open(read_marker, 'w').close()
                for _ in range(1500):
                    if os.path.exists(read_marker + '.go'):
                        break
                    time.sleep(0.02)
            return data
        os.pread = hooked_pread
    sys.argv = sys.argv[2:]
    exec(compile(source, '<installer>', 'exec'))
else:
    os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
"""
        )
        python.chmod(0o755)

    def spawn_installer(self, **extra_env):
        self.codex_python_hooks()
        env = dict(
            os.environ,
            HOME=str(self.home_dir),
            TMPDIR=str(self.root),
            PATH=f"{self.bin_dir}:{os.environ['PATH']}",
            NIGHTLY_TEST_LOG=str(self.log),
            NIGHTLY_TEST_FIXTURES=str(self.fixtures),
            NIGHTLY_TEST_FAILURE="",
            CCP_CODEX_LOCK_RETRIES="900",
            **extra_env,
        )
        argv = ["bash", str(self.installer), "--install-dir", str(self.install_dir), "--client"]
        waiter = subprocess.Popen(  # noqa: S603 -- the real installer against isolated stubs.
            argv,
            cwd=self.root,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.addCleanup(waiter.wait)
        self.addCleanup(waiter.kill)
        self.addCleanup(waiter.stderr.close)
        self.addCleanup(waiter.stdout.close)
        return waiter

    def wait_for_marker(self, waiter, marker, what):
        deadline = time.monotonic() + 30
        while not marker.exists():
            self.assertLess(time.monotonic(), deadline, f"installer never {what}")
            self.assertIsNone(waiter.poll(), f"installer exited before it {what}")
            time.sleep(0.02)

    def start_blocked_installer(self, config):
        """Hold the Codex lock, start an installer, and return once it is waiting on it."""
        marker = self.root / "codex-lock-contended"
        holder = self.codex_lock_holder(Path(f"{config}.ccp-lock"))
        waiter = self.spawn_installer(CODEX_TEST_CONTENDED=str(marker))
        self.wait_for_marker(waiter, marker, "reached the lock")
        return waiter, holder

    def test_config_swapped_after_the_installer_opened_it_is_not_reported_as_added(self):
        config, original = self.codex_config_without_ccp()
        opened = self.root / "codex-config-opened"
        waiter = self.spawn_installer(CODEX_TEST_OPENED=str(opened))
        self.wait_for_marker(waiter, opened, "opened the config")
        # An editor saves a same-length file that already holds the entry.
        entry = '[mcp_servers.ccp]\ncommand = "o"\n'
        replacement = entry + "#" * (len(original) - len(entry) - 1) + "\n"
        self.assertEqual(len(replacement), len(original))
        swapped = self.root / "editor-save.toml"
        swapped.write_bytes(replacement.encode())
        swapped.replace(config)
        Path(f"{opened}.go").touch()
        output, errors = waiter.communicate(timeout=60)
        self.assertEqual(waiter.returncode, 0, output + errors)
        self.assertEqual(config.read_bytes(), replacement.encode())
        self.assertEqual(config.read_text().count("[mcp_servers.ccp]"), 1)
        self.assertIn(f"Could not update {config}", output)
        self.assertIn("the Codex MCP config was not written", output)
        self.assertNotIn(f"Added to {config}", output)
        self.assertNotIn("Traceback", errors)
        self.assertEqual(
            sorted(path.name for path in config.parent.iterdir()),
            ["config.toml", "config.toml.ccp-lock"],
        )

    def test_waiting_installer_proceeds_when_lock_holder_is_killed(self):
        config, original = self.codex_config_without_ccp()
        waiter, holder = self.start_blocked_installer(config)
        self.assertEqual(config.read_bytes(), original.encode())
        holder.kill()
        holder.wait()
        output, errors = waiter.communicate(timeout=60)
        self.assertEqual(waiter.returncode, 0, output + errors)
        self.assertIn(f"Added to {config}", output)
        self.assertEqual(config.read_text().count("[mcp_servers.ccp]"), 1)

    def test_invalid_utf8_found_under_the_codex_lock_is_reported_as_invalid(self):
        config, _ = self.codex_config_without_ccp()
        waiter, holder = self.start_blocked_installer(config)
        corrupted = b"\xff\xfe not utf-8\n"
        config.write_bytes(corrupted)
        holder.kill()
        holder.wait()
        output, errors = waiter.communicate(timeout=60)
        self.assertEqual(waiter.returncode, 0, output + errors)
        self.assertEqual(config.read_bytes(), corrupted)
        self.assertIn(f"Could not parse {config}; repair the TOML", output)
        self.assertNotIn("Traceback", errors)
        self.assertNotIn(f"Added to {config}", output)

    def test_deeply_nested_codex_config_found_under_the_lock_is_invalid(self):
        config, _ = self.codex_config_without_ccp()
        waiter, holder = self.start_blocked_installer(config)
        nested = ("a = " + "[" * 100000 + "]" * 100000 + "\n").encode()
        config.write_bytes(nested)
        holder.kill()
        holder.wait()
        output, errors = waiter.communicate(timeout=60)
        self.assertEqual(waiter.returncode, 0, output + errors)
        self.assertEqual(config.read_bytes(), nested)
        self.assertIn(f"Could not parse {config}; repair the TOML", output)
        self.assertNotIn("Traceback", errors)

    def test_codex_entry_escapes_special_characters_in_install_paths(self):
        config, original = self.codex_config_without_ccp()
        quoted = self.root / 'in"stall\\dir'
        quoted.mkdir()
        (quoted / "ccp-server").write_bytes(b"server")
        with patch.object(self, "install_dir", quoted):
            result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"Added to {config}", result.stdout)
        self.assertNotIn("Cannot add", result.stdout)
        self.assertTrue(config.read_text().startswith(original))
        env = tomllib.loads(config.read_text())["mcp_servers"]["ccp"]["env"]
        self.assertTrue(env["CCP_CLIENT_BIN"].endswith('in"stall\\dir/ccp-client'))
        self.assertTrue(env["CCP_SERVER_BIN"].endswith('in"stall\\dir/ccp-server'))

    def test_codex_lock_file_error_is_an_update_failure_not_contention(self):
        config, original = self.codex_config_without_ccp()
        # A directory where the lock file belongs fails the open regardless of privileges.
        Path(f"{config}.ccp-lock").mkdir()
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertIn(f"Could not update {config}", result.stdout)
        self.assertNotIn("Another installer", result.stdout)
        self.assertIn("the Codex MCP config was not written", result.stdout)

    def test_unparseable_codex_config_asks_for_repair(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = "[mcp_servers\n"
        config.write_bytes(original.encode())
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertIn(f"Could not parse {config}; repair the TOML, then add", result.stdout)
        self.assertFalse(Path(f"{config}.ccp-lock").exists())

    def test_codex_parser_crash_is_reported_as_invalid(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = '[mcp_servers.other]\ncommand = "o"\n'
        config.write_bytes(original.encode())
        python = self.bin_dir / "python3"
        python.write_text(
            f"#!{sys.executable}\n"
            "import os, sys\n"
            "if sys.argv[1:4] == ['-I', '-', 'check']:\n"
            "    sys.stdin.read()\n"
            "    sys.exit(3)\n"
            f"os.execv({sys.executable!r}, [{sys.executable!r}, *sys.argv[1:]])\n"
        )
        python.chmod(0o755)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertIn(f"Could not parse {config}; repair the TOML", result.stdout)
        self.assertNotIn("Cannot add", result.stdout)

    def test_codex_config_is_retained_without_tomllib(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = '[mcp_servers.other]\ncommand = "o"\n'
        config.write_text(original)
        python = self.bin_dir / "python3"
        # Exercise the real import failure branch even on a newer interpreter.
        python.write_text(
            f"#!{sys.executable}\n"
            + """import os, sys
if sys.argv[1:3] == ['-I', '-'] and sys.argv[3] in ('check', 'append'):
    source = sys.stdin.read()
    class WithoutTomllib:
        def find_spec(self, fullname, path, target=None):
            if fullname == 'tomllib':
                raise ModuleNotFoundError(fullname)
            return None
    sys.meta_path.insert(0, WithoutTomllib())
    sys.argv = sys.argv[2:]
    exec(compile(source, '<installer>', 'exec'))
else:
    os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
"""
        )
        python.chmod(0o755)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original.encode())
        self.assertIn(f"Could not check {config}: Python 3.11+ is required", result.stdout)
        self.assertIn("add [mcp_servers.ccp] manually", result.stdout)
        self.assertIn("the Codex MCP config was not written", result.stdout)
        self.assertNotIn(f"Could not parse {config}", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)

    def test_codex_config_short_write_leaves_the_original_untouched(self):
        # The python3 wrapper makes the write of the new content stop short
        # with ENOSPC inside the installer's own Codex process, so no
        # privilege level or file-size limit is needed to reproduce it.
        self.mcp_bridge_fixture()
        codex_dir = self.home_dir / ".codex"
        codex_dir.mkdir(parents=True)
        codex_config = codex_dir / "config.toml"
        original = '[mcp_servers.other]\ncommand = "o"\n'
        codex_config.write_bytes(original.encode())
        codex_config.chmod(0o640)
        self.codex_python_hooks()
        short = self.root / "short-write-happened"
        with patch.dict(os.environ, CODEX_TEST_SHORT_WRITE=str(short)):
            result, _ = self.install("--client")
        self.assertTrue(short.exists(), "the injected short write never ran")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(
            re.sub(r"\x1b\[[0-9;]*m", "", result.stdout).splitlines()[-1],
            "Done, with warnings: the Codex MCP config was not written; see above.",
        )
        self.assertNotIn(f"Added to {codex_config}", result.stdout)
        self.assertIn(f"Could not update {codex_config}", result.stdout)
        self.assertEqual(codex_config.read_bytes(), original.encode())
        self.assertEqual(codex_config.stat().st_mode & 0o777, 0o640)
        self.assertEqual(
            sorted(path.name for path in codex_dir.iterdir()),
            ["config.toml", "config.toml.ccp-lock"],
        )
        self.assertNotIn("Traceback", result.stderr)
        with open(f"{codex_config}.ccp-lock", "a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_symlinked_codex_config_keeps_its_link_and_mode(self):
        """Compatibility check: the link and mode survive; it also passes on main."""
        self.mcp_bridge_fixture()
        codex_dir = self.home_dir / ".codex"
        codex_dir.mkdir(parents=True)
        target = self.root / "dotfiles/codex.toml"
        target.parent.mkdir()
        original = '[mcp_servers.other]\ncommand = "o"\n'
        target.write_bytes(original.encode())
        target.chmod(0o640)
        config = codex_dir / "config.toml"
        config.symlink_to(target)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(config.is_symlink())
        self.assertEqual(config.resolve(), target.resolve())
        self.assertTrue(target.read_text().startswith(original))
        self.assertEqual(target.read_text().count("[mcp_servers.ccp]"), 1)
        self.assertEqual(target.stat().st_mode & 0o777, 0o640)
        self.assertEqual(sorted(path.name for path in target.parent.iterdir()), ["codex.toml"])

    def test_codex_append_keeps_the_config_inode_mode_and_acl(self):
        config, original = self.codex_config_without_ccp()
        config.chmod(0o640)
        acl_applied = False
        if sys.platform == "darwin":
            acl = subprocess.run(  # noqa: S603 -- fixed macOS chmod and a test-owned file.
                ["/bin/chmod", "+a", "group:everyone allow read", str(config)],
                capture_output=True,
                check=False,
            )
            acl_applied = acl.returncode == 0

        def acl_entries():
            listing = subprocess.run(  # noqa: S603 -- fixed macOS ls and a test-owned file.
                ["/bin/ls", "-le", str(config)], capture_output=True, text=True, check=True
            ).stdout
            return [line.strip() for line in listing.splitlines()[1:]]

        before_inode = config.stat().st_ino
        before_acl = acl_entries() if acl_applied else []
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"Added to {config}", result.stdout)
        self.assertTrue(config.read_text().startswith(original))
        self.assertEqual(config.stat().st_ino, before_inode, "the config must not be replaced")
        self.assertEqual(config.stat().st_mode & 0o777, 0o640)
        if acl_applied:
            self.assertTrue(any("everyone allow read" in entry for entry in before_acl))
            self.assertEqual(acl_entries(), before_acl)

    def edit_config_after_the_installer_read_it(self, config, extra, **env):
        """Append to the config in place while the installer sits between its read and its write."""
        read = self.root / "codex-config-read"
        waiter = self.spawn_installer(CODEX_TEST_READ=str(read), **env)
        self.wait_for_marker(waiter, read, "read the config")
        with open(config, "ab") as other:
            other.write(extra.encode())
        Path(f"{read}.go").touch()
        output, errors = waiter.communicate(timeout=60)
        self.assertEqual(waiter.returncode, 0, output + errors)
        self.assertNotIn(f"Added to {config}", output)
        self.assertIn(f"Could not update {config}", output)
        self.assertIn("the Codex MCP config was not written", output)
        self.assertNotIn("Traceback", errors)
        return output

    def test_in_place_edit_after_the_read_is_never_overwritten_or_truncated(self):
        config, original = self.codex_config_without_ccp()
        extra = "\n# appended by another editor\n"
        short = self.root / "short-write-happened"
        self.edit_config_after_the_installer_read_it(
            config, extra, CODEX_TEST_SHORT_WRITE=str(short)
        )
        self.assertFalse(short.exists(), "the installer must not write over a changed config")
        self.assertEqual(config.read_bytes(), (original + extra).encode())

    def test_in_place_ccp_entry_added_after_the_read_is_not_duplicated(self):
        config, original = self.codex_config_without_ccp()
        extra = '\n[mcp_servers.ccp]\ncommand = "theirs"\n'
        self.edit_config_after_the_installer_read_it(config, extra)
        self.assertEqual(config.read_bytes(), (original + extra).encode())
        self.assertEqual(config.read_text().count("[mcp_servers.ccp]"), 1)

    def test_zero_byte_write_failure_never_removes_an_identical_entry_saved_by_another_writer(self):
        config, original = self.codex_config_without_ccp()
        self.codex_python_hooks()
        # The write fails having stored nothing, and another process then
        # saves exactly the entry this installer meant to add.
        with patch.dict(os.environ, CODEX_TEST_ZERO_WRITE_PATH=str(config)):
            result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        content = config.read_text()
        self.assertTrue(content.startswith(original))
        self.assertEqual(content.count("[mcp_servers.ccp]"), 1)
        self.assertIsInstance(tomllib.loads(content)["mcp_servers"]["ccp"], dict)
        self.assertIn(f"Could not update {config}", result.stdout)
        self.assertIn("the Codex MCP config was not written", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)
        self.assertNotIn("Traceback", result.stderr)

    def test_failed_write_does_not_truncate_another_writers_bytes(self):
        config, original = self.codex_config_without_ccp()
        extra = "\n# appended during our write\n"
        short = self.root / "short-write-happened"
        self.codex_python_hooks()
        with patch.dict(
            os.environ,
            CODEX_TEST_SHORT_WRITE=str(short),
            CODEX_TEST_CONCURRENT_APPEND=f"{config}|{extra}",
        ):
            result, _ = self.install("--client")
        self.assertTrue(short.exists(), "the injected short write never ran")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        content = config.read_bytes()
        self.assertTrue(content.startswith((original + extra).encode()))
        self.assertEqual(len(content), len((original + extra).encode()) + 12)
        self.assertIn(f"Could not update {config} cleanly", result.stdout)
        self.assertIn("may need manual repair", result.stdout)
        self.assertIn("the Codex MCP config was not written", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)
        self.assertNotIn("Traceback", result.stderr)

    def test_read_only_codex_config_is_left_alone_with_a_warning(self):
        config, original = self.codex_config_without_ccp()
        self.codex_python_hooks()
        # Root bypasses mode bits, so the denial is also injected where the
        # installer opens the config for writing; this runs on every host.
        variants = [("injected denial", {"CODEX_TEST_DENY_WRITE": "1"})]
        if os.geteuid() != 0:
            variants.append(("mode 0444", {}))
        for label, env in variants:
            with self.subTest(label), patch.dict(os.environ, env):
                config.chmod(0o444 if label == "mode 0444" else 0o644)
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_bytes(), original.encode())
                self.assertIn(f"Could not update {config}", result.stdout)
                self.assertIn("the Codex MCP config was not written", result.stdout)
                self.assertNotIn(f"Added to {config}", result.stdout)
                self.assertNotIn("Traceback", result.stderr)
                self.assertEqual(
                    sorted(path.name for path in config.parent.iterdir()),
                    ["config.toml", "config.toml.ccp-lock"],
                )

    def test_deeply_nested_codex_config_asks_for_repair_without_a_traceback(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".codex/config.toml"
        config.parent.mkdir(parents=True)
        original = ("a = " + "[" * 100000 + "]" * 100000 + "\n").encode()
        config.write_bytes(original)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original)
        self.assertIn(f"Could not parse {config}; repair the TOML", result.stdout)
        self.assertNotIn("Traceback", result.stderr)
        self.assertNotIn("RecursionError", result.stderr)

    def test_cursor_config_create_failure_is_reported_honestly(self):
        # A directory where install.sh expects to create a file fails the
        # redirect with EISDIR regardless of permissions, unlike a
        # chmod-based denial that root silently bypasses.
        self.mcp_bridge_fixture()
        cursor_dir = self.home_dir / ".cursor"
        cursor_dir.mkdir(parents=True)
        cursor_config = cursor_dir / "mcp.json"
        cursor_config.mkdir()
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(
            re.sub(r"\x1b\[[0-9;]*m", "", result.stdout).splitlines()[-1],
            "Done, with warnings: the Cursor MCP config was not written; see above.",
        )
        self.assertNotIn(f"Created {cursor_config}", result.stdout)
        self.assertIn(f"Could not create {cursor_config}", result.stdout)

    def native_entry(self):
        return {
            "command": str(self.home_dir / ".ccp-mcp/venv/bin/ccp-mcp-server"),
            "env": {"CCP_CLIENT_BIN": f"{self.install_dir}/ccp-client"},
        }

    def assert_no_json_stage_files(self, *configs):
        for config in configs:
            self.assertEqual(list(config.parent.glob(config.name + ".ccp-*")), [], config)

    def json_backups(self, config):
        return sorted(config.parent.glob(config.name + ".backup.*"))

    def last_line(self, result):
        return re.sub(r"\x1b\[[0-9;]*m", "", result.stdout).splitlines()[-1]

    def json_python_hooks(self, hook, path="", text=""):
        """Wrap python3 so the installer's JSON host process is disturbed at one chosen point."""
        python = self.bin_dir / "python3"
        python.write_text(
            f"#!{sys.executable}\n"
            """import os, signal, sys
if sys.argv[1:3] == ['-I', '-'] and sys.argv[3] in ('create', 'update', 'print'):
    source = sys.stdin.read()
    hook = os.environ['JSON_TEST_HOOK']
    target = os.environ['JSON_TEST_PATH']
    text = os.environ['JSON_TEST_TEXT'].encode()
    real_fsync, real_replace, real_link = os.fsync, os.replace, os.link
    fired = []
    def hooked_fsync(fd):
        fired.append(fd)
        if len(fired) == (2 if hook == 'backup-edit' else 1):
            if hook in ('edit', 'backup-edit'):
                with open(target, 'r+b') as other:
                    other.truncate(0)
                    other.write(text)
            elif hook == 'swap':
                with open(target + '.editor', 'wb') as other:
                    other.write(text)
                real_replace(target + '.editor', target)
            elif hook == 'term':
                os.kill(os.getpid(), signal.SIGTERM)
        return real_fsync(fd)
    def failing_replace(source_path, destination):
        raise OSError(28, 'No space left on device')
    def racing_link(source_path, destination):
        with open(destination, 'wb') as other:
            other.write(text)
        return real_link(source_path, destination)
    if hook in ('edit', 'backup-edit', 'swap', 'term'):
        os.fsync = hooked_fsync
    elif hook == 'enospc':
        os.replace = failing_replace
    elif hook == 'link':
        os.link = racing_link
    elif hook == 'deny':
        os.access = lambda *args, **kwargs: False
    sys.argv = sys.argv[2:]
    exec(compile(source, '<installer>', 'exec'), {'__name__': '__main__'})
else:
    os.execv(sys.executable, [sys.executable, *sys.argv[1:]])
"""
        )
        python.chmod(0o755)
        return {"JSON_TEST_HOOK": hook, "JSON_TEST_PATH": str(path), "JSON_TEST_TEXT": text}

    def test_json_hosts_keep_unrelated_settings_text_and_mode(self):
        self.mcp_bridge_fixture()
        original = {
            "numStartups": 7,
            "note": "café ✓ 日本",
            "projects": {"/work": {"mcpServers": {"project": {"command": "p"}}}},
            "mcpServers": {"other": {"command": "keep-me", "env": {"A": "1"}}},
            "tail": [1.5, None, True, 12345678901234567890],
        }
        claude = self.home_dir / ".claude.json"
        cursor = self.home_dir / ".cursor/mcp.json"
        cursor.parent.mkdir()
        for newline in ("\n", ""):
            with self.subTest(trailing_newline=bool(newline)):
                text = json.dumps(original, indent=2, ensure_ascii=False) + newline
                for config in (claude, cursor):
                    config.write_text(text, encoding="utf-8")
                    config.chmod(0o640)
                    for stale in self.json_backups(config):
                        stale.unlink()
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                expected = json.loads(text)
                expected["mcpServers"]["ccp"] = self.native_entry()
                for config in (claude, cursor):
                    self.assertIn(f"Added to {config}", result.stdout)
                    written = config.read_text(encoding="utf-8")
                    # Only the new entry differs: same layout, raw UTF-8, same final newline.
                    self.assertEqual(
                        written, json.dumps(expected, indent=2, ensure_ascii=False) + newline
                    )
                    self.assertEqual(config.stat().st_mode & 0o777, 0o640)
                    backups = self.json_backups(config)
                    self.assertEqual(len(backups), 1, backups)
                    self.assertEqual(backups[0].read_text(encoding="utf-8"), text)
                    self.assertEqual(backups[0].stat().st_mode & 0o777, 0o600)
                    self.assertIn(f"The previous version was saved as {backups[0]}", result.stdout)
                    self.assert_no_json_stage_files(config)
                self.assertEqual(self.last_line(result), "Done.")

    def test_json_hosts_quote_special_characters_in_paths(self):
        home = self.root / "o'brien \\h"
        shutil.copytree(self.home_dir, home, symlinks=True)
        install_dir = self.root / "in\"st'all\\new'+__import__('os').system('touch PWNED')+'"
        install_dir.mkdir()
        with patch.object(self, "home_dir", home), patch.object(self, "install_dir", install_dir):
            self.mcp_bridge_fixture()
            claude = home / ".claude.json"
            claude.write_text('{"projects": {}}\n')
            (home / ".cursor").mkdir()
            result, _ = self.install("--client")
            entry = self.native_entry()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertEqual(list(self.root.rglob("PWNED")), [])
        self.assertEqual(
            json.loads(claude.read_text()), {"projects": {}, "mcpServers": {"ccp": entry}}
        )
        cursor = home / ".cursor/mcp.json"
        self.assertEqual(json.loads(cursor.read_text()), {"mcpServers": {"ccp": entry}})
        self.assertEqual(cursor.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.last_line(result), "Done.")

    def test_printed_mcp_block_is_valid_json_for_special_paths(self):
        self.mcp_bridge_fixture()
        install_dir = self.root / 'in"st\\all'
        install_dir.mkdir()
        with patch.object(self, "install_dir", install_dir):
            result, _ = self.install("--client")
            entry = self.native_entry()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        output = re.sub(r"\x1b\[[0-9;]*m", "", result.stdout)
        start = output.index("{", output.index("No MCP host configs found"))
        block, _ = json.JSONDecoder().raw_decode(output, start)
        self.assertEqual(block, {"ccp": entry})

    def test_linked_json_hosts_are_not_rewritten(self):
        self.mcp_bridge_fixture()
        dotfiles = self.root / "dotfiles"
        dotfiles.mkdir()
        original = b'{"mcpServers": {"other": {"command": "o"}}}\n'
        real_claude = dotfiles / "claude.json"
        real_claude.write_bytes(original)
        claude = self.home_dir / ".claude.json"
        claude.symlink_to(real_claude)
        real_cursor = dotfiles / "cursor.json"
        real_cursor.write_bytes(original)
        cursor = self.home_dir / ".cursor/mcp.json"
        cursor.parent.mkdir()
        os.link(real_cursor, cursor)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(claude.is_symlink())
        self.assertEqual(real_claude.read_bytes(), original)
        self.assertEqual(real_cursor.read_bytes(), original)
        self.assertEqual(cursor.stat().st_nlink, 2)
        self.assertEqual(sorted(p.name for p in dotfiles.iterdir()), ["claude.json", "cursor.json"])
        self.assertEqual(list(self.home_dir.glob(".claude.json.*")), [])
        self.assertEqual(list(cursor.parent.iterdir()), [cursor])
        for config in (claude, cursor):
            self.assertIn(
                f"{config} is a symlink, sits under one, or has other hard links", result.stdout
            )
        self.assertIn('"CCP_CLIENT_BIN"', result.stdout)
        self.assertEqual(
            self.last_line(result),
            "Done, with warnings: the Claude MCP config was not written; "
            "the Cursor MCP config was not written; see above.",
        )

    def test_unusable_claude_config_is_left_unchanged_with_a_warning(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        parse = f"Could not parse {config} as UTF-8 JSON"
        unsafe = f'Cannot add "ccp" to {config} safely'
        cases = {
            "malformed": (b"{not json", parse),
            "empty": (b"", parse),
            "not UTF-8": (b'{"a": "\xff"}', parse),
            "byte order mark": (b"\xef\xbb\xbf{}", parse),
            "deeply nested": (b"[" * 100000 + b"]" * 100000, parse),
            "nested setting": (b'{"custom":' + b"[" * 256 + b"]" * 256 + b"}", parse),
            "array": (b"[]", unsafe),
            "servers array": (b'{"mcpServers": []}', unsafe),
            "servers null": (b'{"mcpServers": null}', unsafe),
            "repeated key": (b'{"a": 1, "a": 2}', unsafe),
            "rounded number": (b'{"n": 1.0000000000000001}', unsafe),
            "NaN": (b'{"n": NaN}', parse),
            "infinity": (b'{"n": Infinity}', parse),
            "negative infinity": (b'{"n": -Infinity}', parse),
            "overflowing number": (b'{"n": 1e400}', unsafe),
            "underflowing number": (b'{"n": 1e-400}', unsafe),
        }
        for label, (original, message) in cases.items():
            with self.subTest(label):
                config.write_bytes(original)
                result, _ = self.install("--client")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_bytes(), original)
                self.assertIn(message, result.stdout)
                self.assertNotIn(f"Added to {config}", result.stdout)
                self.assertNotIn("Traceback", result.stderr)
                self.assertEqual(self.json_backups(config), [])
                self.assert_no_json_stage_files(config)
                self.assertEqual(
                    self.last_line(result),
                    "Done, with warnings: the Claude MCP config was not written; see above.",
                )

    def test_existing_json_ccp_entry_is_kept_byte_for_byte(self):
        self.mcp_bridge_fixture()
        original = b'{"mcpServers":{"ccp":{"command":"/custom"}},"x":"\\u00e9"}'
        claude = self.home_dir / ".claude.json"
        cursor = self.home_dir / ".cursor/mcp.json"
        cursor.parent.mkdir()
        for config in (claude, cursor):
            config.write_bytes(original)
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for config in (claude, cursor):
            self.assertEqual(config.read_bytes(), original)
            self.assertIn(f"{config} already configured", result.stdout)
            self.assertEqual(self.json_backups(config), [])
        self.assertEqual(self.last_line(result), "Done.")

    def test_json_config_changed_during_the_update_is_not_overwritten(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        original = '{"projects": {}}\n'
        theirs = '{"projects": {"/new": {}}, "saved": "by Claude Code"}\n'
        for hook in ("edit", "backup-edit", "swap"):
            with self.subTest(hook=hook):
                config.write_text(original)
                env = self.json_python_hooks(hook, config, theirs)
                result, _ = self.install("--client", env_changes=env)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_text(), theirs)
                self.assertIn(
                    f"{config} changed while the installer was updating it", result.stdout
                )
                self.assertIn("Quit Claude and re-run", result.stdout)
                self.assertNotIn(f"Added to {config}", result.stdout)
                self.assertNotIn("Traceback", result.stderr)
                self.assertEqual(self.json_backups(config), [])
                self.assert_no_json_stage_files(config)

    def test_failed_json_rename_reports_the_error_and_cleans_up(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        original = b'{"projects": {}}\n'
        config.write_bytes(original)
        env = self.json_python_hooks("enospc", config)
        result, _ = self.install("--client", env_changes=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original)
        self.assertIn(f"Could not update {config}: No space left on device", result.stdout)
        self.assertNotIn("Traceback", result.stderr)
        self.assertEqual(self.json_backups(config), [])
        self.assert_no_json_stage_files(config)
        self.assertEqual(
            self.last_line(result),
            "Done, with warnings: the Claude MCP config was not written; see above.",
        )

    def test_interrupted_json_write_leaves_the_original_and_no_temp_file(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        original = b'{"projects": {}}\n'
        config.write_bytes(original)
        env = self.json_python_hooks("term", config)
        result, _ = self.install("--client", env_changes=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original)
        self.assertIn(f"Could not update {config}", result.stdout)
        self.assertNotIn(f"Added to {config}", result.stdout)
        self.assertEqual(self.json_backups(config), [])
        self.assert_no_json_stage_files(config)
        self.assertEqual(sorted(p.name for p in self.home_dir.glob(".claude*")), [".claude.json"])

    def test_cursor_config_created_meanwhile_is_never_replaced(self):
        self.mcp_bridge_fixture()
        cursor = self.home_dir / ".cursor/mcp.json"
        cursor.parent.mkdir()
        theirs = '{"mcpServers": {"saved": {"command": "by Cursor"}}}\n'
        env = self.json_python_hooks("link", cursor, theirs)
        result, _ = self.install("--client", env_changes=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(cursor.read_text(), theirs)
        self.assertIn(f"{cursor} changed while the installer was updating it", result.stdout)
        self.assertNotIn(f"Created {cursor}", result.stdout)
        self.assertEqual(list(cursor.parent.iterdir()), [cursor])

    def test_read_only_json_config_is_left_alone(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        original = b'{"projects": {}}\n'
        # Root ignores mode bits, so the denial is also injected; this runs on every host.
        variants = [("injected denial", "deny")]
        if os.geteuid() != 0:
            variants.append(("mode 0444", ""))
        config.write_bytes(original)
        for label, hook in variants:
            with self.subTest(label):
                config.chmod(0o444 if label == "mode 0444" else 0o644)
                env = self.json_python_hooks(hook, config)
                result, _ = self.install("--client", env_changes=env)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(config.read_bytes(), original)
                self.assertIn(f"{config} is read-only for this user", result.stdout)
                self.assertEqual(self.json_backups(config), [])
                self.assert_no_json_stage_files(config)

    def test_installed_json_entry_is_removed_by_uninstall(self):
        self.mcp_bridge_fixture()
        config = self.home_dir / ".claude.json"
        original = '{"note": "café", "mcpServers": {"other": {"command": "o"}}}\n'
        config.write_text(original, encoding="utf-8")
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("ccp", json.loads(config.read_text(encoding="utf-8"))["mcpServers"])
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(json.loads(config.read_text(encoding="utf-8")), json.loads(original))

    def workspace_fixture(self):
        """A bridge with both entry points and the three supported host configs."""
        self.mcp_bridge_fixture()
        workspace = self.home_dir / ".ccp-mcp/venv/bin/ccp-workspace-mcp"
        workspace.write_text("stub")
        workspace.chmod(0o755)
        claude = self.home_dir / ".claude.json"
        claude.write_text(
            json.dumps({"note": "café", "mcpServers": {"other": {"command": "keep"}}}, indent=2)
            + "\n"
        )
        cursor = self.home_dir / ".cursor/mcp.json"
        cursor.parent.mkdir(parents=True)
        cursor.write_text("{}\n")
        codex = self.home_dir / ".codex/config.toml"
        codex.parent.mkdir(parents=True)
        codex.write_text('model = "x"\n')
        return {"claude": claude, "cursor": cursor}, codex, str(workspace)

    def test_client_install_without_workspace_flag_registers_only_the_native_bridge(self):
        hosts, codex, _ = self.workspace_fixture()
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for path in hosts.values():
            self.assertNotIn("ccp-workspace", path.read_text())
        servers = tomllib.loads(codex.read_text())["mcp_servers"]
        self.assertIn("ccp", servers)
        self.assertNotIn("ccp-workspace", servers)
        self.assertFalse((self.home_dir / ".ccp-client").exists())

    def test_workspace_flag_registers_workspace_bridge_beside_native_entry(self):
        hosts, codex, workspace = self.workspace_fixture()
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        profiles = self.home_dir / ".ccp-client/workspace-mcp.json"
        expected = {
            "command": workspace,
            "env": {
                "CCP_WORKSPACE_CONFIG": str(profiles),
                "CCP_CLIENT_BIN": str(self.install_dir / "ccp-client"),
            },
        }
        for path in hosts.values():
            config = json.loads(path.read_text())
            self.assertEqual(config["mcpServers"]["ccp-workspace"], expected)
            self.assertTrue(path.read_text().endswith("\n"))
            self.assertEqual([p.name for p in path.parent.glob(path.name + ".ccp-*")], [])
        self.assertIn('"note": "café"', hosts["claude"].read_text())
        claude = json.loads(hosts["claude"].read_text())
        self.assertEqual(claude["mcpServers"]["other"], {"command": "keep"})
        servers = tomllib.loads(codex.read_text())["mcp_servers"]
        self.assertEqual(servers["ccp-workspace"], expected)
        self.assertIn("ccp", servers)
        self.assertIn(f"Added ccp-workspace to {codex}", result.stdout)
        # The bridge refuses an empty profile list, so the installer never
        # writes one; it says where the profiles go instead.
        self.assertFalse(profiles.exists())
        self.assertIn(
            f"reads its profiles from {profiles}, which does not exist yet", result.stdout
        )
        self.assertIn("Enroll in a workspace with an enrollment link:", result.stdout)
        self.assertNotIn("workspace MCP config was not written", result.stdout)

    def test_workspace_flag_keeps_existing_entries_and_profile_config(self):
        hosts, codex, _ = self.workspace_fixture()
        custom = {"command": "/opt/custom/ccp-workspace-mcp", "env": {"A": "1"}}
        for path in hosts.values():
            path.write_text(json.dumps({"mcpServers": {"ccp-workspace": custom}}))
        codex.write_text('[mcp_servers.ccp-workspace]\ncommand = "custom"\n')
        client_home = self.root / "client home"
        client_home.mkdir()
        profiles = client_home / "workspace-mcp.json"
        profiles.write_text('{"format": 1, "profiles": {"work": "/p"}}\n')
        profiles.chmod(0o600)
        result, _ = self.install(
            "--client", "--workspace-mcp", env_changes={"CCP_CLIENT_HOME": str(client_home)}
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name, path in hosts.items():
            servers = json.loads(path.read_text())["mcpServers"]
            self.assertEqual(servers["ccp-workspace"], custom, name)
            self.assertIn(f"{path} already has a ccp-workspace entry; it was kept", result.stdout)
        self.assertEqual(
            tomllib.loads(codex.read_text())["mcp_servers"]["ccp-workspace"], {"command": "custom"}
        )
        self.assertEqual(profiles.read_text(), '{"format": 1, "profiles": {"work": "/p"}}\n')
        self.assertEqual(profiles.stat().st_mode & 0o777, 0o600)
        self.assertIn(f"Workspace profiles are read from {profiles}", result.stdout)

        profiles.chmod(0o644)
        result, _ = self.install(
            "--client", "--workspace-mcp", env_changes={"CCP_CLIENT_HOME": str(client_home)}
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"{profiles} is readable by other users", result.stdout)
        self.assertEqual(profiles.stat().st_mode & 0o777, 0o644)

    def test_workspace_entry_keeps_special_characters_in_paths(self):
        hosts, codex, _ = self.workspace_fixture()
        quoted = self.root / "in\"st'all\\dir"
        quoted.mkdir()
        client_home = self.root / 'o\'brien "home"'
        with patch.object(self, "install_dir", quoted):
            result, _ = self.install(
                "--client", "--workspace-mcp", env_changes={"CCP_CLIENT_HOME": str(client_home)}
            )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        expected = {
            "CCP_WORKSPACE_CONFIG": str(client_home / "workspace-mcp.json"),
            "CCP_CLIENT_BIN": str(quoted / "ccp-client"),
        }
        for path in hosts.values():
            self.assertEqual(
                json.loads(path.read_text())["mcpServers"]["ccp-workspace"]["env"], expected
            )
        env = tomllib.loads(codex.read_text())["mcp_servers"]["ccp-workspace"]["env"]
        self.assertEqual(env, expected)

    def test_workspace_flag_never_writes_through_a_symlinked_config(self):
        hosts, _, _ = self.workspace_fixture()
        real = self.root / "dotfiles-cursor.json"
        real.write_text('{"mcpServers": {}}\n')
        hosts["cursor"].unlink()
        hosts["cursor"].symlink_to(real)
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("ccp-workspace", real.read_text())
        self.assertIn(f"{hosts['cursor']} is a symlink and was not edited", result.stdout)
        self.assertIn("the Cursor workspace MCP config was not written", result.stdout)

    def test_workspace_flag_without_workspace_entry_point_warns(self):
        hosts, _, workspace = self.workspace_fixture()
        os.unlink(workspace)
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"Workspace bridge not found at {workspace}", result.stdout)
        self.assertNotIn("ccp-workspace", hosts["claude"].read_text())
        self.assertIn("the workspace MCP config was not written", result.stdout)

    def test_workspace_and_native_entries_share_one_write_and_reinstall_is_idle(self):
        hosts, codex, workspace = self.workspace_fixture()
        claude, cursor = hosts["claude"], hosts["cursor"]
        before = claude.read_bytes()
        cursor.unlink()
        profiles = self.home_dir / ".ccp-client/workspace-mcp.json"
        profiles.parent.mkdir()
        profile_bytes = b'{"format": 1, "profiles": {"work": "/p"}}\n'
        profiles.write_bytes(profile_bytes)
        profiles.chmod(0o600)
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for path in hosts.values():
            servers = json.loads(path.read_bytes())["mcpServers"]
            self.assertEqual(servers["ccp"], self.native_entry())
            self.assertEqual(servers["ccp-workspace"]["command"], workspace)
        self.assertEqual(cursor.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.json_backups(cursor), [])
        backups = self.json_backups(claude)
        self.assertEqual(len(backups), 1)
        self.assertEqual(backups[0].read_bytes(), before)
        saved = {p: p.read_bytes() for p in (claude, cursor, codex)}
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for path, data in saved.items():
            self.assertEqual(path.read_bytes(), data)
        self.assertEqual(self.json_backups(claude), backups)
        self.assertEqual(self.json_backups(cursor), [])
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(json.loads(claude.read_bytes()), json.loads(before))
        self.assertEqual(json.loads(cursor.read_bytes())["mcpServers"], {})
        self.assertEqual(codex.read_bytes(), saved[codex])
        self.assertIn("[mcp_servers.ccp-workspace]", result.stdout)
        self.assertEqual(profiles.read_bytes(), profile_bytes)

    def test_workspace_upgrade_does_not_retry_over_a_concurrent_host_edit(self):
        hosts, codex, workspace = self.workspace_fixture()
        codex.unlink()
        hosts["cursor"].unlink()
        hosts["cursor"].parent.rmdir()
        claude = hosts["claude"]
        custom = {"command": "/opt/custom/native"}
        theirs = json.dumps({"projects": {"a": 1}, "mcpServers": {"ccp": custom}})
        env = self.json_python_hooks("backup-edit", claude, theirs)
        result, _ = self.install("--client", "--workspace-mcp", env_changes=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(claude.read_text(), theirs)
        self.assertIn(f"{claude} changed while the installer was updating it", result.stdout)
        self.assertEqual(self.json_backups(claude), [])
        self.assert_no_json_stage_files(claude)
        (self.bin_dir / "python3").unlink()
        result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        updated = json.loads(claude.read_text())
        self.assertEqual(updated["projects"], {"a": 1})
        self.assertEqual(updated["mcpServers"]["ccp"], custom)
        self.assertEqual(updated["mcpServers"]["ccp-workspace"]["command"], workspace)
        self.assertEqual([p.read_text() for p in self.json_backups(claude)], [theirs])

    def test_workspace_manual_setup_prints_both_entries_in_one_json_block(self):
        self.mcp_bridge_fixture()
        workspace = self.home_dir / ".ccp-mcp/venv/bin/ccp-workspace-mcp"
        workspace.write_text("stub")
        client_home = self.root / 'a"b=--entry\\client'
        result, _ = self.install(
            "--client", "--workspace-mcp", env_changes={"CCP_CLIENT_HOME": str(client_home)}
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        start = result.stdout.index("{", result.stdout.index("No MCP host configs found"))
        block, _ = json.JSONDecoder().raw_decode(result.stdout, start)
        self.assertEqual(block["ccp"], self.native_entry())
        self.assertEqual(block["ccp-workspace"]["command"], str(workspace))
        self.assertEqual(
            block["ccp-workspace"]["env"],
            {
                "CCP_CLIENT_BIN": str(self.install_dir / "ccp-client"),
                "CCP_WORKSPACE_CONFIG": str(client_home / "workspace-mcp.json"),
            },
        )

    def test_workspace_entry_uses_an_absolute_client_for_a_relative_install_dir(self):
        hosts, codex, _ = self.workspace_fixture()
        with patch.object(self, "install_dir", Path("relative-bin")):
            result, _ = self.install("--client", "--workspace-mcp")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        entries = [json.loads(path.read_bytes())["mcpServers"] for path in hosts.values()]
        entries.append(tomllib.loads(codex.read_text())["mcp_servers"])
        for servers in entries:
            binary = Path(servers["ccp-workspace"]["env"]["CCP_CLIENT_BIN"])
            self.assertTrue(binary.is_absolute(), binary)
            self.assertTrue(binary.samefile(self.root / "relative-bin/ccp-client"))

    def test_workspace_relative_home_warns_and_keeps_native_install(self):
        hosts, codex, _ = self.workspace_fixture()
        result, _ = self.install(
            "--client", "--workspace-mcp", env_changes={"CCP_CLIENT_HOME": "relative"}
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("CCP_CLIENT_HOME must be an absolute path", result.stdout)
        for path in hosts.values():
            servers = json.loads(path.read_bytes())["mcpServers"]
            self.assertEqual(servers["ccp"], self.native_entry())
            self.assertNotIn("ccp-workspace", servers)
        self.assertEqual(
            tomllib.loads(codex.read_text())["mcp_servers"], {"ccp": self.native_entry()}
        )

    def test_workspace_flag_is_rejected_with_docker_or_uninstall(self):
        for args, message in (
            (("--docker", "--workspace-mcp"), "cannot be combined with --docker"),
            (("--uninstall", "--workspace-mcp"), "cannot be combined with: --workspace-mcp"),
        ):
            with self.subTest(args=args):
                result, calls = self.install(*args)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message, result.stdout + result.stderr)
                self.assertFalse(any(call[0] in ("docker", "curl", "pip") for call in calls))

    def test_source_success_publishes_executable_bytes(self):
        self.source_fixture()
        result, _ = self.install("--client", "--from-source")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        target = self.install_dir / "ccp-client"
        self.assertEqual(target.read_bytes(), b"replacement-client")
        self.assertNotEqual(target.stat().st_mode & 0o111, 0)
        self.assertEqual(target.stat().st_mode & 0o777, 0o755)
        self.assertIn("Done.", result.stdout)

    def install(self, *args, failure="", env_changes=None):
        env = dict(
            os.environ,
            HOME=str(self.home_dir),
            TMPDIR=str(self.root),
            PATH=f"{self.bin_dir}:{os.environ['PATH']}",
            NIGHTLY_TEST_LOG=str(self.log),
            NIGHTLY_TEST_FIXTURES=str(self.fixtures),
            NIGHTLY_TEST_FAILURE=failure,
        )
        for name, value in (env_changes or {}).items():
            if value is None:
                env.pop(name, None)
            else:
                env[name] = value
        argv = ["bash", str(self.installer), "--install-dir", str(self.install_dir), *args]
        # The real installer runs against isolated download, Docker, Git and pip doubles.
        result = subprocess.run(  # noqa: S603
            argv, cwd=self.root, env=env, capture_output=True, text=True, start_new_session=True
        )
        calls = (
            [json.loads(line) for line in self.log.read_text().splitlines()]
            if self.log.exists()
            else []
        )
        return result, calls

    def uninstall_fixture(self, install_dir=None):
        """Lay out what the installers create, plus user data they must not touch."""
        target = install_dir or self.install_dir
        target.mkdir(parents=True, exist_ok=True)
        for name in ("ccp-client", "ccp-server"):
            (target / name).write_bytes(b"binary")
        (target / "ccp-nightly.json").write_text("{}")
        (target / "ccp").symlink_to("ccp-client")
        bridge = self.home_dir / ".ccp-mcp/venv/bin/ccp-mcp-server"
        bridge.parent.mkdir(parents=True, exist_ok=True)
        bridge.write_text("bridge")
        (bridge.parent.parent / "pyvenv.cfg").write_text("home = /usr/bin\n")
        (bridge.parent.parent / ".ccp-installer").write_text("Created by the CCP installer.\n")
        self.bridge = str(bridge)
        hosts = {
            "claude": self.home_dir / ".claude.json",
            "cursor": self.home_dir / ".cursor/mcp.json",
        }
        ours = {"command": self.bridge, "env": {"CCP_CLIENT_BIN": str(target / "ccp-client")}}
        for path in hosts.values():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(
                json.dumps(
                    {
                        "numStartups": 7,
                        "note": "café",
                        "mcpServers": {"other": {"command": "keep-me"}, "ccp": ours},
                    },
                    indent=2,
                )
                + "\n"
            )
        codex = self.home_dir / ".codex/config.toml"
        codex.parent.mkdir(parents=True, exist_ok=True)
        codex.write_text('model = "x"\n\n[mcp_servers.ccp]\ncommand = "bridge"\n')
        key = self.home_dir / ".ccp-client/enrollments/one/client.key"
        key.parent.mkdir(parents=True, exist_ok=True)
        key.write_text("private key")
        return hosts, codex, key

    def test_uninstall_removes_installed_files_and_keeps_user_data(self):
        hosts, codex, key = self.uninstall_fixture()
        codex_before = codex.read_text()
        result, calls = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name in ("ccp-client", "ccp-server", "ccp-nightly.json", "ccp"):
            self.assertFalse((self.install_dir / name).is_symlink(), name)
            self.assertFalse((self.install_dir / name).exists(), name)
        self.assertTrue(self.install_dir.is_dir())
        self.assertFalse((self.home_dir / ".ccp-mcp").exists())
        for path in hosts.values():
            config = json.loads(path.read_text())
            self.assertEqual(config["numStartups"], 7)
            self.assertEqual(config["note"], "café")
            self.assertEqual(config["mcpServers"], {"other": {"command": "keep-me"}})
            self.assertTrue(path.read_text().endswith("\n"))
            self.assertEqual([p.name for p in path.parent.glob(path.name + ".ccp-*")], [])
        self.assertEqual(codex.read_text(), codex_before)
        self.assertIn("[mcp_servers.ccp]", result.stdout)
        self.assertEqual(key.read_text(), "private key")
        self.assertIn(str(self.home_dir / ".ccp-client"), result.stdout)
        self.assertIn("docker stop ccp-server && docker rm ccp-server", result.stdout)
        self.assertIn("docker volume rm ccp-server-data", result.stdout)
        self.assertFalse(any(call[0] in ("docker", "curl", "pip") for call in calls))

    def test_uninstall_twice_reports_nothing_left(self):
        _, _, key = self.uninstall_fixture()
        first, _ = self.install("--uninstall")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        self.assertNotIn("Nothing left to remove", first.stdout)
        second, _ = self.install("--uninstall")
        self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        self.assertIn("Nothing left to remove", second.stdout)
        self.assertNotIn("Removed", second.stdout)
        self.assertEqual(key.read_text(), "private key")

    def test_uninstall_keeps_a_ccp_alias_it_did_not_create(self):
        for kind in ("file", "other-link", "dangling"):
            with self.subTest(kind=kind):
                self.uninstall_fixture()
                alias = self.install_dir / "ccp"
                alias.unlink()
                if kind == "file":
                    alias.write_text("someone else's ccp")
                elif kind == "other-link":
                    (self.root / "elsewhere").write_text("tool")
                    alias.symlink_to(self.root / "elsewhere")
                else:
                    alias.symlink_to("missing-target")
                target = os.readlink(alias) if alias.is_symlink() else None
                result, _ = self.install("--uninstall")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(alias.exists() or alias.is_symlink())
                self.assertEqual(os.readlink(alias) if alias.is_symlink() else None, target)
                self.assertIn("was not created by this installer", result.stdout)
                self.assertFalse((self.install_dir / "ccp-client").exists())
                alias.unlink()

    def test_uninstall_keeps_ccp_entries_that_point_elsewhere(self):
        hosts, _, _ = self.uninstall_fixture()
        for path in hosts.values():
            config = json.loads(path.read_text())
            config["mcpServers"]["ccp"] = {"command": "/opt/other/ccp-mcp-server"}
            path.write_text(json.dumps(config))
        before = {name: path.read_bytes() for name, path in hosts.items()}
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name, path in hosts.items():
            self.assertEqual(path.read_bytes(), before[name])
            self.assertIn(f"{path} does not point at {self.bridge} and was kept", result.stdout)
        self.assertFalse((self.home_dir / ".ccp-mcp").exists())

    def test_uninstall_removes_only_the_workspace_entry_it_installed(self):
        hosts, _, _ = self.uninstall_fixture()
        workspace = self.home_dir / ".ccp-mcp/venv/bin/ccp-workspace-mcp"
        workspace.write_text("bridge")
        ours = {
            "command": str(workspace),
            "env": {"CCP_WORKSPACE_CONFIG": "/c", "CCP_CLIENT_BIN": "/b"},
        }
        foreign = {"command": "/opt/other/ccp-workspace-mcp"}
        for name, path in hosts.items():
            config = json.loads(path.read_text())
            config["mcpServers"]["ccp-workspace"] = ours if name == "claude" else foreign
            path.write_text(json.dumps(config, indent=2) + "\n")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(
            json.loads(hosts["claude"].read_text())["mcpServers"], {"other": {"command": "keep-me"}}
        )
        self.assertEqual(
            json.loads(hosts["cursor"].read_text())["mcpServers"],
            {"other": {"command": "keep-me"}, "ccp-workspace": foreign},
        )
        self.assertIn(
            f"the ccp-workspace entry from Claude config {hosts['claude']}", result.stdout
        )
        self.assertIn(
            f"The ccp-workspace entry in {hosts['cursor']} does not point at", result.stdout
        )

    def test_uninstall_leaves_unreadable_json_config_unchanged(self):
        hosts, _, _ = self.uninstall_fixture()
        hosts["claude"].write_text("{not json")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(hosts["claude"].read_text(), "{not json")
        self.assertIn("left unchanged", result.stdout)
        self.assertNotIn("ccp", json.loads(hosts["cursor"].read_text())["mcpServers"])

    def test_uninstall_does_not_edit_symlinked_configs_or_directories(self):
        hosts, _, _ = self.uninstall_fixture()
        dotfiles = self.root / "dotfiles"
        dotfiles.mkdir()
        real_claude = dotfiles / "claude.json"
        shutil.move(str(hosts["claude"]), real_claude)
        hosts["claude"].symlink_to(real_claude)
        real_cursor = dotfiles / "cursor"
        shutil.move(str(hosts["cursor"].parent), real_cursor)
        hosts["cursor"].parent.symlink_to(real_cursor)
        before = (real_claude.read_bytes(), (real_cursor / "mcp.json").read_bytes())
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(hosts["claude"].is_symlink())
        self.assertTrue(hosts["cursor"].parent.is_symlink())
        self.assertEqual(real_claude.read_bytes(), before[0])
        self.assertEqual((real_cursor / "mcp.json").read_bytes(), before[1])
        self.assertEqual(list(dotfiles.rglob("*.ccp-*")), [])
        self.assertIn(f"{hosts['claude']} is, or sits under, a symlink", result.stdout)
        self.assertIn(f"{hosts['cursor']} is, or sits under, a symlink", result.stdout)
        self.assertIn("Remove the", result.stdout)

    def test_uninstall_fails_when_a_config_cannot_be_read(self):
        hosts, _, _ = self.uninstall_fixture()
        hosts["claude"].unlink()
        hosts["claude"].mkdir()
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("is not a regular file", result.stdout)
        self.assertTrue(hosts["claude"].is_dir())
        self.assertNotIn("ccp", json.loads(hosts["cursor"].read_text())["mcpServers"])

    def test_uninstall_fails_when_a_config_is_unreadable(self):
        hosts, _, _ = self.uninstall_fixture()
        hosts["claude"].chmod(0)
        self.addCleanup(hosts["claude"].chmod, 0o600)
        before = hosts["claude"].stat().st_mode
        result, _ = self.install("--uninstall")
        hosts["claude"].chmod(0o600)
        if os.geteuid() == 0:
            # Permissions do not stop root, so the entry is simply removed.
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn("Could not read or update", result.stdout)
            self.assertIn("ccp", json.loads(hosts["claude"].read_text())["mcpServers"])
        self.assertEqual(before & 0o777, 0)

    def test_uninstall_does_not_edit_configs_under_a_symlinked_home(self):
        hosts, _, _ = self.uninstall_fixture()
        link = self.root / "home-link"
        link.symlink_to(self.home_dir)
        bridge = str(link / ".ccp-mcp/venv/bin/ccp-mcp-server")
        for path in hosts.values():
            path.write_text(path.read_text().replace(self.bridge, bridge))
        before = {name: path.read_bytes() for name, path in hosts.items()}
        result, _ = self.install("--uninstall", env_changes={"HOME": str(link)})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name, path in hosts.items():
            self.assertEqual(path.read_bytes(), before[name])
        self.assertEqual(list(self.home_dir.rglob("*.json.ccp-*")), [])
        self.assertIn("is, or sits under, a symlink", result.stdout)

    def test_uninstall_keeps_directories_that_hold_client_or_server_data(self):
        cases = {
            "client home in src": ("src", "CCP_CLIENT_HOME", "src/state"),
            "client home in venv": ("venv", "CCP_CLIENT_HOME", "venv/lib/profiles"),
            "server data in venv": ("venv", "CCP_SERVER_DATA_DIR", "venv/lib/state"),
            "server home in venv": ("venv", "CCP_SERVER_HOME", "venv/lib/nested/sessions"),
            "server home in src": ("src", "CCP_SERVER_HOME", "src/sessions"),
        }
        for label, (child, variable, relative) in cases.items():
            with self.subTest(case=label):
                self.uninstall_fixture()
                mcp_home = self.home_dir / ".ccp-mcp"
                (mcp_home / "src").mkdir(exist_ok=True)
                state = mcp_home / relative
                state.mkdir(parents=True)
                (state / "client.key").write_text("private key")
                result, _ = self.install("--uninstall", env_changes={variable: str(state)})
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual((state / "client.key").read_text(), "private key")
                self.assertTrue((mcp_home / child).is_dir())
                if child == "venv":
                    self.assertIn("which is CCP data", result.stdout)
                shutil.rmtree(mcp_home)
                for path in (self.home_dir / ".claude.json", self.home_dir / ".cursor/mcp.json"):
                    path.unlink(missing_ok=True)

    def test_uninstall_keeps_a_venv_it_cannot_prove_is_its_own(self):
        cases = {
            "no pyvenv.cfg": lambda venv: (venv / "pyvenv.cfg").unlink(),
            "no installer marker": lambda venv: (venv / ".ccp-installer").unlink(),
            "extra top-level user file": lambda venv: (venv / "notes.txt").write_text("mine"),
            "top-level sessions": lambda venv: (venv / "sessions/slug").mkdir(parents=True),
            "top-level data": lambda venv: (venv / "data").mkdir(),
        }
        for label, prepare in cases.items():
            with self.subTest(case=label):
                self.uninstall_fixture()
                venv = self.home_dir / ".ccp-mcp/venv"
                prepare(venv)
                (venv / "marker").write_text("keep me")
                result, _ = self.install("--uninstall")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual((venv / "marker").read_text(), "keep me")
                self.assertIn(f"{venv} was kept because", result.stdout)
                self.assertIn(f"rm -rf {venv}", result.stdout)
                shutil.rmtree(self.home_dir / ".ccp-mcp")
                for path in (self.home_dir / ".claude.json", self.home_dir / ".cursor/mcp.json"):
                    path.unlink(missing_ok=True)

    def test_uninstall_matches_state_by_identity_not_spelling(self):
        # A symlinked ancestor spells the same directory differently; a case-insensitive
        # filesystem does too. Both must be recognised as the same place.
        probe = self.root / "CaseProbe"
        probe.write_text("probe")
        case_insensitive = (self.root / "caseprobe").exists()
        self.uninstall_fixture()
        mcp_home = self.home_dir / ".ccp-mcp"
        state = mcp_home / "venv/lib/State"
        state.mkdir(parents=True)
        (state / "client.key").write_text("private key")
        alias = self.root / "venv-alias"
        alias.symlink_to(mcp_home / "venv")
        spellings = {"symlinked ancestor": str(alias / "lib/State")}
        if case_insensitive:
            spellings["different case"] = str(state).replace(
                ".ccp-mcp/venv/lib/State", ".CCP-MCP/VENV/LIB/STATE"
            )
        for label, spelling in spellings.items():
            with self.subTest(spelling=label):
                result, _ = self.install("--uninstall", env_changes={"CCP_CLIENT_HOME": spelling})
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual((state / "client.key").read_text(), "private key")
                self.assertTrue((mcp_home / "venv").is_dir())
                self.assertIn("which is CCP data", result.stdout)

    def test_uninstall_keeps_a_venv_it_cannot_list(self):
        self.uninstall_fixture()
        venv = self.home_dir / ".ccp-mcp/venv"
        # A find that fails must read as "cannot inspect", never as an empty listing.
        shadow = self.bin_dir / "find"
        shadow.write_text("#!/bin/sh\nexit 1\n")
        shadow.chmod(0o755)
        self.addCleanup(lambda: shadow.unlink(missing_ok=True))
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue((venv / "pyvenv.cfg").exists())
        self.assertIn("its contents could not be listed", result.stdout)
        self.assertIn(".ccp-mcp could not be listed and was kept", result.stdout)
        shadow.unlink()
        if os.geteuid() != 0:
            venv.chmod(0o300)
            self.addCleanup(venv.chmod, 0o700)
            result, _ = self.install("--uninstall")
            venv.chmod(0o700)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertTrue((venv / "pyvenv.cfg").exists())
            self.assertIn("its contents could not be listed", result.stdout)

    def test_uninstall_checks_the_type_of_venv_entries(self):
        cases = {
            "directory named like a marker file": lambda venv: (
                (venv / ".gitignore").mkdir(),
                (venv / ".gitignore/user.txt").write_text("keep me"),
            ),
            "directory named like the config": lambda venv: (
                (venv / "pyvenv.cfg").unlink(),
                (venv / "pyvenv.cfg").mkdir(),
            ),
            "symlinked bin": lambda venv: (
                shutil.move(str(venv / "bin"), str(venv.parent / "real-bin")),
                (venv / "bin").symlink_to(venv.parent / "real-bin"),
            ),
            "file named like a directory": lambda venv: (venv / "share").write_text("x"),
            "lib64 link elsewhere": lambda venv: (venv / "lib64").symlink_to("/usr/lib"),
        }
        for label, prepare in cases.items():
            with self.subTest(case=label):
                self.uninstall_fixture()
                venv = self.home_dir / ".ccp-mcp/venv"
                prepare(venv)
                result, _ = self.install("--uninstall")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(venv.is_dir())
                self.assertIn(f"{venv} was kept because", result.stdout)
                shutil.rmtree(self.home_dir / ".ccp-mcp")
                for path in (self.home_dir / ".claude.json", self.home_dir / ".cursor/mcp.json"):
                    path.unlink(missing_ok=True)
        # The standard lib64 -> lib link of a Linux venv is still removable.
        self.uninstall_fixture()
        venv = self.home_dir / ".ccp-mcp/venv"
        (venv / "lib").mkdir()
        (venv / "lib64").symlink_to("lib")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(venv.exists())

    def test_uninstall_keeps_a_reused_venv_with_user_files(self):
        # A venv that existed before the installer ran is never marked, so it is kept.
        self.uninstall_fixture()
        venv = self.home_dir / ".ccp-mcp/venv"
        (venv / ".ccp-installer").unlink()
        (venv / "my-notes.txt").write_text("keep me")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((venv / "my-notes.txt").read_text(), "keep me")
        self.assertTrue((venv / "pyvenv.cfg").exists())
        self.assertIn("could not prove it created it", result.stdout)

    def test_uninstall_removes_a_marked_venv_with_only_standard_entries(self):
        self.uninstall_fixture()
        venv = self.home_dir / ".ccp-mcp/venv"
        for name in ("lib", "include", "share"):
            (venv / name).mkdir()
        (venv / ".gitignore").write_text("*\n")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(venv.exists())
        self.assertFalse((self.home_dir / ".ccp-mcp").exists())

    def test_install_marks_a_venv_it_creates_and_never_a_reused_one(self):
        marker = self.home_dir / ".ccp-mcp/venv/.ccp-installer"
        # The harness pre-creates a venv, so a normal install reuses it unmarked.
        result, _ = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(marker.exists())
        # Without one, the installer creates the venv and marks it, even if pip then fails.
        shutil.rmtree(self.home_dir / ".ccp-mcp")
        self.install("--client")
        self.assertTrue((self.home_dir / ".ccp-mcp/venv/pyvenv.cfg").exists())
        self.assertIn("CCP installer", marker.read_text())
        # Re-running keeps the marker and does not touch a marked venv's other files.
        result, _ = self.install("--client")
        self.assertTrue(marker.exists())

    def test_uninstall_keeps_directories_holding_a_default_state_location(self):
        self.uninstall_fixture()
        mcp_home = self.home_dir / ".ccp-mcp"
        # A relative server data directory in the working directory, resolved through a symlink.
        state = mcp_home / "venv/lib/extra/data"
        state.mkdir(parents=True)
        (state / "ccp.sqlite3").write_text("database")
        (self.root / "data").symlink_to(state)
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((state / "ccp.sqlite3").read_text(), "database")
        self.assertTrue((mcp_home / "venv").is_dir())
        self.assertIn("which is CCP data", result.stdout)

    def test_uninstall_keeps_unknown_files_in_the_mcp_directory(self):
        self.uninstall_fixture()
        mcp_home = self.home_dir / ".ccp-mcp"
        (mcp_home / "notes.txt").write_text("mine")
        (mcp_home / "my dir").mkdir()
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse((mcp_home / "venv").exists())
        self.assertEqual((mcp_home / "notes.txt").read_text(), "mine")
        self.assertTrue((mcp_home / "my dir").is_dir())
        self.assertIn("holds files CCP did not create", result.stdout)
        self.assertIn("notes.txt", result.stdout)

    def test_uninstall_never_removes_src_and_keeps_symlinked_children(self):
        self.uninstall_fixture()
        mcp_home = self.home_dir / ".ccp-mcp"
        # A user's own checkout, with uncommitted work and server data inside.
        (mcp_home / "src/.git").mkdir(parents=True)
        (mcp_home / "src/notes.txt").write_text("uncommitted work")
        (mcp_home / "src/sessions/slug").mkdir(parents=True)
        (mcp_home / "src/sessions/slug/ccp.sqlite3").write_text("database")
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((mcp_home / "src/notes.txt").read_text(), "uncommitted work")
        self.assertEqual((mcp_home / "src/sessions/slug/ccp.sqlite3").read_text(), "database")
        self.assertTrue((mcp_home / "src/.git").is_dir())
        self.assertFalse((mcp_home / "venv").exists())
        self.assertIn(f"{mcp_home / 'src'} was kept", result.stdout)
        self.assertIn("may be your own checkout", result.stdout)
        self.uninstall_fixture()
        shutil.rmtree(mcp_home / "venv")
        elsewhere = self.root / "elsewhere-venv"
        elsewhere.mkdir()
        (elsewhere / "keep").write_text("keep")
        (mcp_home / "venv").symlink_to(elsewhere)
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue((mcp_home / "venv").is_symlink())
        self.assertEqual((elsewhere / "keep").read_text(), "keep")
        self.assertIn("is a symlink and was kept", result.stdout)
        shutil.rmtree(mcp_home)
        mcp_home.symlink_to(elsewhere)
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(mcp_home.is_symlink())
        self.assertEqual((elsewhere / "keep").read_text(), "keep")

    def test_uninstall_prints_codex_instruction_only_when_configured(self):
        _, codex, _ = self.uninstall_fixture()
        codex.write_text('model = "x"\n')
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("mcp_servers", result.stdout)
        self.assertEqual(codex.read_text(), 'model = "x"\n')

    def test_uninstall_respects_install_dir(self):
        self.uninstall_fixture()
        other = self.root / "other-bin"
        self.uninstall_fixture(other)
        result, _ = self.install("--uninstall", "--install-dir", str(other))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name in ("ccp-client", "ccp-server", "ccp-nightly.json"):
            self.assertFalse((other / name).exists())
            self.assertTrue((self.install_dir / name).exists())
        self.assertTrue((self.install_dir / "ccp").is_symlink())
        self.assertFalse((other / "ccp").is_symlink())

    def test_uninstall_keeps_symlinks_and_directories_it_cannot_prove_are_its_own(self):
        self.uninstall_fixture()
        (self.install_dir / "ccp-client").unlink()
        real = self.root / "managed-client"
        real.write_bytes(b"binary")
        (self.install_dir / "ccp-client").symlink_to(real)
        (self.install_dir / "ccp-server").unlink()
        (self.install_dir / "ccp-server").mkdir()
        result, _ = self.install("--uninstall")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue((self.install_dir / "ccp-client").is_symlink())
        self.assertEqual(real.read_bytes(), b"binary")
        self.assertTrue((self.install_dir / "ccp-server").is_dir())
        self.assertIn("is a symlink and was kept", result.stdout)
        self.assertIn("is not a regular file and was kept", result.stdout)

    def assert_uninstall_untouched(self, result):
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Removed", result.stdout)
        self.assertTrue((self.install_dir / "ccp-client").exists())
        self.assertTrue((self.home_dir / ".ccp-mcp/venv").exists())
        self.assertIn(self.bridge, (self.home_dir / ".claude.json").read_text())

    def test_uninstall_refuses_every_install_only_option(self):
        self.uninstall_fixture()
        combinations = (
            ["--client"],
            ["--docker"],
            ["--from-source"],
            ["--session", "mine"],
            ["--channel", "stable"],
            ["--channel", "nightly"],
            ["--version", TAG],
            ["--channel", "nightly", "--version", TAG],
            ["--client", "--from-source"],
        )
        for option in combinations:
            with self.subTest(option=option):
                result, _ = self.install("--uninstall", *option)
                self.assert_uninstall_untouched(result)
                self.assertIn("--uninstall only accepts --install-dir", result.stdout)
                # Order must not matter.
                result, _ = self.install(*option, "--uninstall")
                self.assert_uninstall_untouched(result)

    def test_flags_that_need_a_value_reject_a_missing_or_option_value(self):
        self.uninstall_fixture()
        for flag in ("--session", "--install-dir"):
            for arguments in ([flag, "--uninstall"], ["--uninstall", flag]):
                with self.subTest(arguments=arguments):
                    result, _ = self.install(*arguments)
                    self.assert_uninstall_untouched(result)
                    self.assertIn(f"{flag} requires a value", result.stdout)

    def test_uninstall_requires_a_usable_home(self):
        self.uninstall_fixture()
        for value in (None, ""):
            with self.subTest(home=value):
                result, _ = self.install("--uninstall", env_changes={"HOME": value})
                self.assert_uninstall_untouched(result)
                self.assertIn("HOME is not set", result.stdout)

    def test_uninstall_rejects_an_install_dir_that_resolves_to_root(self):
        self.uninstall_fixture()
        alias = self.root / "root-alias"
        alias.symlink_to("/")
        for value in ("/usr/..", "/usr/../.", str(alias), f"{alias}/."):
            with self.subTest(install_dir=value):
                result, _ = self.install("--uninstall", "--install-dir", value)
                self.assert_uninstall_untouched(result)
                self.assertIn("resolves to /", result.stdout)

    def test_uninstall_rejects_an_empty_or_root_install_dir(self):
        self.uninstall_fixture()
        for value in ("", "/", "//"):
            with self.subTest(install_dir=value):
                result, _ = self.install("--uninstall", "--install-dir", value)
                self.assert_uninstall_untouched(result)
                self.assertIn("--install-dir must be a directory path", result.stdout)

    def test_uninstall_help_documents_the_option(self):
        result, _ = self.install("--help")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("--uninstall", result.stdout)
        self.assertIn("never deletes enrollment profiles", result.stdout)

    def test_nightly_discovery_paginates_and_installs_matching_mcp(self):
        result, calls = self.install("--client", "--channel", "nightly")
        self.assertEqual(result.returncode, 0, result.stderr)
        target = self.install_dir / "ccp-client"
        self.assertEqual(target.read_bytes(), b"ccp-client-linux-x86_64")
        self.assertEqual(target.stat().st_mode & 0o777, 0o755)
        self.assertFalse((self.install_dir / "ccp-server").exists())
        self.assertEqual(
            json.loads((self.install_dir / "ccp-nightly.json").read_text())["source_sha"], SHA
        )
        downloads = [call[2] for call in calls if call[0] == "curl"]
        self.assertTrue(any("page=2" in url for url in downloads))
        self.assertTrue(all(f"/download/{TAG}/" in url for url in downloads if "/download/" in url))
        pip = next(call for call in calls if call[0] == "pip")
        self.assertIn("--force-reinstall", pip)
        self.assertTrue(pip[-1].endswith("/ccp-mcp.tar.gz"))
        self.assertFalse(Path(pip[-1]).exists(), "staged downloads must be removed")
        self.assertFalse(any(call[0] == "git" for call in calls))

    def test_pinned_nightly_skips_discovery(self):
        result, calls = self.install("--client", "--channel", "nightly", "--version", TAG)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(any("api.github.com" in str(call) for call in calls))

    def test_default_binary_install_still_uses_stable(self):
        (self.home_dir / ".ccp-mcp/src").mkdir()
        (self.install_dir / "ccp-nightly.json").write_text(json.dumps({"source_sha": SHA}))
        result, calls = self.install("--client")
        self.assertEqual(result.returncode, 0, result.stderr)
        downloads = [call[2] for call in calls if call[0] == "curl"]
        base = "https://github.com/squid-proxy-lovers/ccp/releases/download/v0.2.0"
        self.assertEqual(
            downloads,
            [
                "https://api.github.com/repos/squid-proxy-lovers/ccp/releases/latest",
                f"{base}/SHA256SUMS",
                f"{base}/ccp-client-linux-x86_64",
                f"{base}/ccp-mcp.tar.gz",
            ],
        )
        pip = next(call for call in calls if call[0] == "pip")
        self.assertTrue(pip[-1].endswith("/ccp-mcp.tar.gz"))
        self.assertFalse(any(call[0] == "git" for call in calls))
        self.assertFalse((self.install_dir / "ccp-nightly.json").exists())

    def test_server_install_without_mcp_skips_the_mcp_archive(self):
        # The test run has no terminal, so the MCP prompt reads as "no".
        for channel in ((), ("--channel", "nightly", "--version", TAG)):
            with self.subTest(channel=channel or "stable"):
                self.log.unlink(missing_ok=True)
                result, calls = self.install(*channel, failure="ccp-mcp.tar.gz")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertTrue((self.install_dir / "ccp-server").exists())
                self.assertTrue((self.install_dir / "ccp-client").exists())
                downloads = [call[2] for call in calls if call[0] == "curl"]
                self.assertFalse(any(url.endswith("/ccp-mcp.tar.gz") for url in downloads))
                self.assertFalse(any(call[0] in ("pip", "git") for call in calls))
                self.assertIn("MCP bridge skipped", result.stdout)

    def test_stable_release_without_mcp_asset_fails_closed(self):
        for assets in ([], None, "invalid", [{}]):
            with self.subTest(assets=assets):
                metadata = json.loads((self.fixtures / "latest").read_text())
                metadata["assets"] = assets
                (self.fixtures / "latest").write_text(json.dumps(metadata))
                (self.fixtures / "ccp-mcp.tar.gz").unlink(missing_ok=True)
                target = self.install_dir / "ccp-client"
                target.write_bytes(b"working client")
                result, calls = self.install("--client", failure="ccp-mcp.tar.gz")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(target.read_bytes(), b"working client")
                self.assertFalse(any(call[0] in ("git", "pip") for call in calls))
                self.assertIn("Stable download failed: ccp-mcp.tar.gz", result.stdout)
                self.assertIn("--from-source", result.stdout)

    def test_stable_mcp_checksum_failure_preserves_client(self):
        target = self.install_dir / "ccp-client"
        target.write_bytes(b"working client")
        (self.fixtures / "ccp-mcp.tar.gz").write_bytes(b"wrong release")
        result, calls = self.install("--client")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(target.read_bytes(), b"working client")
        self.assertFalse(any(call[0] in ("pip", "git") for call in calls))
        self.assertIn("Stable verification failed. No binaries installed.", result.stdout)
        self.assertIn("--from-source", result.stdout)

    def test_stable_mcp_download_failure_does_not_fall_back(self):
        result, calls = self.install("--client", failure="ccp-mcp.tar.gz")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(any(call[0] in ("pip", "git") for call in calls))

    def test_no_nightly_fails_without_installing(self):
        (self.fixtures / "releases-2.json").write_text("[]")
        result, calls = self.install("--client", "--channel", "nightly")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("No published nightly", result.stdout)
        self.assertFalse((self.install_dir / "ccp-client").exists())
        self.assertFalse(any(call[0] == "pip" for call in calls))

    def test_checksum_failure_preserves_binaries_and_skips_mcp(self):
        (self.install_dir / "ccp-client").write_bytes(b"working installation")
        (self.fixtures / "ccp-client-linux-x86_64").write_bytes(b"changed download")
        result, calls = self.install("--client", "--channel", "nightly", "--version", TAG)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("verification failed", result.stdout)
        self.assertEqual((self.install_dir / "ccp-client").read_bytes(), b"working installation")
        self.assertFalse(any(call[0] == "pip" for call in calls))

    def test_server_checksum_failure_preserves_both_binaries(self):
        for binary in ("ccp-client", "ccp-server"):
            (self.install_dir / binary).write_bytes(b"working installation")
        (self.fixtures / "ccp-server-linux-x86_64").write_bytes(b"changed server")
        result, _ = self.install("--channel", "nightly", "--version", TAG)
        self.assertNotEqual(result.returncode, 0)
        for binary in ("ccp-client", "ccp-server"):
            self.assertEqual((self.install_dir / binary).read_bytes(), b"working installation")

    def test_self_consistent_artifacts_from_wrong_commit_are_rejected(self):
        metadata = self.fixtures / "build-info.json"
        previous = hashlib.sha256(metadata.read_bytes()).hexdigest()
        metadata.write_text(json.dumps({"source_sha": "b" * 40}))
        updated = hashlib.sha256(metadata.read_bytes()).hexdigest()
        checksums = self.fixtures / "SHA256SUMS"
        checksums.write_text(checksums.read_text().replace(previous, updated))
        result, _ = self.install("--client", "--channel", "nightly", "--version", TAG)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("metadata does not match", result.stderr)
        self.assertFalse((self.install_dir / "ccp-client").exists())

    def test_missing_archive_preserves_existing_installation(self):
        (self.install_dir / "ccp-client").write_bytes(b"working installation")
        result, calls = self.install(
            "--client", "--channel", "nightly", "--version", TAG, failure="ccp-mcp.tar.gz"
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual((self.install_dir / "ccp-client").read_bytes(), b"working installation")
        self.assertFalse(any(call[0] == "pip" for call in calls))

    def test_nightly_interrupted_copy_preserves_installed_binary(self):
        (self.install_dir / "ccp-client").write_bytes(b"working installation")
        result, calls = self.install(
            "--client", "--channel", "nightly", "--version", TAG, failure="cp"
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual((self.install_dir / "ccp-client").read_bytes(), b"working installation")
        self.assertEqual(sorted(p.name for p in self.install_dir.iterdir()), ["ccp-client"])
        self.assertFalse(any(call[0] == "pip" for call in calls))

    def test_mcp_failure_does_not_report_completed_installation(self):
        result, _ = self.install(
            "--client", "--channel", "nightly", "--version", TAG, failure="pip"
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("Done.", result.stdout)

    def test_docker_channel_and_version_selection(self):
        for args, tag in (
            ((), "latest"),
            (("--channel", "nightly"), "nightly"),
            (("--channel", "nightly", "--version", TAG), TAG),
        ):
            with self.subTest(tag=tag):
                self.log.unlink(missing_ok=True)
                result, calls = self.install("--docker", *args)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(calls[-1][-1], f"ghcr.io/squid-proxy-lovers/ccp:{tag}")

    def test_invalid_channel_options_do_not_start_installation(self):
        for args in (
            ("--channel", "other"),
            ("--channel",),
            ("--version", TAG),
            ("--channel", "nightly", "--from-source"),
            ("--channel", "nightly", "--version", "nightly; echo bad"),
        ):
            with self.subTest(args=args):
                result, calls = self.install(*args)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(calls, [])


if __name__ == "__main__":
    unittest.main()
