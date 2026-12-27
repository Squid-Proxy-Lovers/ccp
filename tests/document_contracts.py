# SPDX-License-Identifier: AGPL-3.0-or-later
"""Check published examples without executing commands or making MCP calls."""

import json
import re
import shutil
import subprocess
import sys
import unittest
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urljoin, urlsplit

from ccp_mcp_server.release_contract import source_version
from ccp_mcp_server.server import mcp
from ccp_mcp_server.workspace import build_server
from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from jsonschema import validate
from markdown_it import MarkdownIt

from scripts import guide

ROOT = Path(__file__).resolve().parents[1]


def documents():
    git = shutil.which("git")
    if not git:
        raise RuntimeError("Git required for documentation discovery")
    # Only list filenames. Include new guides in a developer's working tree.
    raw = subprocess.check_output(  # noqa: S603 -- Fixed Git subcommand and pathspec.
        [git, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md"], cwd=ROOT
    )
    return {ROOT / path for path in raw.decode().split("\0") if path and (ROOT / path).is_file()}


def headings(tokens):
    for i, token in enumerate(tokens):
        if token.type == "heading_open":
            yield token.tag, tokens[i + 1].content


def anchors(tokens):
    seen = set()
    for _, label in headings(tokens):
        slug = re.sub(r"[^\w -]", "", label.lower()).replace(" ", "-")
        name = slug
        suffix = 0
        while name in seen:
            suffix += 1
            name = f"{slug}-{suffix}"
        seen.add(name)
    return seen


class HtmlLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = []

    def handle_starttag(self, tag, attrs):
        if tag in {"a", "img"}:
            self.urls.extend(v for k, v in attrs if k in {"href", "src"} and v)


def destinations(tokens):
    html = HtmlLinks()
    for token in tokens:
        if token.type == "html_block":
            html.feed(token.content)
        for child in token.children or ():
            if child.type == "html_inline":
                html.feed(child.content)
            elif child.type in {"link_open", "image"}:
                yield child.attrGet("href") or child.attrGet("src") or ""
    html.close()
    yield from html.urls


def links(path, tokens):
    for address in destinations(tokens):
        url = urlsplit(address)
        if not url.scheme and not url.netloc:
            target = (path.parent / unquote(url.path)).resolve() if url.path else path
            yield target, unquote(url.fragment)


def reject_nonfinite(token):
    raise ValueError(f"{token} is not a JSON number")


def check_example(language, text):
    if language == "json":
        json.loads(text, parse_constant=reject_nonfinite)
    elif language == "bash":
        bash = shutil.which("bash")
        if not bash:
            raise RuntimeError("Bash required for example syntax checks")
        # Parse stdin without running the example or loading a startup file.
        subprocess.run(  # noqa: S603 -- Fixed argv and parse-only mode.
            [bash, "--noprofile", "--norc", "-n"],
            input=text,
            text=True,
            env={},
            capture_output=True,
            check=True,
        )
        if re.search(r"(?:^|\s)<[a-zA-Z][a-zA-Z_0-9-]*>(?=\s|$)", text):
            raise ValueError("angle-bracket placeholder can redirect shell input")


class DocumentationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        parser = MarkdownIt().enable("table")
        cls.pages = {p: parser.parse(p.read_text()) for p in documents()}

    def test_html_links_only_use_navigation_and_image_targets(self):
        parser = HtmlLinks()
        parser.handle_starttag("a", [("id", "section"), ("href", "#install")])
        parser.handle_starttag("img", [("src", "banner.png"), ("alt", "CCP")])
        parser.handle_starttag("script", [("src", "tracking.js")])
        self.assertEqual(parser.urls, ["#install", "banner.png"])

    def test_relative_links_and_heading_targets(self):
        for path, tokens in self.pages.items():
            for target, fragment in links(path, tokens):
                with self.subTest(path=path.name, target=target, fragment=fragment):
                    self.assertTrue(target.is_relative_to(ROOT) and target.exists())
                    if fragment and target.suffix == ".md":
                        self.assertIn(fragment, anchors(self.pages[target]))

    def test_public_guides_have_an_index_link_and_one_title(self):
        index = ROOT / "docs/README.md"
        start = ROOT / "getting-started/README.md"
        root = ROOT / "README.md"
        root_links = {target for target, _ in links(root, self.pages[root])}
        self.assertIn(start, root_links)
        self.assertIn(ROOT / "templates/README.md", root_links)
        integrations = ROOT / "integrations"
        self.assertIn(integrations / "oauth/README.md", root_links)
        skills = ROOT / "skills/INSTALL.md"
        self.assertIn(skills, root_links)
        skill_links = {target for target, _ in links(skills, self.pages[skills])}
        guides = {target for target, _ in links(start, self.pages[start])}
        indexed = {target for target, _ in links(index, self.pages[index])}
        # Each entry point and the shared renderer lead to the same guide.
        for entry in (
            "templates/manifest.rs",
            "templates/builtins/code-review.json",
            "crates/client/src/workspace/cli/template.rs",
            "mcp/src/ccp_mcp_server/workspace_template.py",
        ):
            references = {
                ROOT / area.guide.split("#")[0]
                for area in guide.suggest([entry])
                if area.title == "Workspace templates"
            }
            self.assertEqual(references, {ROOT / "templates/README.md"})
            indexed.update(references)
        for path, tokens in self.pages.items():
            if not path.relative_to(ROOT).parts[0].startswith("."):
                with self.subTest(page=path):
                    if path.parent == start.parent:
                        self.assertIn(path, guides | {start})
                    elif path.is_relative_to(skills.parent):
                        self.assertIn(path, skill_links | {skills})
                    elif path.is_relative_to(integrations):
                        self.assertIn(path, root_links)
                    elif path != index:
                        self.assertIn(path, indexed)
                    if path.parent != ROOT:  # Root includes a banner and title-free instructions.
                        self.assertEqual(sum(tag == "h1" for tag, _ in headings(tokens)), 1)

    def test_copyable_setup_prompt_links_to_the_playbook_without_shell_commands(self):
        readme = self.pages[ROOT / "README.md"]
        playbook = ROOT / "getting-started/PLAYBOOK.md"
        self.assertIn(playbook, {target for target, _ in links(ROOT / "README.md", readme)})
        prompt = next(token for token in readme if token.type == "fence")
        self.assertEqual(prompt.info.strip(), "text")
        self.assertIn("https://ccp.dev/setup", prompt.content.split())
        self.assertNotRegex(prompt.content, r"(?i)\b(curl|wget|bash|sh|powershell|irm|iex)\b")
        self.assertNotIn("|", prompt.content)
        setup = (ROOT / "getting-started/agent-setup.md").read_text()
        self.assertIn("--server --dry-run", setup)
        self.assertIn("--client --workspace-mcp --dry-run", setup)

    def test_short_install_commands_and_direct_downloads(self):
        readme = self.pages[ROOT / "README.md"]
        examples = {t.content.strip() for t in readme if t.type == "fence"}
        install = (ROOT / "docs/install.md").read_text().splitlines()
        docker = "curl -fsSL https://ccp.dev/docker | docker compose -f - up -d"
        windows = "irm https://ccp.dev/install.ps1 | iex"
        for command in ("curl -fsSL https://ccp.dev/install | bash", windows, docker):
            self.assertIn(command, examples)
            self.assertIn(command, install)
        self.assertIn(docker, (ROOT / "Dockerfile").read_text())
        self.assertIn(windows, (ROOT / "docs/client.md").read_text())
        downloads = set(destinations(readme))
        self.assertIn("install.sh?raw=true", downloads)
        self.assertIn("docker/workspace.yaml?raw=true", downloads)
        source = "https://raw.githubusercontent.com/squid-proxy-lovers/ccp/"
        self.assertTrue(any(u.startswith(source) and u.endswith("/install.ps1") for u in downloads))

    def test_agent_playbook_links_work_outside_a_checkout(self):
        path = ROOT / "getting-started/PLAYBOOK.md"
        targets = set()
        for address in destinations(self.pages[path]):
            with self.subTest(address=address):
                url = urlsplit(address)
                self.assertFalse(url.scheme or url.netloc or url.query or url.path.startswith("/"))
                page = (path.parent / unquote(url.path)).resolve()
                self.assertIn(page, self.pages)
                target = page.relative_to(ROOT).as_posix()
                targets.add(target)
                if url.fragment:
                    self.assertIn(url.fragment, anchors(self.pages[page]))

                # The short URL redirects to raw Markdown. Every guide must stay
                # in the same checkout, even when the branch name contains slashes.
                for branch in ("main", "feature/example"):
                    base = f"https://raw.githubusercontent.com/Squid-Proxy-Lovers/ccp/refs/heads/{branch}/"
                    resolved = urljoin(base + path.relative_to(ROOT).as_posix(), address)
                    expected = base + target + (f"#{url.fragment}" if url.fragment else "")
                    self.assertEqual(resolved, expected)
        self.assertTrue(
            {"getting-started/agent-setup.md", "docs/workspace-mcp.md", "docs/use-cases.md"}
            <= targets
        )

    def test_fenced_examples(self):
        for path, tokens in self.pages.items():
            lines = path.read_text().splitlines()
            for token in tokens:
                if token.type == "fence":
                    start, stop = token.map
                    with self.subTest(path=path.name, line=start + 1):
                        self.assertGreater(stop, start + 1)
                        self.assertEqual(lines[stop - 1].strip(), token.markup)
                        check_example(token.info.strip(), token.content)

    def test_example_checks_reject_invalid_inputs(self):
        with self.assertRaises(ValueError):
            check_example("json", '{"key":}')
        with self.assertRaises(ValueError):
            check_example("json", '{"key": NaN}')
        with self.assertRaises(ValueError):
            check_example("bash", "docker run <image> command")
        with self.assertRaises(subprocess.CalledProcessError):
            check_example("bash", "if true")
        with self.assertRaises(ValueError):
            check_example("bash", "tool <TOKEN> file")

    def test_shared_release_version(self):
        import tomllib

        version = source_version(ROOT)
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())
        for member in workspace["workspace"]["members"]:
            with self.subTest(member=member):
                package = tomllib.loads((ROOT / member / "Cargo.toml").read_text())["package"]
                self.assertEqual(package["version"], version)


