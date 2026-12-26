"""Exercise install.sh against private, offline release and server doubles."""

import errno
import fcntl
import hashlib
import json
import os
import pty
import select
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import termios
import time
import unittest
from pathlib import Path

INSTALLER = Path(__file__).resolve().parents[1] / "install.sh"
SERVER = """#!/bin/sh
if [ "$1" = --help ]; then
    [ "$BUILD" = legacy ] && { echo 'Usage: server <session>'; exit 0; }
    echo '  up       Start a local workspace'
    exit 0
fi
if [ "$2" = --help ]; then
    echo 'Usage: server up --data-dir <DIR>'
    if [ "$BUILD" = listeners ]; then echo '  --https-listen <ADDR> --mtls-listen <ADDR>'; fi
    if [ "$BUILD" = current ]; then echo '  --open    Open the panel'
    else echo '  --open-other'; fi
    exit 0
fi
printf '%s\\n' "$0" "$@" > "$HOME/launch"
[ "$BUILD" = busy ] && exit 45
mkdir -p "$3"
if [ -f "$3/initialized" ]; then echo 'Open: https://localhost:8443/admin'
else echo 'Open: https://localhost:8443/admin/setup'; fi
echo 'Server leaf SHA-256: test fingerprint'
"""


def attach_terminal() -> None:
    os.setsid()
    fcntl.ioctl(1, termios.TIOCSCTTY, 0)


class LocalInstallerTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        shutil.copyfile(INSTALLER, self.root / "install.sh")
        self.home = self.root / "test home"
        self.home.mkdir()
        self.install_dir = self.home / ".local/bin"
        self.data = self.home / ".ccp-server/workspace"
        self.log = self.home / "launch"
        tools = self.root / "tools"
        tools.mkdir()
        self.env = {
            "HOME": str(self.home),
            "TMPDIR": str(self.root),
            "PATH": f"{tools}:/usr/bin:/bin",
            "NO_COLOR": "1",
            "BUILD": "current",
        }
        (tools / "python3").symlink_to(sys.executable)
        for name, body in {
            "uname": 'if [ "$1" = -s ]; then echo Linux; else echo x86_64; fi',
            "curl": 'cp "$TMPDIR/assets/${2##*/}" "$4"',
            "git": "exit 90",
            "node": "exit 0",
            "npm": "exit 0",
            "cargo": "exit 0",
        }.items():
            tool = tools / name
            tool.write_text("#!/bin/sh\n" + body + "\n")
            tool.chmod(0o755)
        self.assets = self.root / "assets"
        self.assets.mkdir()
        (self.assets / "latest").write_text(json.dumps({"tag_name": "v0.2.0"}))
        (self.assets / "build-info.json").write_text(json.dumps({"source_sha": "a" * 40}))
        (self.assets / "ccp-server-linux-x86_64").write_text(SERVER)
        (self.assets / "ccp-client-linux-x86_64").write_text("stub client")
        checksums = [
            f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
            for path in self.assets.iterdir()
        ]
        (self.assets / "SHA256SUMS").write_text("".join(checksums))

    def install(
        self, *args: str, tty_input: bytes | None = None, piped: bool = False
    ) -> tuple[int, str]:
        bash = shutil.which("bash", path="/usr/bin:/bin")
        self.assertIsNotNone(bash)
        command = [bash, "install.sh", *args]
        if piped:
            command = [bash, "-c", 'cat install.sh | "$@"', "pipe", bash, "-s", "--", *args]
        options = dict(cwd=self.root, env=self.env, stdin=subprocess.DEVNULL)
        if tty_input is None:
            # Run the checkout script with isolated HOME, PATH, downloads and binaries.
            run = subprocess.run(  # noqa: S603
                command, **options, capture_output=True, start_new_session=True, timeout=15
            )
            return run.returncode, (run.stdout + run.stderr).decode()
        master, slave = pty.openpty()
        try:
            # A controlling terminal remains usable with stdin redirected.
            with subprocess.Popen(  # noqa: S603
                command, **options, stdout=slave, stderr=slave, preexec_fn=attach_terminal
            ) as process:
                os.write(master, tty_input)
                deadline = time.monotonic() + 15
                output = bytearray()
                while time.monotonic() < deadline:
                    if select.select([master], [], [], 0.05)[0]:
                        chunk = os.read(master, 8192)
                        if not chunk:
                            return process.wait(timeout=5), output.decode()
                        output.extend(chunk)
                    elif process.poll() is not None:
                        return process.returncode, output.decode()
                process.kill()
                self.fail(output.decode())
        finally:
            os.close(master)
            os.close(slave)

    def test_workspace_bridge_never_offers_or_runs_local_setup(self) -> None:
        code, text = self.install("--workspace-mcp", "--local")
        self.assertNotEqual(code, 0)
        self.assertIn("--local cannot be combined", text)
        self.assertIn("--workspace-mcp", text)
        self.assertFalse(self.install_dir.exists())

        # The fixture omits the bridge archive. A download failure verifies
        # explicit bridge installs bypass the local prompt and still request it.
        code, text = self.install("--workspace-mcp", tty_input=b"\n")
        self.assertNotEqual(code, 0)
        self.assertIn("ccp-mcp.tar.gz", text)
        self.assertNotIn("What would you like to set up?", text)
        self.assertNotIn("Start local web setup", text)
        self.assertFalse(self.log.exists())

    def test_headless_local_install_runs_in_foreground_and_prints_restart(self) -> None:
        target = self.home / "custom binaries"
        code, text = self.install("--local", "--install-dir", str(target))
        self.assertEqual(code, 0, text)
        self.assertNotIn("\x1b", text)
        self.assertNotIn("MCP bridge", text)
        self.assertIn("Open: https://localhost:8443/admin/setup", text)
        self.assertIn("Server leaf SHA-256: test fingerprint", text)
        args = [str(target / "ccp-server"), "up", "--data-dir", str(self.data)]
        self.assertEqual(self.log.read_text().splitlines(), args)
        restart = next(line for line in text.splitlines() if " up --data-dir " in line)
        self.assertEqual(shlex.split(restart), args)
        self.assertEqual(self.data.stat().st_mode & 0o777, 0o700)
        self.assertTrue((target / "ccp-client").is_file())
        self.assertFalse(list(self.root.glob("tmp.*")))

    def test_web_setup_defaults_to_yes_only_for_first_interactive_install(self) -> None:
        code, text = self.install(tty_input=b"\n")
        self.assertEqual(code, 0, text)
        self.assertIn("What would you like to set up?", text)
        self.assertIn("Server", text)
        self.assertIn("Client", text)
        self.assertNotIn("MCP bridge", text)
        self.assertNotIn("\x1b", text)
        self.assertEqual(self.log.read_text().splitlines()[-1], "--open")
        self.log.unlink()
        code, text = self.install(tty_input=b"\n")
        self.assertEqual(code, 0, text)
        self.assertIn("press Enter to update both binaries only", text)
        self.assertNotIn("Start local web setup", text)
        self.assertFalse(self.log.exists())

    def test_piped_server_reprompts_and_starts_on_repeat(self) -> None:
        for answer in (b"maybe\n1\n", b"server\n"):
            code, text = self.install(tty_input=answer, piped=True)
            self.assertEqual(code, 0, text)
            if answer.startswith(b"maybe"):
                self.assertIn("Enter 1 for Server", text)
            self.assertIn("What would you like to set up?", text)
            self.assertTrue((self.install_dir / "ccp-client").is_file())
            self.assertEqual(self.log.read_text().splitlines()[-1], "--open")
            self.log.unlink()

    def test_piped_server_flag_needs_no_answer(self) -> None:
        code, text = self.install("--server", piped=True, tty_input=b"")
        self.assertEqual(code, 0, text)
        self.assertNotIn("What would you like to set up?", text)
        self.assertTrue((self.install_dir / "ccp-client").is_file())
        self.assertEqual(
            self.log.read_text().splitlines()[:3],
            [str(self.install_dir / "ccp-server"), "up", "--data-dir"],
        )

    def test_piped_client_installs_workspace_bridge_without_server(self) -> None:
        archive = self.assets / "ccp-mcp.tar.gz"
        archive.write_bytes(b"fixture")
        with (self.assets / "SHA256SUMS").open("a") as checks:
            checks.write(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
        tools = self.home / ".ccp-mcp/venv/bin"
        tools.mkdir(parents=True)
        (tools / "pip").write_text('#!/bin/sh\necho "$@" > "$HOME/pip-args"\n')
        (tools / "pip").chmod(0o700)
        for name in ("ccp-mcp-server", "ccp-workspace-mcp"):
            (tools / name).touch()
        codex = self.home / ".codex/config.toml"
        codex.parent.mkdir()
        codex.write_text("")
        for answer in (b"2\n", b"client\n"):
            code, text = self.install(tty_input=answer, piped=True)
            self.assertEqual(code, 0, text)
            self.assertIn("ccp-mcp.tar.gz", (self.home / "pip-args").read_text())
            self.assertIn("ccp-workspace", codex.read_text())
            self.assertIn("enroll", text)
            self.assertTrue((self.install_dir / "ccp-client").is_file())
            self.assertFalse((self.install_dir / "ccp-server").exists())
            self.assertFalse(self.log.exists())
            self.assertFalse(self.data.exists())

    def test_conflicting_modes_fail_without_installing(self) -> None:
        for flag in ("--client", "--docker", "--workspace-mcp", "--uninstall"):
            for args in (("--server", flag), (flag, "--server")):
                with self.subTest(args=args):
                    code, _ = self.install(*args)
                    self.assertNotEqual(code, 0)
                    self.assertFalse(self.install_dir.exists())

    def test_cancel_and_end_of_input_do_not_install(self) -> None:
        code, text = self.install(tty_input=b"q\n", piped=True)
        self.assertEqual(code, 0, text)
        self.assertIn("Cancelled", text)
        self.assertFalse(self.install_dir.exists())
        code, text = self.install(tty_input=b"\x04", piped=True)
        self.assertNotEqual(code, 0)
        self.assertIn("No choice received", text)
        self.assertFalse(self.install_dir.exists())

    def test_unattended_first_install_never_starts_a_server(self) -> None:
        code, text = self.install()
        self.assertEqual(code, 0, text)
        self.assertNotIn("Start local web setup", text)
        self.assertNotIn("What would you like to set up?", text)
        self.assertFalse(self.log.exists())
        self.assertFalse(self.data.exists())
        self.assertFalse((self.home / ".ccp-mcp").exists())

    def test_declining_setup_leaves_the_bridge_optional(self) -> None:
        code, text = self.install(tty_input=b"n\nn\n")
        self.assertEqual(code, 0, text)
        self.assertIn("Install the MCP bridge", text)
        self.assertFalse(self.log.exists())
        self.assertFalse(self.data.exists())
        self.assertFalse((self.home / ".ccp-mcp").exists())

    def test_explicit_repeat_launch_preserves_the_original_workspace(self) -> None:
        code, text = self.install("--local")
        self.assertEqual(code, 0, text)
        args = self.log.read_text()
        (self.data / "initialized").write_text("workspace")
        self.log.unlink()
        code, text = self.install("--local")
        self.assertEqual(code, 0, text)
        self.assertEqual(args, self.log.read_text())
        self.assertIn("Open: https://localhost:8443/admin\n", text)
        self.assertNotIn("/admin/setup", text)
        self.assertEqual((self.data / "initialized").read_text(), "workspace")

    def test_older_server_with_up_still_prints_its_url(self) -> None:
        self.env["BUILD"] = "older"
        code, text = self.install("--local", tty_input=b"")
        self.assertEqual(code, 0, text)
        self.assertIn("Open: https://localhost:8443/admin/setup", text)
        self.assertNotIn("--open", self.log.read_text())

    def test_first_run_avoids_busy_loopback_ports_and_prints_exact_restart(self) -> None:
        self.env["BUILD"] = "listeners"
        with socket.socket() as occupied:
            try:
                occupied.bind(("127.0.0.1", 8444))
            except OSError as error:
                if error.errno != errno.EADDRINUSE:
                    raise
            code, text = self.install("--server")
            self.assertEqual(code, 0, text)
            args = self.log.read_text().splitlines()
            port = int(args[args.index("--https-listen") + 1].split(":")[1])
            self.assertGreater(port, 8444)
            self.assertIn(f"127.0.0.1:{port}", args)
            self.assertEqual(args[args.index("--mtls-listen") + 1], f"127.0.0.1:{port + 1}")
            restart = next(line for line in text.splitlines() if " up --data-dir " in line)
            self.assertEqual(shlex.split(restart), args)
            # A previously initialized data directory keeps its configured defaults.
            code, text = self.install("--server")
            self.assertEqual(code, 0, text)
            self.assertNotIn("--https-listen", self.log.read_text())

    def test_unsupported_release_preserves_binaries(self) -> None:
        self.env["BUILD"] = "legacy"
        self.install_dir.mkdir(parents=True)
        server = self.install_dir / "ccp-server"
        server.write_text("working binary")
        code, text = self.install("--local")
        self.assertNotEqual(code, 0)
        self.assertIn("No binaries installed", text)
        self.assertEqual(server.read_text(), "working binary")
        self.assertFalse((self.install_dir / "ccp-client").exists())
        self.assertFalse(self.log.exists())

    def test_help_conflicting_modes_and_symlink_data(self) -> None:
        code, text = self.install("--help")
        self.assertEqual(code, 0)
        self.assertIn("--local", text)
        self.assertIn("--server", text)
        for flags in (["--client"], ["--docker"], ["--session", "name"], ["--uninstall"]):
            with self.subTest(flags=flags):
                self.assertNotEqual(self.install("--local", *flags)[0], 0)
        (self.home / ".ccp-server").symlink_to(self.root)
        self.assertNotEqual(self.install("--local")[0], 0)
        self.assertFalse(self.install_dir.exists())
        self.assertFalse(self.log.exists())

    def test_nightly_launch_failure_propagates_server_exit(self) -> None:
        self.env["BUILD"] = "busy"
        tag = "nightly-2026-10-01-aaaaaaaaaaaa"
        code, text = self.install("--local", "--channel", "nightly", "--version", tag)
        self.assertEqual(code, 45, text)
        self.assertNotIn("Open:", text)
        self.assertNotIn("Done.", text)

    def test_source_install_and_uninstall_preserve_local_data(self) -> None:
        (self.root / "Cargo.toml").touch()
        release = self.root / "target/release"
        release.mkdir(parents=True)
        (release / "server").write_text(SERVER)
        (release / "client").write_text("stub client")
        code, text = self.install("--local", "--from-source")
        self.assertEqual(code, 0, text)
        sentinel = self.data / "keep"
        sentinel.write_text("unchanged")
        code, text = self.install("--uninstall")
        self.assertEqual(code, 0, text)
        self.assertIn(str(self.data), text)
        self.assertEqual(sentinel.read_text(), "unchanged")


if __name__ == "__main__":
    unittest.main()