class ToolReferenceTests(unittest.IsolatedAsyncioTestCase):
    async def test_documented_calls_match_registered_input_schemas(self):
        async with Client(mcp) as client:
            schemas = {
                tool.name: tool.input_schema if hasattr(tool, "input_schema") else tool.inputSchema
                for tool in await client.list_tools()
            }
        reference = (ROOT / "docs/tool-call-api.md").read_text()
        sections = re.split(r"^### `(\w+)`\s*$", reference, flags=re.M)
        self.assertCountEqual(sections[1::2], schemas.keys())
        for name, section in zip(sections[1::2], sections[2::2], strict=True):
            with self.subTest(tool=name):
                match = re.search(r"Arguments:\s*```json\n(.*?)\n```", section, re.S)
                self.assertIsNotNone(match)
                arguments = json.loads(match[1])
                schema = schemas[name]
                self.assertLessEqual(arguments.keys(), schema["properties"].keys())
                validate(arguments, schema)

    async def test_workspace_reference_names_match_discovery(self):
        config = WorkspaceConfig(Path(sys.executable), {"office": ROOT})
        with WorkspaceRuntime(config) as runtime:
            async with Client(build_server(runtime)) as client:
                registered = {tool.name for tool in await client.list_tools()}
        reference = (ROOT / "docs/workspace-mcp.md").read_text()
        names = set(re.findall(r"`(workspace_[a-z_]+)`", reference))
        templates = (ROOT / "templates/README.md").read_text()
        additions = set(re.findall(r"^### `(workspace_[a-z_]+)`$", templates, re.M))
        self.assertEqual(additions, {"workspace_templates", "workspace_apply_template"})
        self.assertTrue(additions <= registered)
        self.assertEqual(len(registered), 34)
        self.assertEqual(names - {"workspace_id", "workspace_ids"}, registered)
