#!/usr/bin/env bash
# Cephalopod Coordination Platform installer.
#
# curl -fsSL https://ccp.dev/install | bash
#
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

set -uo pipefail

REPO="squid-proxy-lovers/ccp"
REPO_RAW="https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main"
REPO_ROOT="$(CDPATH='' cd -P -- "$(dirname "${BASH_SOURCE[0]:-$0}" 2>/dev/null)" 2>/dev/null && pwd || echo "")"
INSTALL_DIR="${HOME:-}/.local/bin"
SESSION_NAME="my-session"
MODE="both"
ROLE_FLAG=""
DRY_RUN=false
NON_INTERACTIVE=false
START_LOCAL=false
OPEN_PANEL=false
LOCAL_PORT=8443
LOCAL_DATA="${HOME:-}/.ccp-server/workspace"
FROM_SOURCE=false
CHANNEL="stable"
RELEASE_VERSION=""
RELEASE_STAGE=""
PUBLISH_STAGE=""
MCP_CONFIG_WARNINGS=""
UNINSTALL=false
WORKSPACE_MCP=false
INSTALL_ONLY_OPTIONS=""
MCP_VENV_MARKER=".ccp-installer"
UNINSTALL_REMOVED=0
UNINSTALL_FAILED=0

# ── Colors ───────────────────────────────────────────────────────────────────

RED='' GREEN='' YELLOW='' CYAN='' BOLD='' DIM='' RESET=''
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != dumb ]; then
    RED=$'\033[31m'
    GREEN=$'\033[32m'
    YELLOW=$'\033[33m'
    CYAN=$'\033[36m'
    BOLD=$'\033[1m'
    DIM=$'\033[2m'
    RESET=$'\033[0m'
fi

info()  { printf '  %s\n' "$1"; }
ok()    { printf '%s  +%s %s\n' "$GREEN" "$RESET" "$1"; }
warn()  { printf '%s  !%s %s\n' "$YELLOW" "$RESET" "$1"; }
err()   { printf '%s  x%s %s\n' "$RED" "$RESET" "$1"; }
step()  { printf '\n%s%s  %s%s\n' "$BOLD" "$CYAN" "$1" "$RESET"; }

banner() {
    # A compact version of the panel's pixel squid. Keep logs plain.
    local utf8=false
    case "${LC_ALL:-${LC_CTYPE:-${LANG:-}}}" in
        *UTF-8*|*utf-8*|*UTF8*|*utf8*) utf8=true ;;
    esac
    if [ -t 1 ] && [ "$utf8" = true ] && [ "${TERM:-}" != dumb ]; then
        printf '\n%s     ▄██▄%s\n' "$CYAN" "$RESET"
        printf '%s   ▄██████▄%s     %sCCP installer%s\n' "$CYAN" "$RESET" "$BOLD" "$RESET"
        printf '%s  ▄████████▄%s    Cephalopod Coordination Platform\n' "$CYAN" "$RESET"
        printf '%s  ▀█ ████ █▀%s\n' "$CYAN" "$RESET"
        printf '%s   ▄██████▄%s\n' "$CYAN" "$RESET"
        printf '%s  ▀▀ ▄▀▀▄ ▀▀%s\n\n' "$CYAN" "$RESET"
    else
        printf 'CCP installer\n'
    fi
    info "GitHub     https://github.com/Squid-Proxy-Lovers/ccp"
}

installed() {
    local label="${RELEASE_VERSION:-source build}"
    if [ -n "$MCP_CONFIG_WARNINGS" ]; then
        printf '\n%s%s  CCP installed with warnings%s  %s\n' "$BOLD" "$YELLOW" "$RESET" "$label"
        info "$MCP_CONFIG_WARNINGS"
    else
        printf '\n%s%s  Installation complete%s  CCP %s\n' "$BOLD" "$GREEN" "$RESET" "$label"
    fi
}

# ── Args ─────────────────────────────────────────────────────────────────────

while [[ $# -gt 0 ]]; do
    case "$1" in
        --server|--local|--client|--docker)
            if [ -n "$ROLE_FLAG" ] && [ "$ROLE_FLAG" != "$1" ]; then
                err "$ROLE_FLAG cannot be combined with $1. Choose one install mode."
                exit 1
            fi
            ROLE_FLAG="$1"
            INSTALL_ONLY_OPTIONS+=" $1"
            case "$1" in
                --server|--local) START_LOCAL=true ;;
                --client) MODE=client ;;
                --docker) MODE=docker ;;
            esac
            shift
            ;;
        --install-dir)
            if [ $# -lt 2 ] || [[ "$2" == --* ]]; then err "--install-dir requires a value."; exit 1; fi
            INSTALL_DIR="$2"; shift 2
            ;;
        --session)
            if [ $# -lt 2 ] || [[ "$2" == --* ]]; then err "--session requires a value."; exit 1; fi
            SESSION_NAME="$2"; INSTALL_ONLY_OPTIONS+=" --session"; shift 2
            ;;
        --dry-run)     DRY_RUN=true; shift ;;
        --non-interactive) NON_INTERACTIVE=true; shift ;;
        --from-source) FROM_SOURCE=true; INSTALL_ONLY_OPTIONS+=" --from-source"; shift ;;
        --workspace-mcp) WORKSPACE_MCP=true; INSTALL_ONLY_OPTIONS+=" --workspace-mcp"; shift ;;
        --uninstall)   UNINSTALL=true; shift ;;
        --channel|--version)
            if [ $# -lt 2 ] || [[ "$2" == --* ]] || [ -z "$2" ]; then
                err "$1 requires a value."; exit 1
            fi
            if [ "$1" = "--channel" ]; then CHANNEL="$2"; else RELEASE_VERSION="$2"; fi
            INSTALL_ONLY_OPTIONS+=" $1"
            shift 2
            ;;
        -h|--help)
            cat <<EOF
Usage: bash install.sh [--server | --client | --docker] [OPTIONS]
Source: https://github.com/Squid-Proxy-Lovers/ccp

  Preview a server install     bash install.sh --server --dry-run
  Join with a coding agent     bash install.sh --client --workspace-mcp

  (default)        Choose Server or Client in a terminal. Without a terminal,
                   install both binaries without starting a server or configuring MCP.
  --server         Install both binaries and start local web setup in this terminal.
                   Opens the panel when supported. Press Ctrl+C to stop.
                   Data stays in ~/.ccp-server/workspace. Skips MCP.
  --local          Alias for --server
  --client         Client and native MCP bridge. Add --workspace-mcp to join a
                   workspace with a coding agent, as in the interactive Client option.
  --docker         Pull and start the server container
  --uninstall      Remove what this installer installed (see below)

Options:
  --dry-run              Preview the selected action offline without changing anything.
  --non-interactive      Skip the menu and browser. Without a mode, install both
                         binaries only. Explicit --server runs in the foreground.
  --install-dir <path>   Binary install directory (default: ~/.local/bin)
                         With --uninstall: the directory to remove from
  --session <name>       Docker session name (default: my-session)
  --from-source          Build from repo instead of downloading release binaries
  --channel <channel>    stable (default) or nightly
  --version <tag>        Pin an exact nightly release (requires --channel nightly)
  --workspace-mcp        Also register the workspace bridge (ccp-workspace-mcp) as
                         "ccp-workspace", reading the profiles listed in
                         ~/.ccp-client/workspace-mcp.json (or \$CCP_CLIENT_HOME).
                         Installs the MCP bridge without asking. The native
                         "ccp" entry is still configured.

Uninstall (bash install.sh --uninstall [--install-dir <path>]) removes
ccp-client, ccp-server and ccp-nightly.json from the install directory, the
ccp alias if it links to ccp-client, the MCP bridge environment in
~/.ccp-mcp/venv when it has the installer marker and only standard files
(never ~/.ccp-mcp/src), and the
"ccp" and "ccp-workspace" entries in the Claude and Cursor MCP configs when
they point at that bridge. It never deletes enrollment profiles, client
state, server data or Docker volumes. It prints where they are and how to remove them. It does not
edit Codex config.toml; remove the [mcp_servers.ccp] (and
[mcp_servers.ccp-workspace]) tables by hand.
EOF
            exit 0
            ;;
        *) err "Unknown option: $1"; exit 1 ;;
    esac
done

# Print the physical (symlink-free) absolute path of an existing path.
physical_path() {
    local path="$1" out dir
    if [ -d "$path" ]; then
        out="$(CDPATH='' cd -P -- "$path" && pwd -P)" || return 1
    else
        dir="$(CDPATH='' cd -P -- "$(dirname -- "$path")" && pwd -P)" || return 1
        out="${dir%/}/$(basename -- "$path")"
    fi
    # Some shells print // for the root; collapse any leading run of slashes.
    while [ "${out#//}" != "$out" ]; do out="${out#/}"; done
    printf '%s\n' "$out"
}

# Validate the environment and paths before anything is touched.
if [ -z "${HOME:-}" ]; then
    err "HOME is not set; it locates the install directory, MCP bridge and host configs."
    exit 1
fi
if [ -z "${INSTALL_DIR//\//}" ]; then
    err "--install-dir must be a directory path other than empty or /."
    exit 1
fi
if [ -d "$INSTALL_DIR" ] && [ "$(physical_path "$INSTALL_DIR")" = "/" ]; then
    err "--install-dir resolves to /; choose a specific directory."
    exit 1
fi
if [ "$UNINSTALL" = true ] && [ -n "$INSTALL_ONLY_OPTIONS" ]; then
    err "--uninstall only accepts --install-dir; it cannot be combined with:$INSTALL_ONLY_OPTIONS"
    exit 1
fi

if [ "$START_LOCAL" = true ] && { [ "$MODE" != both ] || [ "$WORKSPACE_MCP" = true ] ||
    [[ "$INSTALL_ONLY_OPTIONS" == *" --session"* ]]; }; then
    err "$ROLE_FLAG cannot be combined with --client, --docker, --session or --workspace-mcp."
    exit 1
fi

case "$CHANNEL" in
    stable|nightly) ;;
    *) err "Unknown channel: $CHANNEL (choose stable or nightly)."; exit 1 ;;
esac
if [ -n "$RELEASE_VERSION" ]; then
    if [ "$CHANNEL" != "nightly" ] || ! [[ "$RELEASE_VERSION" =~ ^nightly-[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{12}$ ]]; then
        err "--version requires --channel nightly and a nightly-YYYY-MM-DD-<12-character SHA> tag."
        exit 1
    fi
fi
if [ "$WORKSPACE_MCP" = true ] && [ "$MODE" = docker ]; then
    err "--workspace-mcp configures MCP hosts for a client install; it cannot be combined with --docker."
    exit 1
fi
if [ "$CHANNEL" = "nightly" ] && [ "$FROM_SOURCE" = true ]; then
    err "Choose --channel nightly for published builds or --from-source for your checkout."
    exit 1
fi

cleanup_release() {
    if [ -n "$RELEASE_STAGE" ]; then rm -rf "$RELEASE_STAGE"; fi
    if [ -n "$PUBLISH_STAGE" ]; then rm -f "$PUBLISH_STAGE"; fi
}
trap cleanup_release EXIT

# ── Helpers ──────────────────────────────────────────────────────────────────

detect_platform() {
    local os arch
    os="$(uname -s)"
    arch="$(uname -m)"

    case "$os" in
        Linux)  os="linux" ;;
        Darwin) os="darwin" ;;
        *)      err "Unsupported OS: $os"; exit 1 ;;
    esac

    case "$arch" in
        x86_64|amd64)  arch="x86_64" ;;
        arm64|aarch64) arch="aarch64" ;;
        *)             err "Unsupported architecture: $arch"; exit 1 ;;
    esac

    echo "${os}-${arch}"
}

resolve_destination() {
    local dest="$1" link hops=0 parent
    while true; do
        parent="$(CDPATH='' cd -P -- "${dest%/*}" && pwd -P)" || return 1
        dest="$parent/${dest##*/}"
        if [ ! -L "$dest" ]; then break; fi
        if [ "$hops" -ge 40 ] || [ ! -f "$dest" ]; then
            err "$dest is not a symlink to a regular file." >&2
            return 1
        fi
        link="$(readlink "$dest")" || return 1
        case "$link" in
            /*) dest="$link" ;;
            *) dest="$parent/$link" ;;
        esac
        hops=$((hops + 1))
    done
    if [ -e "$dest" ] && [ ! -f "$dest" ]; then
        err "$dest exists and is not a regular file; refusing to overwrite it." >&2
        return 1
    fi
    printf '%s\n' "$dest"
}

finish_publish() {
    local dest="$1"
    # mv can succeed by moving the stage *inside* a concurrently created
    # directory. Verify the postcondition before claiming publication.
    if ! mv -f "$PUBLISH_STAGE" "$dest" || [ ! -f "$dest" ] || [ -e "$dest/${PUBLISH_STAGE##*/}" ]; then
        err "Could not publish $dest."
        if [ -d "$dest" ]; then rm -f "$dest/${PUBLISH_STAGE##*/}"; fi
        rm -f "$PUBLISH_STAGE"
        PUBLISH_STAGE=""
        return 1
    fi
    PUBLISH_STAGE=""
}

publish_file() {
    local source="$1" dest mode="$3"
    dest="$(resolve_destination "$2")" || return 1
    PUBLISH_STAGE="$(mktemp "${dest}.stage.XXXXXX")" || return 1
    if ! cp "$source" "$PUBLISH_STAGE" || ! chmod "$mode" "$PUBLISH_STAGE"; then
        err "Could not stage $dest."
        return 1
    fi
    finish_publish "$dest"
}

publish_binary() {
    publish_file "$1" "$2" 0755
}

download_binary() {
    local name="$1" dest
    local platform
    dest="$(resolve_destination "$2")" || return 1
    platform="$(detect_platform)"
    publish_binary "$RELEASE_STAGE/$name-$platform" "$dest"
}

# Never pass "up" to a legacy binary that might interpret it as a session.
# Probe only verified downloads or a completed local build, before publication.
check_local_support() {
    [ "$START_LOCAL" = true ] || return 0
    local help
    if ! chmod +x "$1" || ! help="$("$1" --help 2>/dev/null)" ||
        [[ ! "$help" =~ [[:space:]]up[[:space:]] ]] ||
        ! help="$("$1" up --help 2>/dev/null)" ||
        [[ ! "$help" =~ [[:space:]]--data-dir([[:space:]]|$) ]]; then
        err "This build could not run local web setup. No binaries installed."
        info "Use a build with ccp-server up, or install again without local setup."
        return 1
    fi
    if [ ! -e "$LOCAL_DATA" ] && command -v python3 >/dev/null &&
        [[ "$help" == *"--https-listen"* && "$help" == *"--mtls-listen"* ]]; then
        # Reserve nothing persistently. The server still performs the final bind.
        LOCAL_PORT="$(python3 -I - <<'PY'
import errno
import socket
import sys

for port in range(8443, 8463, 2):
    with socket.socket() as panel, socket.socket() as client:
        try:
            panel.bind(("127.0.0.1", port))
            client.bind(("127.0.0.1", port + 1))
        except OSError as exc:
            if exc.errno == errno.EADDRINUSE:
                continue
            raise
        print(port)
        break
else:
    sys.exit("Local ports 8443 through 8462 are busy. Stop a server or use a custom listener.")
PY
)" || return 1
    fi
    if [ "$NON_INTERACTIVE" = false ] && [ -t 1 ] && [[ "$help" =~ [[:space:]]--open([[:space:]]|$) ]]; then
        OPEN_PANEL=true
    fi
}

prepare_stable_release() {
    if ! command -v python3 &>/dev/null; then
        err "Python 3 is required to select and verify stable releases."
        return 1
    fi
    RELEASE_STAGE="$(mktemp -d)" || return 1
    local api="https://api.github.com/repos/${REPO}/releases/latest"
    if ! download_release_file "$api" "$RELEASE_STAGE/release.json"; then
        stable_release_error "Stable release discovery failed. No binaries installed."
        return 1
    fi
    RELEASE_VERSION="$(python3 -I - "$RELEASE_STAGE/release.json" <<'PY'
import json, re, sys
release = json.load(open(sys.argv[1]))
tag = release.get("tag_name", "")
if release.get("draft") or release.get("prerelease") or not re.fullmatch(r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", tag):
    sys.exit("Invalid stable release")
print(tag)
PY
    )" || {
        stable_release_error "Stable release selection failed. No binaries installed."
        return 1
    }
    local platform base asset
    platform="$(detect_platform)" || return 1
    base="https://github.com/${REPO}/releases/download/${RELEASE_VERSION}"
    info "Downloading $RELEASE_VERSION from GitHub Releases for $platform"
    local assets=("ccp-client-$platform")
    if [ "$INSTALL_MCP" = true ]; then assets+=("ccp-mcp.tar.gz"); fi
    if [ "$MODE" = both ]; then assets+=("ccp-server-$platform"); fi
    for asset in SHA256SUMS "${assets[@]}"; do
        if ! download_release_file "$base/$asset" "$RELEASE_STAGE/$asset"; then
            stable_release_error "Stable download failed: $asset. No binaries installed."
            return 1
        fi
    done
    if ! python3 -I - "$RELEASE_STAGE" "${assets[@]}" <<'PY'
import hashlib, pathlib, re, sys
stage = pathlib.Path(sys.argv[1])
checksums = {}
for line in (stage / "SHA256SUMS").read_text().splitlines():
    match = re.fullmatch(r"([0-9a-f]{64})  ([a-zA-Z0-9_.-]+)", line)
    if not match or match[2] in checksums:
        sys.exit("Invalid stable checksum manifest")
    checksums[match[2]] = match[1]
for name in sys.argv[2:]:
    if hashlib.sha256((stage / name).read_bytes()).hexdigest() != checksums.get(name):
        sys.exit(f"Stable checksum mismatch: {name}")
PY
    then
        stable_release_error "Stable verification failed. No binaries installed."
        return 1
    fi
    ok "SHA-256 checksums match the release manifest"
    check_local_support "$RELEASE_STAGE/ccp-server-$platform"
}

stable_release_error() {
    err "$1"
    info "Try installing from source instead:"
    echo -e "  ${DIM}curl -fsSL ${REPO_RAW}/install.sh | bash -s -- --from-source${RESET}"
}

download_release_file() {
    local url="$1" dest="$2"
    if command -v curl &>/dev/null; then
        curl -fsSL "$url" -o "$dest"
    elif command -v wget &>/dev/null; then
        wget -q "$url" -O "$dest"
    else
        err "Need curl or wget to download nightlies."
        return 1
    fi
}

install_nightly_binaries() {
    if ! command -v python3 &>/dev/null; then
        err "Python 3 is required to select and verify nightly builds."
        exit 1
    fi
    RELEASE_STAGE="$(mktemp -d)" || exit 1
    local page=1 selection platform asset base
    if [ -z "$RELEASE_VERSION" ]; then
        while true; do
            if ! download_release_file "https://api.github.com/repos/${REPO}/releases?per_page=100&page=$page" "$RELEASE_STAGE/releases.json"; then
                err "Could not discover nightly releases."
                exit 1
            fi
            selection="$(python3 -I - "$RELEASE_STAGE/releases.json" <<'PY'
import json, re, sys
releases = json.load(open(sys.argv[1]))
if not isinstance(releases, list):
    sys.exit("Invalid GitHub release response")
candidates = [item for item in releases if item.get("prerelease") and not item.get("draft")
              and re.fullmatch(r"nightly-\d{4}-\d{2}-\d{2}-[0-9a-f]{12}", item.get("tag_name", ""))]
print(max(candidates, key=lambda item: item["published_at"])["tag_name"] if candidates
      else ("more" if releases else "none"))
PY
            )" || exit 1
            case "$selection" in
                more) page=$((page + 1)) ;;
                none) err "No published nightly is available yet."; exit 1 ;;
                *) RELEASE_VERSION="$selection"; break ;;
            esac
        done
    fi
    platform="$(detect_platform)" || exit 1
    base="https://github.com/${REPO}/releases/download/${RELEASE_VERSION}"
    step "Downloading nightly ${BOLD}$RELEASE_VERSION${RESET} for $platform"
    local assets=("ccp-client-$platform" "build-info.json")
    if [ "$INSTALL_MCP" = true ]; then assets+=("ccp-mcp.tar.gz"); fi
    if [ "$MODE" = "both" ]; then assets+=("ccp-server-$platform"); fi
    for asset in SHA256SUMS "${assets[@]}"; do
        if ! download_release_file "$base/$asset" "$RELEASE_STAGE/$asset"; then
            err "Nightly download failed: $asset. No binaries installed."
            exit 1
        fi
    done
    if ! python3 -I - "$RELEASE_STAGE" "$RELEASE_VERSION" "${assets[@]}" <<'PY'
import hashlib, json, pathlib, re, sys
stage, tag = pathlib.Path(sys.argv[1]), sys.argv[2]
checksums = {}
for line in (stage / "SHA256SUMS").read_text().splitlines():
    match = re.fullmatch(r"([0-9a-f]{64})  ([a-zA-Z0-9_.-]+)", line)
    if not match or match[2] in checksums:
        sys.exit("Invalid nightly checksum manifest")
    checksums[match[2]] = match[1]
for name in sys.argv[3:]:
    if hashlib.sha256((stage / name).read_bytes()).hexdigest() != checksums.get(name):
        sys.exit(f"Nightly checksum mismatch: {name}")
source = json.loads((stage / "build-info.json").read_text())["source_sha"]
if not re.fullmatch(r"[0-9a-f]{40}", source) or not tag.endswith("-" + source[:12]):
    sys.exit("Nightly metadata does not match the selected release")
PY
    then
        err "Nightly verification failed. No binaries installed."
        exit 1
    fi
    check_local_support "$RELEASE_STAGE/ccp-server-$platform" || exit 1
    # Verify every component before replacing any installed binary.
    for asset in "ccp-client" "ccp-server"; do
        if [ "$asset" = "ccp-server" ] && [ "$MODE" = "client" ]; then continue; fi
        publish_binary "$RELEASE_STAGE/$asset-$platform" "$INSTALL_DIR/$asset" || exit 1
    done
    publish_file "$RELEASE_STAGE/build-info.json" "$INSTALL_DIR/ccp-nightly.json" 0644 || exit 1
}

build_from_source() {
    if ! command -v cargo &>/dev/null; then
        err "Rust is not installed."
        info "Get it at ${BOLD}https://rustup.rs${RESET}"
        exit 1
    fi

    if [ "$MODE" != "client" ]; then
        if ! command -v npm &>/dev/null || ! command -v node &>/dev/null; then
            err "Server source builds require Node.js 24 or newer and npm."
            exit 1
        fi
        if ! node -e 'process.exit(Number(process.versions.node.split(".")[0]) >= 24 ? 0 : 1)'; then
            err "Server source builds require Node.js 24 or newer."
            exit 1
        fi
    fi

    local build_dir="$REPO_ROOT"

    if [ -z "$build_dir" ] || [ ! -f "$build_dir/Cargo.toml" ]; then
        build_dir="$(mktemp -d)"
        step "Cloning repo..."
        if ! git clone --depth 1 "https://github.com/${REPO}.git" "$build_dir" 2>&1; then
            err "Clone failed. Run this from inside the repo instead."
            exit 1
        fi
    fi

    local packages=(-p client)
    if [ "$MODE" != "client" ]; then
        step "Installing locked frontend build dependencies..."
        if ! npm ci --prefix "$build_dir/crates/server/web" --ignore-scripts; then
            err "Frontend dependency installation failed. No binaries installed."
            exit 1
        fi
        packages+=(-p server)
    fi
    step "Building ${BOLD}release${RESET}${CYAN} binaries...${RESET}"
    if ! (CDPATH='' cd -P -- "$build_dir" && cargo build --release --locked "${packages[@]}"); then
        err "Build failed."
        exit 1
    fi

    mkdir -p "$INSTALL_DIR" || return 1
    if [ "$MODE" != "client" ]; then
        check_local_support "$build_dir/target/release/server" || return 1
        publish_binary "$build_dir/target/release/server" "$INSTALL_DIR/ccp-server" || return 1
    fi
    publish_binary "$build_dir/target/release/client" "$INSTALL_DIR/ccp-client" || return 1

    if [ "$build_dir" != "$REPO_ROOT" ]; then
        rm -rf "$build_dir" || return 1
    fi
}

install_ccp_alias() {
    local alias_path="$INSTALL_DIR/ccp"
    if [ -e "$alias_path" ] || [ -L "$alias_path" ]; then
        if [ -L "$alias_path" ] && [ "$(readlink "$alias_path")" = "ccp-client" ]; then
            return
        fi
        warn "An existing ccp path was retained. Use ccp-client for CCP."
        return
    fi
    if command -v ccp &>/dev/null; then
        warn "An existing ccp command was retained. Use ccp-client for CCP."
        return
    fi
    if ! ln -s ccp-client "$alias_path"; then
        warn "The ccp alias could not be created. Use ccp-client for CCP."
    fi
}

ensure_path() {
    if ! echo "$PATH" | tr ':' '\n' | grep -qx "$INSTALL_DIR"; then
        echo ""
        warn "Add to your shell profile:"
        echo -e "  ${DIM}export PATH=\"$INSTALL_DIR:\$PATH\"${RESET}"
    fi
}

# Create the MCP virtual environment and mark it as ours. The marker is written
# only for an environment this installer creates; an existing one is reused as
# is and never marked, so uninstall can tell the two apart.
create_mcp_venv() {
    local venv_dir="$1"
    python3 -I -m venv "$venv_dir" || return 1
    printf '%s\n' "Created by the CCP installer. Uninstall removes this environment only while it holds just standard virtual environment files." > "$venv_dir/$MCP_VENV_MARKER" || return 1
}

install_mcp_bridge() {
    if ! command -v python3 &>/dev/null; then
        err "Python 3 is required for the MCP bridge."
        return 1
    fi

    local mcp_home="$HOME/.ccp-mcp"
    local venv_dir="$mcp_home/venv"
    local mcp_src

    if [ "$FROM_SOURCE" = false ]; then
        step "Installing MCP bridge from $RELEASE_VERSION"
        if [ ! -d "$venv_dir" ] && ! create_mcp_venv "$venv_dir"; then
            err "Could not create the MCP environment."; exit 1
        fi
        if ! "$venv_dir/bin/pip" install --quiet --upgrade --force-reinstall "$RELEASE_STAGE/ccp-mcp.tar.gz"; then
            err "Release MCP installation failed."; exit 1
        fi
        ok "MCP bridge installed in $venv_dir"
        return
    fi

    if [ "$FROM_SOURCE" = true ] && [ -n "$REPO_ROOT" ] && [ -d "$REPO_ROOT/mcp" ]; then
        mcp_src="$REPO_ROOT/mcp"
    else
        mcp_src="$mcp_home/src"
        if [ ! -d "$mcp_src" ]; then
            mkdir -p "$mcp_home" || return 1
            git clone --depth 1 "https://github.com/${REPO}.git" "$mcp_home/repo" || return 1
            mv "$mcp_home/repo/mcp" "$mcp_src" || return 1
            rm -rf "$mcp_home/repo" || return 1
        fi
    fi

    step "Installing MCP bridge..."
    if [ ! -d "$venv_dir" ]; then
        create_mcp_venv "$venv_dir" || return 1
    fi
    "$venv_dir/bin/pip" install --quiet --upgrade pip || return 1
    "$venv_dir/bin/pip" install --quiet -e "$mcp_src" || return 1
    ok "MCP bridge installed in $venv_dir"
}

mcp_config_warning() {
    warn "$2"
    if [ -n "$MCP_CONFIG_WARNINGS" ]; then MCP_CONFIG_WARNINGS+="; "; fi
    MCP_CONFIG_WARNINGS+="the $1 MCP config was not written"
}

# Inspect or update the Codex config with one python3 process. Mode
# "check CONFIG NAME" prints the state of [mcp_servers.NAME]: present, absent,
# unsafe (a value we must not touch or extend), unsupported (no tomllib) or
# invalid (unparseable). NAME is ccp or ccp-workspace. Mode
# "append CONFIG NAME COMMAND KEY=VALUE..." builds the entry and its env table
# with escaped TOML strings, takes an flock on the sidecar file
# CONFIG.ccp-lock, retrying for about two seconds (CCP_CODEX_LOCK_RETRIES tenths of a second, for tests),
# then reads, validates and appends the entry through one descriptor on the
# config, in place, all in that one process, so the kernel drops the lock
# however the process ends. If the write fails, or the path stops naming the
# file that was written, or the process gets HUP, INT or TERM, the config is
# truncated back to its original size, but only when the file is exactly the
# validated bytes plus the bytes this process wrote; another process's
# in-place edits are never cut off, and nothing is cut when nothing was
# written. SIGKILL or power loss mid-write can still leave a partial append,
# as the old "cat >>" could; nothing rolls that back. A read-only config is never replaced. It prints added, locked
# (contention), failed (lock or write error), changed (the file differed
# from what was validated, nothing written), damaged (a write failed and
# someone else's bytes made a rollback unsafe), badentry (the
# entry itself is not valid TOML) or a check state. The lock file itself is
# left in place; only the lock on it matters.
codex_config_tool() {
    local out
    out="$(python3 -I - "$@" <<'PY'
import os, signal, sys, time
try:
    import tomllib
except ModuleNotFoundError:
    print("unsupported")
    sys.exit(0)


NAME = sys.argv[3]


def classify(config):
    servers = config.get("mcp_servers", {})
    if not isinstance(servers, dict):
        return "unsafe"
    if NAME not in servers:
        return "absent"
    return "present" if isinstance(servers[NAME], dict) else "unsafe"


def inspect(raw):
    try:
        return classify(tomllib.loads(raw.decode("utf-8")))
    except (ValueError, RecursionError, MemoryError):
        return "invalid"


def check(path):
    try:
        with open(path, "rb") as stream:
            return inspect(stream.read())
    except OSError:
        return "invalid"


def quote(value):
    named = {
        "\\": "\\\\", '"': '\\"', "\b": "\\b", "\t": "\\t",
        "\n": "\\n", "\f": "\\f", "\r": "\\r",
    }
    chars = []
    for char in value:
        if char in named:
            chars.append(named[char])
        elif ord(char) < 0x20 or ord(char) == 0x7F:
            chars.append("\\u%04x" % ord(char))
        else:
            chars.append(char)
    return '"' + "".join(chars) + '"'


def build_block(command, *pairs):
    lines = ["", "[mcp_servers." + NAME + "]", "command = " + quote(command), ""]
    lines.append("[mcp_servers." + NAME + ".env]")
    for pair in pairs:
        key, _, value = pair.partition("=")
        lines.append(key + " = " + quote(value))
    block = "\n".join(lines)
    block.encode("utf-8")
    tomllib.loads(block)
    return block


def retries():
    try:
        return max(1, int(os.environ.get("CCP_CODEX_LOCK_RETRIES", "20")))
    except ValueError:
        return 20


def acquire(path):
    import fcntl
    fd = os.open(path + ".ccp-lock", os.O_RDWR | os.O_CREAT, 0o600)
    for _ in range(retries()):
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return True
        except BlockingIOError:
            time.sleep(0.1)
    return False


def read_all(fd, size):
    chunks = []
    offset = 0
    while offset < size:
        chunk = os.pread(fd, size - offset, offset)
        if not chunk:
            break
        chunks.append(chunk)
        offset += len(chunk)
    return b"".join(chunks)


class Damaged(Exception):
    """The config changed under a failed write, so it was not rolled back."""


def write_tail(fd, before, path, tail, written):
    view = memoryview(tail)
    while view:
        count = os.write(fd, view)
        written[0] += count
        view = view[count:]
    os.fsync(fd)
    current = os.stat(path)
    if (current.st_dev, current.st_ino) != (before.st_dev, before.st_ino):
        raise OSError("config was replaced during the update")


def roll_back(fd, original, tail, written):
    # Undo only what this process appended. With nothing written there is
    # nothing of ours to remove. Otherwise the file must be exactly the
    # validated bytes plus the bytes os.write reported; anything else includes
    # edits by another writer, and cutting it off would destroy that work.
    if written == 0:
        return
    if read_all(fd, os.fstat(fd).st_size) != original + tail[:written]:
        raise Damaged
    os.ftruncate(fd, len(original))
    os.fsync(fd)


def append(path, block):
    # One descriptor does the read, the validation and the write. Right before
    # writing, the file is read again and must still equal the validated bytes.
    # Appending in place keeps the inode, mode, ACLs, xattrs and owner; opening
    # the path follows a symlink and fails on a read-only file. An editor that
    # writes without taking our lock can still race in the tiny window between
    # that last comparison and the write; that is accepted.
    tail = (block + "\n").encode("utf-8")
    fd = os.open(path, os.O_RDWR | os.O_APPEND)
    try:
        before = os.fstat(fd)
        original = read_all(fd, before.st_size)
        state = inspect(original)
        if state != "absent":
            return state
        try:
            candidate = tomllib.loads((original + tail).decode("utf-8"))
        except (UnicodeDecodeError, RecursionError, MemoryError):
            return "invalid"
        except tomllib.TOMLDecodeError:
            return "unsafe"
        if classify(candidate) != "present":
            return "unsafe"
        if read_all(fd, os.fstat(fd).st_size) != original:
            return "changed"
        written = [0]
        try:
            write_tail(fd, before, path, tail, written)
        except BaseException:
            roll_back(fd, original, tail, written[0])
            raise
        return "added"
    finally:
        os.close(fd)


mode, path = sys.argv[1], sys.argv[2]
if mode == "check":
    print(check(path))
    sys.exit(0)
try:
    block = build_block(*sys.argv[4:])
except ValueError:
    print("badentry")
    sys.exit(0)
for name in ("SIGHUP", "SIGINT", "SIGTERM"):
    signal.signal(getattr(signal, name), lambda *_: sys.exit(1))
try:
    print(append(path, block) if acquire(path) else "locked")
except Damaged:
    print("damaged")
except (ImportError, OSError):
    print("failed")
PY
    )" || out=""
    case "$out" in
        present|absent|unsafe|unsupported|invalid|added|locked|failed|badentry|changed|damaged) echo "$out" ;;
        *) if [ "$1" = append ]; then echo failed; else echo invalid; fi ;;
    esac
}

# configure_codex_mcp LABEL CONFIG NAME COMMAND KEY=VALUE...
configure_codex_mcp() {
    local label="$1" codex_config="$2" name="$3" t entry=""
    local codex_state
    shift 3
    t="[mcp_servers.$name]"
    if [ "$name" != ccp ]; then entry="$name "; fi
    codex_state="$(codex_config_tool check "$codex_config" "$name")"
    if [ "$codex_state" = absent ]; then
        codex_state="$(codex_config_tool append "$codex_config" "$name" "$@")"
        if [ "$codex_state" = added ]; then
            ok "Added ${entry}to $codex_config"
            return
        fi
    fi
    case "$codex_state" in
        present) ok "$codex_config already configured${entry:+ for $name}" ;;
        unsupported) mcp_config_warning "$label" "Could not check $codex_config: Python 3.11+ is required; add $t manually" ;;
        invalid) mcp_config_warning "$label" "Could not parse $codex_config; repair the TOML, then add $t" ;;
        locked) mcp_config_warning "$label" "Another installer is updating $codex_config (lock file $codex_config.ccp-lock is held); retry later or add $t manually" ;;
        failed) mcp_config_warning "$label" "Could not update $codex_config" ;;
        changed) mcp_config_warning "$label" "Could not update $codex_config: it changed during the update and was left as it is; retry or add $t manually" ;;
        damaged) mcp_config_warning "$label" "Could not update $codex_config cleanly: it changed during the update and may need manual repair; check it, then add $t if it is missing" ;;
        badentry) mcp_config_warning "$label" "Could not build a valid $t entry for $codex_config; add it manually" ;;
        *) mcp_config_warning "$label" "Cannot add $t to $codex_config safely: mcp_servers or mcp_servers.$name is not a table that can be extended (a scalar, array or inline table); replace it, then add the entry manually" ;;
    esac
}

# Succeeds when HOME, or any component from HOME down to $1, is a symlink, or
# when $1 is not under HOME. Such a path is managed elsewhere (a dotfiles
# repository, for example), so neither install nor uninstall rewrites it.
home_path_has_symlink() {
    local path="$HOME" part
    local -a parts
    if [ -L "$path" ]; then return 0; fi
    case "$1" in "$HOME"/*) ;; *) return 0 ;; esac
    IFS=/ read -r -a parts <<< "${1#"$HOME"/}"
    for part in "${parts[@]}"; do
        path="$path/$part"
        if [ -L "$path" ]; then return 0; fi
    done
    return 1
}

# Add missing servers together to the mcpServers object of a JSON config (Claude's
# ~/.claude.json, Cursor's ~/.cursor/mcp.json), with one python3 process.
#
#   json_mcp_tool MODE CONFIG NAME COMMAND KEY=VALUE... [--entry NAME COMMAND KEY=VALUE...]
# The optional second entry shares the first entry's backup and atomic write.
#
# Every value arrives as an argument and every file is built with json.dumps,
# so quotes, backslashes and other characters in paths are never parsed as
# Python or JSON syntax. MODE is:
#   update  add missing entries to an existing CONFIG;
#   create  the same, but create CONFIG (mode 0600) when it does not exist;
#   print   print the entries for manual setup and touch nothing.
# An update parses the file (refusing invalid UTF-8 or JSON, a non-object top
# level or mcpServers, repeated keys, and numbers that would not round-trip),
# leaves an existing NAME entry as it is, and keeps every other setting, the
# key order, non-ASCII text and the trailing newline. The new text goes to a
# temporary file in the same directory, which is fsynced and given the
# original mode and, where permitted, owner. Save an owner-only backup as
# CONFIG.backup.<UTC time>.<random>. After syncing the backup, check the
# config again in case Claude Code or Cursor saved it. If the same file,
# mode and content are still present, os.replace publishes the new file
# atomically. A new file is linked into place, so it never replaces a file
# created in the meantime. The final component is opened with O_NOFOLLOW, and
# a file with other hard links is refused, so a link is never replaced by a
# copy; callers also check the directories with home_path_has_symlink. A
# config this user cannot write is left alone, as for Codex. The temporary
# file is removed on every failure, including HUP, INT and TERM. Like the
# Codex append, a writer that saves in the moment between the final read and
# the rename can still be lost; that window is accepted.
# Output: the first line is added or added-kept (existing workspace entry
# retained, second line for either result: backup path), created,
# present, missing, invalid, unsafe, linked, notfile, readonly, changed,
# badentry or failed (second line: the system error).
json_mcp_tool() {
    python3 -I - "$@" <<'PY'
import decimal, errno, json, os, secrets, signal, stat, sys, tempfile, time


class Outcome(Exception):
    """A result reported to the shell instead of a traceback."""


def emit(*lines):
    sys.stdout.buffer.write(b"".join(os.fsencode(line) + b"\n" for line in lines))
    sys.stdout.buffer.flush()


def build_entry(command, pairs):
    env = {}
    for pair in pairs:
        key, sep, value = pair.partition("=")
        if not sep or not key or key in env:
            raise Outcome("badentry")
        env[key] = value
    entry = {"command": command, "env": env}
    try:
        # Bytes that are not UTF-8 cannot be written to JSON faithfully.
        json.dumps(entry, ensure_ascii=False).encode("utf-8")
    except UnicodeEncodeError:
        raise Outcome("badentry")
    return entry


def render(value, newline):
    try:
        data = json.dumps(value, indent=2, ensure_ascii=False).encode("utf-8")
    except UnicodeEncodeError:
        # Lone surrogates written as escapes in the file must stay escaped.
        data = json.dumps(value, indent=2).encode("ascii")
    return data + b"\n" if newline else data


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise Outcome("unsafe")
        result[key] = value
    return result


def reject_constant(text):
    # Python accepts NaN and infinities by default, but JSON does not.
    raise Outcome("invalid")


def exact_float(text):
    # Check the number that json.dumps will actually write, including
    # overflow, underflow and loss of significant digits.
    value = float(text)
    if decimal.Decimal(text) != decimal.Decimal(str(value)):
        raise Outcome("unsafe")
    return value


def check_depth(value, depth=0):
    # Python 3.15 can decode nesting that older decoders reject. Bound the
    # depth before reformatting, which also grows indentation at each level.
    if isinstance(value, dict):
        children = value.values()
    elif isinstance(value, list):
        children = value
    else:
        return
    if depth >= 256:
        raise Outcome("invalid")
    for child in children:
        check_depth(child, depth + 1)


def parse(raw):
    try:
        config = json.loads(
            raw.decode("utf-8"), object_pairs_hook=unique_keys,
            parse_float=exact_float, parse_constant=reject_constant,
        )
        check_depth(config)
    except (ValueError, RecursionError, MemoryError, decimal.InvalidOperation):
        raise Outcome("invalid")
    if not isinstance(config, dict):
        raise Outcome("unsafe")
    servers = config.setdefault("mcpServers", {})
    if not isinstance(servers, dict):
        raise Outcome("unsafe")
    return config, servers


def read_config(path):
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | getattr(os, "O_CLOEXEC", 0)
    try:
        fd = os.open(path, flags)
    except FileNotFoundError:
        return None, b""
    except OSError as error:
        if error.errno in (errno.ELOOP, errno.EMLINK):
            raise Outcome("linked")
        raise
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode):
            raise Outcome("notfile")
        chunks = []
        chunk = os.read(fd, 65536)
        while chunk:
            chunks.append(chunk)
            chunk = os.read(fd, 65536)
        return info, b"".join(chunks)
    finally:
        os.close(fd)


def discard(path):
    try:
        os.unlink(path)
    except OSError:
        pass


def sync_directory(path):
    try:
        fd = os.open(os.path.dirname(path) or ".", os.O_RDONLY)
    except OSError:
        return
    try:
        os.fsync(fd)
    except OSError:
        pass
    finally:
        os.close(fd)


def write_synced(fd, data):
    with os.fdopen(fd, "wb") as handle:
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())


def stage(path, data, mode, owner):
    directory, base = os.path.split(path)
    fd, temp = tempfile.mkstemp(dir=directory or ".", prefix=base + ".ccp-")
    try:
        write_synced(fd, data)
        if owner is not None:
            try:
                os.chown(temp, owner.st_uid, owner.st_gid)
            except OSError:
                pass
        os.chmod(temp, mode)
    except BaseException:
        discard(temp)
        raise
    return temp


def backup(path, raw):
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    target = "%s.backup.%s.%s" % (path, stamp, secrets.token_hex(4))
    fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    try:
        write_synced(fd, raw)
    except BaseException:
        discard(target)
        raise
    return target


def update(path, entries):
    before, raw = read_config(path)
    if before is None:
        raise Outcome("missing")
    if before.st_nlink > 1:
        raise Outcome("linked")
    config, servers = parse(raw)
    missing = {name: entry for name, entry in entries.items() if name not in servers}
    if not missing:
        raise Outcome("present")
    kept = "ccp-workspace" in entries and "ccp-workspace" in servers
    # Renaming would bypass the file's own permissions; respect a read-only file.
    if not os.access(path, os.W_OK):
        raise Outcome("readonly")
    servers.update(missing)
    data = render(config, raw.endswith(b"\n"))
    temp = stage(path, data, stat.S_IMODE(before.st_mode), before)
    try:
        saved = backup(path, raw)
        try:
            # A host can save while the backup is syncing. Check again as
            # close to publication as possible, including permission changes.
            after, current = read_config(path)
            if after is None or not os.path.samestat(before, after) or current != raw:
                raise Outcome("changed")
            if (before.st_mode, before.st_uid, before.st_gid, before.st_nlink) != (
                after.st_mode, after.st_uid, after.st_gid, after.st_nlink
            ):
                raise Outcome("changed")
            os.replace(temp, path)
        except BaseException:
            # The rename did not happen, so the original is still in place.
            if os.path.lexists(temp):
                discard(saved)
            raise
    finally:
        discard(temp)
    sync_directory(path)
    return ["added-kept" if kept else "added", saved]


def create_or_update(path, entries):
    try:
        return update(path, entries)
    except Outcome as outcome:
        if outcome.args[0] != "missing":
            raise
    temp = stage(path, render({"mcpServers": entries}, True), 0o600, None)
    try:
        # link() never replaces an existing name, so a file saved meanwhile wins.
        os.link(temp, path)
    except FileExistsError:
        raise Outcome("changed")
    finally:
        discard(temp)
    sync_directory(path)
    return ["created"]


def main(mode, path, name, command, *pairs):
    # A KEY=VALUE argument cannot equal the separator, including when
    # VALUE contains spaces, equals signs or the literal string "--entry".
    if "--entry" in pairs:
        split = pairs.index("--entry")
        other, executable, *env = pairs[split + 1:]
        entries = {
            name: build_entry(command, pairs[:split]),
            other: build_entry(executable, env),
        }
    else:
        entries = {name: build_entry(command, pairs)}
    if mode == "print":
        emit(render(entries, False).decode("utf-8"))
        return
    for signame in ("SIGHUP", "SIGINT", "SIGTERM"):
        signal.signal(getattr(signal, signame), lambda *_: sys.exit(1))
    if mode == "create":
        emit(*create_or_update(path, entries))
    else:
        emit(*update(path, entries))


try:
    main(*sys.argv[1:])
except Outcome as outcome:
    if sys.argv[1] == "print":
        sys.exit(1)
    emit(outcome.args[0])
except OSError as error:
    emit("failed", error.strerror or str(error))
PY
}

# Print the JSON MCP entries to add by hand.
print_json_mcp_block() {
    local block
    block="$(json_mcp_tool print "" "$@")" || return 0
    echo ""
    printf '%s\n' "$block"
}

# configure_json_mcp LABEL CONFIG MODE ENTRY... [--entry ENTRY...]
# Add missing entries with json_mcp_tool (MODE update or create) and report the
# result. Anything that is not written is a warning, followed by the entry to
# add by hand.
configure_json_mcp() {
    local host="$1" label="$1" config="$2" mode="$3" name="$4" out status detail="" arg
    shift 3
    for arg in "$@"; do
        if [ "$arg" = --entry ]; then
            label="$label workspace"
            name=ccp-workspace
        fi
    done
    if home_path_has_symlink "$config"; then
        status=linked
    else
        out="$(json_mcp_tool "$mode" "$config" "$@")" || out=failed
        status="${out%%$'\n'*}"
        if [ "$status" != "$out" ]; then detail="${out#*$'\n'}"; fi
    fi
    case "$status" in
        added|added-kept)
            ok "Added to $config"
            if [ "$status" = added-kept ]; then ok "$config already has a ccp-workspace entry; it was kept"; fi
            info "The previous version was saved as $detail"
            return ;;
        created) ok "Created $config"; return ;;
        present)
            ok "$config already configured"
            if [ "$name" = ccp-workspace ]; then ok "$config already has a ccp-workspace entry; it was kept"; fi
            return ;;
        linked)
            if [ "$name" = ccp-workspace ] && [ -L "$config" ]; then
                mcp_config_warning "$label" "$config is a symlink and was not edited. Add the missing entries under mcpServers by hand:"
            else
                mcp_config_warning "$label" "$config is a symlink, sits under one, or has other hard links, so it was not edited. Add the missing entries under mcpServers by hand:"
            fi ;;
        invalid) mcp_config_warning "$label" "Could not parse $config as UTF-8 JSON; it was left unchanged. Repair it and re-run, or add the \"$name\" entry under mcpServers by hand:" ;;
        unsafe) mcp_config_warning "$label" "Cannot add \"$name\" to $config safely: it is not a JSON object with an mcpServers object, repeats a key, or holds a number that would change when rewritten. It was left unchanged; add the entry by hand:" ;;
        changed) mcp_config_warning "$label" "$config changed while the installer was updating it, probably because $host is running, and was left as it is. Quit $host and re-run, or add the \"$name\" entry under mcpServers by hand:" ;;
        readonly) mcp_config_warning "$label" "$config is read-only for this user, so it was not edited. Add the \"$name\" entry under mcpServers by hand:" ;;
        notfile) mcp_config_warning "$label" "Could not create $config: it exists and is not a regular file. Replace it with a file holding this entry under mcpServers:" ;;
        missing) mcp_config_warning "$label" "Could not update $config: it was removed during the update. Re-run, or add the \"$name\" entry under mcpServers by hand:" ;;
        badentry) mcp_config_warning "$label" "Could not build a valid \"$name\" entry for $config: a path is not valid UTF-8. Add the entry by hand." ;;
        *) mcp_config_warning "$label" "Could not update $config${detail:+: $detail}. Add the \"$name\" entry under mcpServers by hand:" ;;
    esac
    print_json_mcp_block "$@"
}

# The bridge requires at least one explicitly chosen alias, so never create
# or edit this file during installation.
check_workspace_profiles() {
    local ws_config="$1" mode
    if [ -L "$ws_config" ] || { [ -e "$ws_config" ] && [ ! -f "$ws_config" ]; }; then
        warn "$ws_config is not a regular file; the workspace bridge refuses it. Replace it with a regular file."
    elif [ -f "$ws_config" ]; then
        mode="$(python3 -I -c 'import os, stat, sys; print(oct(stat.S_IMODE(os.stat(sys.argv[1]).st_mode) & 0o077))' "$ws_config" 2>/dev/null)"
        if [ "$mode" != 0o0 ]; then
            warn "$ws_config is readable by other users; the workspace bridge refuses it until you run: chmod 600 $(printf '%q' "$ws_config")"
        else
            ok "Workspace profiles are read from $ws_config (left unchanged)"
        fi
    else
        info "ccp-workspace reads its profiles from $ws_config, which does not exist yet."
        echo "    The bridge reports an error until it lists at least one profile. After"
        echo "    ccp enroll prints \"Profile: <path>\", create it owner-only (mode 0600):"
        echo "      {\"format\": 1, \"profiles\": {\"work\": \"<that profile path>\"}}"
        echo "    Then restart your MCP host. See docs/workspace-mcp.md."
    fi
}

configure_mcp() {
    local client_bin="$INSTALL_DIR/ccp-client"
    local venv_dir="$HOME/.ccp-mcp/venv"
    local mcp_cmd="$venv_dir/bin/ccp-mcp-server"
    local -a mcp_entry ws_entry
    local ws_cmd="$venv_dir/bin/ccp-workspace-mcp" ws_config=""
    local client_home="${CCP_CLIENT_HOME:-$HOME/.ccp-client}"

    if [ ! -f "$mcp_cmd" ]; then
        warn "MCP bridge not found at $mcp_cmd. Skipping configuration."
        return
    fi

    mcp_entry=(ccp "$mcp_cmd" "CCP_CLIENT_BIN=$client_bin")
    # only include server binary if it's installed (full install mode)
    if [ -f "$INSTALL_DIR/ccp-server" ]; then
        mcp_entry+=("CCP_SERVER_BIN=$INSTALL_DIR/ccp-server")
    fi

    echo ""
    step "Configuring MCP hosts..."

    # Codex: ~/.codex/config.toml
    local codex_config="$HOME/.codex/config.toml"
    if [ -f "$codex_config" ]; then
        configure_codex_mcp "Codex" "$codex_config" "${mcp_entry[@]}"
    fi

    if [ "$WORKSPACE_MCP" = true ]; then
        if [[ "$client_home" != /* ]]; then
            mcp_config_warning "workspace" "CCP_CLIENT_HOME must be an absolute path for the workspace bridge; ccp-workspace was not configured"
        elif [ ! -f "$ws_cmd" ]; then
            mcp_config_warning "workspace" "Workspace bridge not found at $ws_cmd; this MCP release does not include it, so ccp-workspace was not configured"
        else
            ws_config="${client_home%/}/workspace-mcp.json"
            # A host can start in a different directory. The workspace bridge
            # requires an absolute client path even for a relative --install-dir.
            local ws_bin="$client_bin"
            if [[ "$ws_bin" != /* ]]; then ws_bin="$PWD/$ws_bin"; fi
            ws_entry=(ccp-workspace "$ws_cmd" "CCP_WORKSPACE_CONFIG=$ws_config" "CCP_CLIENT_BIN=$ws_bin")
            if [ -f "$codex_config" ]; then
                configure_codex_mcp "Codex workspace" "$codex_config" "${ws_entry[@]}"
            fi
            mcp_entry+=(--entry "${ws_entry[@]}")
        fi
    fi

    local claude_config="$HOME/.claude.json"
    local cursor_config="$HOME/.cursor/mcp.json"
    local cursor_present=false
    if [ -d "$HOME/.cursor" ] || [ -d "$HOME/Library/Application Support/Cursor" ]; then
        cursor_present=true
    fi
    if [ -f "$claude_config" ] || [ "$cursor_present" = true ]; then
        info "Claude Code and Cursor rewrite these files while they run and can drop a new entry. If either is open, quit it, and re-run this installer if an entry is missing afterwards."
    fi

    # Claude: ~/.claude.json
    if [ -f "$claude_config" ]; then
        configure_json_mcp "Claude" "$claude_config" update "${mcp_entry[@]}"
    fi

    # Cursor: ~/.cursor/mcp.json
    if [ "$cursor_present" = true ]; then
        if mkdir -p "$HOME/.cursor"; then
            configure_json_mcp "Cursor" "$cursor_config" create "${mcp_entry[@]}"
        else
            mcp_config_warning "Cursor" "Could not create $HOME/.cursor. Add the \"ccp\" entry under mcpServers in $cursor_config by hand:"
            print_json_mcp_block "${mcp_entry[@]}"
        fi
    fi

    if [ ! -f "$codex_config" ] && [ ! -f "$claude_config" ] && [ ! -d "$HOME/.cursor" ]; then
        warn "No MCP host configs found. Add this to your agent's MCP config:"
        print_json_mcp_block "${mcp_entry[@]}"
    fi
    if [ -n "$ws_config" ]; then check_workspace_profiles "$ws_config"; fi
}

# -- Uninstall ----------------------------------------------------------------

uninstall_removed() {
    ok "Removed $1"
    UNINSTALL_REMOVED=$((UNINSTALL_REMOVED + 1))
}

uninstall_failed() {
    err "$1"
    UNINSTALL_FAILED=$((UNINSTALL_FAILED + 1))
}

# Remove one installer-created regular file. A symlink was made by the user
# (the installer writes through it), so it is kept along with its target.
uninstall_file() {
    local path="$1"
    if [ -L "$path" ]; then
        warn "$path is a symlink and was kept. Remove it, and the file it points to, yourself if CCP installed it."
    elif [ -f "$path" ]; then
        if rm -f -- "$path"; then uninstall_removed "$path"; else uninstall_failed "Could not remove $path"; fi
    elif [ -e "$path" ]; then
        warn "$path is not a regular file and was kept."
    fi
}

# Mirror install_ccp_alias: the alias is ours only as a link to ccp-client.
uninstall_alias() {
    local alias_path="$INSTALL_DIR/ccp"
    if [ -L "$alias_path" ] && [ "$(readlink "$alias_path")" = "ccp-client" ]; then
        if rm -f -- "$alias_path"; then uninstall_removed "$alias_path"; else uninstall_failed "Could not remove $alias_path"; fi
    elif [ -e "$alias_path" ] || [ -L "$alias_path" ]; then
        warn "$alias_path was not created by this installer and was kept."
    fi
}

# Directories that hold user data and must survive uninstall: the client state
# (CCP_CLIENT_HOME or ~/.ccp-client) and the server data locations. Only existing
# ones matter, because a missing directory cannot lose anything.
UNINSTALL_STATE_DIRS=()
UNINSTALL_STATE_UNKNOWN=false

uninstall_collect_state() {
    local candidate resolved
    for candidate in "${CCP_CLIENT_HOME:-$HOME/.ccp-client}" "${CCP_SERVER_DATA_DIR:-}" \
        "${CCP_SERVER_HOME:-sessions}" "data" "$LOCAL_DATA"; do
        if [ -z "$candidate" ] || { [ ! -e "$candidate" ] && [ ! -L "$candidate" ]; }; then continue; fi
        if resolved="$(physical_path "$candidate")" && [ -n "$resolved" ]; then
            UNINSTALL_STATE_DIRS+=("$resolved")
        else
            UNINSTALL_STATE_UNKNOWN=true
        fi
    done
}

# Succeeds when $1 is, or lies inside, the directory $2. Identity is by device and
# inode (-ef) while walking up from $1, so the spelling of either path does not
# matter: letter case on a case-insensitive filesystem, symlinks, or ../.
uninstall_inside_or_equal() {
    local current="$1" parent
    while :; do
        if [ "$current" -ef "$2" ]; then return 0; fi
        parent="$(dirname -- "$current")"
        if [ "$parent" = "$current" ]; then return 1; fi
        current="$parent"
    done
}

# Succeeds, after warning, when removing $1 could delete user data: a CCP data
# location is inside it, or it is inside one.
uninstall_holds_state() {
    local path="$1" resolved state
    if ! resolved="$(physical_path "$path")" || [ -z "$resolved" ] || [ "$UNINSTALL_STATE_UNKNOWN" = true ]; then
        warn "$path was kept because CCP data locations could not be resolved."
        return 0
    fi
    for state in ${UNINSTALL_STATE_DIRS[@]+"${UNINSTALL_STATE_DIRS[@]}"}; do
        if uninstall_inside_or_equal "$state" "$resolved" || uninstall_inside_or_equal "$resolved" "$state"; then
            warn "$path was kept because it holds, or sits inside, $state, which is CCP data. Move that data elsewhere, then re-run."
            return 0
        fi
    done
    return 1
}

# Print the top-level entries of $1 that a CCP-made virtual environment does not
# hold, and fail if the directory cannot be listed. Names and types both count:
# bin, lib, include and share must be real directories, lib64 a directory or the
# standard link to lib, and pyvenv.cfg, .gitignore (added by newer Pythons) and
# the installer marker regular files. A symlink or an entry of the wrong type is
# unexpected.
uninstall_unexpected_venv_entries() {
    local venv="$1" found target
    found="$(find "$venv" -mindepth 1 -maxdepth 1 \
        ! \( -type d \( -name bin -o -name lib -o -name lib64 -o -name include -o -name share \) \) \
        ! \( -type f \( -name pyvenv.cfg -o -name .gitignore -o -name "$MCP_VENV_MARKER" \) \) \
        ! \( -type l -name lib64 \) -print 2>/dev/null)" || return 1
    if [ -L "$venv/lib64" ]; then
        target="$(readlink "$venv/lib64")" || return 1
        if [ "$target" != "lib" ]; then found="${found:+$found$'\n'}$venv/lib64"; fi
    fi
    printf '%s' "$found" | tr '\n' ' '
}

# Remove only the virtual environment install_mcp_bridge creates in ~/.ccp-mcp.
# It must carry the installer's marker (an existing venv the installer merely
# reused never gets one), have a pyvenv.cfg, hold only standard venv entries,
# and contain none of your client or server data. Anything else is kept for
# manual review. ~/.ccp-mcp/src is never removed: a release install does not
# create it, and it may be your own checkout or hold server data. The directory
# itself goes only if nothing else is left in it.
uninstall_mcp_bridge() {
    local mcp_home="$HOME/.ccp-mcp" venv src remaining reason quoted
    venv="$mcp_home/venv"
    src="$mcp_home/src"
    if [ -L "$mcp_home" ]; then
        warn "$mcp_home is a symlink and was kept."
        return
    fi
    if [ ! -e "$mcp_home" ]; then return; fi
    if [ ! -d "$mcp_home" ]; then
        warn "$mcp_home is not a directory and was kept."
        return
    fi
    if [ -L "$venv" ]; then
        warn "$venv is a symlink and was kept."
    elif [ -d "$venv" ]; then
        reason=""
        if [ ! -f "$venv/pyvenv.cfg" ]; then
            reason="it has no pyvenv.cfg"
        elif [ ! -f "$venv/$MCP_VENV_MARKER" ] || [ -L "$venv/$MCP_VENV_MARKER" ]; then
            reason="it has no $MCP_VENV_MARKER marker, so it was not created by this installer (or it was reused from before)"
        else
            if ! remaining="$(uninstall_unexpected_venv_entries "$venv")"; then
                reason="its contents could not be listed"
            elif [ -n "$remaining" ]; then
                reason="it holds entries a CCP environment does not: $remaining"
            fi
        fi
        if [ -n "$reason" ]; then
            printf -v quoted '%q' "$venv"
            warn "$venv was kept because CCP could not prove it created it: $reason. Review it, and if it is only a CCP environment, remove it yourself:"
            printf '    %brm -rf %s%b\n' "$DIM" "$quoted" "$RESET"
        elif ! uninstall_holds_state "$venv"; then
            if rm -rf -- "$venv"; then uninstall_removed "$venv"; else uninstall_failed "Could not remove $venv"; fi
        fi
    elif [ -e "$venv" ]; then
        warn "$venv is not a directory and was kept."
    fi
    if [ -L "$src" ] || [ -e "$src" ]; then
        warn "$src was kept. A release install does not create it, and it may be your own checkout or hold server data. Delete it yourself if CCP made it and you no longer need it."
    fi
    if ! remaining="$(find "$mcp_home" -mindepth 1 -maxdepth 1 -exec basename {} \; 2>/dev/null | tr '\n' ' ')"; then
        warn "$mcp_home could not be listed and was kept."
    elif [ -z "$remaining" ]; then
        if rmdir -- "$mcp_home"; then uninstall_removed "$mcp_home"; else uninstall_failed "Could not remove $mcp_home"; fi
    else
        warn "$mcp_home was kept because it holds files CCP did not create: $remaining"
    fi
}

# Drop mcpServers.NAME (ccp by default, or ccp-workspace) from a Claude or
# Cursor JSON config, but only when its command is this installer's bridge
# (ccp-mcp-server, or the given entry point in the same environment). The
# file is rewritten through a temporary file in the same directory and an
# atomic rename.
uninstall_json_host() {
    local label="$1" config="$2" name="${3:-ccp}" bridge="$HOME/.ccp-mcp/venv/bin/${4:-ccp-mcp-server}" status mode=edit
    if [ ! -e "$config" ] && [ ! -L "$config" ]; then return; fi
    # A symlink anywhere on the path is managed elsewhere; never rewrite through it.
    if home_path_has_symlink "$config"; then
        mode=check
    elif [ ! -f "$config" ]; then
        # Reported once, by the call for the native entry.
        if [ "$name" = ccp ]; then
            uninstall_failed "$config is not a regular file and was left unchanged. Remove the \"ccp\" and \"ccp-workspace\" entries under mcpServers by hand if present."
        fi
        return
    fi
    if ! command -v python3 &>/dev/null; then
        if grep -q "\"$name\"" "$config" 2>/dev/null; then
            warn "python3 was not found, so $config was not edited. Remove the \"$name\" entry under mcpServers by hand."
        fi
        return
    fi
    status="$(python3 -I - "$config" "$bridge" "$mode" "$name" <<'PY'
import json, os, sys, tempfile
path, bridge, mode, name = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
try:
    with open(path, encoding="utf-8") as handle:
        raw = handle.read()
except OSError:
    print("ioerror")
    sys.exit(0)
try:
    cfg = json.loads(raw)
except ValueError:
    print("invalid")
    sys.exit(0)
servers = cfg.get("mcpServers") if isinstance(cfg, dict) else None
if not isinstance(servers, dict) or name not in servers:
    print("absent")
    sys.exit(0)
entry = servers[name]
if not isinstance(entry, dict) or entry.get("command") != bridge:
    print("foreign")
    sys.exit(0)
if mode != "edit":
    print("manual")
    sys.exit(0)
del servers[name]
text = json.dumps(cfg, indent=2, ensure_ascii=False)
if raw.endswith("\n"):
    text += "\n"
temp = ""
try:
    fd, temp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=os.path.basename(path) + ".ccp-")
    with os.fdopen(fd, "w", encoding="utf-8") as handle:
        handle.write(text)
        handle.flush()
        os.fsync(handle.fileno())
    os.chmod(temp, os.stat(path).st_mode & 0o7777)
    os.replace(temp, path)
except OSError:
    if temp:
        try:
            os.unlink(temp)
        except OSError:
            pass
    print("ioerror")
    sys.exit(0)
print("removed")
PY
    )" || status="ioerror"
    case "$status" in
        removed) uninstall_removed "the $name entry from $label config $config" ;;
        absent) ;;
        foreign) warn "The $name entry in $config does not point at $bridge and was kept." ;;
        manual) warn "$config is, or sits under, a symlink, so it was not edited. Remove the \"$name\" entry under mcpServers by hand." ;;
        invalid) warn "$config is not valid JSON and was left unchanged. Remove the \"$name\" entry under mcpServers by hand if present." ;;
        ioerror) if [ "$mode" = check ]; then
                warn "$config could not be read, and it is, or sits under, a symlink, so it was not edited. Remove the \"$name\" entry under mcpServers by hand if present."
            else
                uninstall_failed "Could not read or update $config; it was left unchanged. Fix the problem and re-run, or remove the \"$name\" entry under mcpServers by hand."
            fi ;;
        *) uninstall_failed "Could not read or update $config; it was left unchanged. Fix the problem and re-run, or remove the \"$name\" entry under mcpServers by hand." ;;
    esac
}

# The Codex config is TOML; this installer never rewrites it.
uninstall_codex_notice() {
    local codex_config="$HOME/.codex/config.toml"
    if [ -f "$codex_config" ] && grep -q "mcp_servers.ccp" "$codex_config" 2>/dev/null; then
        warn "Codex: $codex_config still has a CCP entry. Remove the [mcp_servers.ccp] table, and the [mcp_servers.ccp.env] table under it, by hand. This installer does not edit TOML."
        if grep -q "mcp_servers.ccp-workspace" "$codex_config" 2>/dev/null; then
            warn "Codex: also remove the [mcp_servers.ccp-workspace] and [mcp_servers.ccp-workspace.env] tables by hand."
        fi
    fi
}

uninstall_data_notice() {
    local client_home="${CCP_CLIENT_HOME:-$HOME/.ccp-client}" quoted
    printf -v quoted '%q' "$client_home"
    echo ""
    info "Not removed. These hold your enrollments, keys and server data:"
    echo "  Client state (enrollment profiles, certificates, keys, workspaces):"
    printf '    %s\n' "$client_home"
    printf '    %brm -rf %s%b\n' "$DIM" "$quoted" "$RESET"
    printf '  Local web server data (--local): %s\n' "$LOCAL_DATA"
    echo "  Native server data (database, CA and server keys): ccp-server uses"
    echo "  sessions/<session-slug> under the directory it was started from."
    echo "  CCP_SERVER_HOME replaces sessions, and CCP_SERVER_DATA_DIR overrides both."
    echo "  An existing ./data (older versions) or matching session directory is reused."
    if [ -n "${CCP_SERVER_DATA_DIR:-}" ]; then printf '    CCP_SERVER_DATA_DIR=%s\n' "$CCP_SERVER_DATA_DIR"; fi
    if [ -n "${CCP_SERVER_HOME:-}" ]; then printf '    CCP_SERVER_HOME=%s\n' "$CCP_SERVER_HOME"; fi
    echo "  Docker server (started by --docker): container ccp-server, volume ccp-server-data."
    echo -e "    ${DIM}docker stop ccp-server && docker rm ccp-server${RESET}"
    echo -e "    ${DIM}docker volume rm ccp-server-data${RESET}  (deletes the server database and keys)"
}

uninstall_ccp() {
    step "Uninstalling CCP from ${BOLD}$INSTALL_DIR${RESET}"
    uninstall_collect_state
    uninstall_file "$INSTALL_DIR/ccp-client"
    uninstall_file "$INSTALL_DIR/ccp-server"
    uninstall_file "$INSTALL_DIR/ccp-nightly.json"
    uninstall_alias
    uninstall_json_host "Claude" "$HOME/.claude.json"
    uninstall_json_host "Claude" "$HOME/.claude.json" ccp-workspace ccp-workspace-mcp
    uninstall_json_host "Cursor" "$HOME/.cursor/mcp.json"
    uninstall_json_host "Cursor" "$HOME/.cursor/mcp.json" ccp-workspace ccp-workspace-mcp
    uninstall_codex_notice
    uninstall_mcp_bridge
    echo ""
    if [ "$UNINSTALL_FAILED" -gt 0 ]; then
        err "Uninstall finished with errors; see above. Re-run it after fixing them."
    elif [ "$UNINSTALL_REMOVED" -eq 0 ]; then
        ok "Nothing left to remove."
    else
        ok "CCP uninstalled."
    fi
    uninstall_data_notice
    [ "$UNINSTALL_FAILED" -eq 0 ]
}

# The script itself may be arriving on stdin through curl. Read answers only
# from the controlling terminal. A repeat install must not launch by accident.
choose_install() {
    local answer default=server
    if [ -e "$INSTALL_DIR/ccp-server" ] || [ -e "$INSTALL_DIR/ccp-client" ] || [ -e "$LOCAL_DATA" ]; then
        default=update
    fi
    step "What would you like to set up?"
    printf '  %s1  Server%s    Host a workspace here. Includes the client.\n' "$BOLD" "$RESET"
    printf '  %s2  Client%s    Join a workspace. Sets up MCP for coding agents.\n\n' "$BOLD" "$RESET"
    if [ "$DRY_RUN" = false ]; then
        info "p  Preview only    q  Cancel"
    else
        info "Preview only. No changes will be made."
    fi
    while true; do
        if [ "$default" = update ]; then
            printf '  Choose 1 or 2, or press Enter to update both binaries only: '
        else
            printf '  Choose 1 or 2 [1]: '
        fi
        if ! IFS= read -r answer; then
            printf '\n'
            err "No choice received. Run again with --server or --client."
            return 1
        fi
        case "$answer" in
            "") [ "$default" = server ] && START_LOCAL=true; return 0 ;;
            1|[Ss]|[Ss][Ee][Rr][Vv][Ee][Rr]|[Yy]|[Yy][Ee][Ss]) START_LOCAL=true; return 0 ;;
            2|[Cc]|[Cc][Ll][Ii][Ee][Nn][Tt]) MODE=client; WORKSPACE_MCP=true; return 0 ;;
            [Nn]|[Nn][Oo])
                # Compatibility with the old startup prompt's install-only path.
                printf '  Install the MCP bridge for Claude/Cursor/Codex? [y/N] '
                IFS= read -r answer || return 1
                case "$answer" in [Yy]|[Yy][Ee][Ss]) INSTALL_MCP=true ;; esac
                return 0 ;;
            [Pp]) DRY_RUN=true; info "Preview only. Choose what to preview." ;;
            [Qq]|[Qq][Uu][Ii][Tt]) info "Cancelled."; exit 0 ;;
            *) warn "Enter 1 for Server, 2 for Client, or q to cancel." ;;
        esac
    done
}

validate_local_setup() {
    local path platform
    if ! platform="$(detect_platform)"; then err "$platform"; return 1; fi
    if [[ "$HOME" != /* ]]; then
        err "Local server setup requires an absolute HOME directory."
        return 1
    fi
    for path in "$HOME/.ccp-server" "$LOCAL_DATA"; do
        if [ -L "$path" ] || { [ -e "$path" ] && { [ ! -d "$path" ] || [ ! -O "$path" ]; }; }; then
            err "Local setup needs an owned directory without symlinks at $path."
            return 1
        fi
    done
}

start_local_setup() {
    local server
    server="$(physical_path "$INSTALL_DIR/ccp-server")" || return 1
    local args=("$server" up --data-dir "$LOCAL_DATA")
    if [ "$LOCAL_PORT" != 8443 ]; then
        args+=(--https-listen "127.0.0.1:$LOCAL_PORT" --mtls-listen "127.0.0.1:$((LOCAL_PORT + 1))")
        warn "Default ports are busy. Using local ports $LOCAL_PORT and $((LOCAL_PORT + 1))."
    fi
    if [ "$OPEN_PANEL" = true ]; then args+=(--open); fi
    installed
    info "Keep this terminal open. Press Ctrl+C to stop."
    info "Restart with"
    printf '   '
    printf ' %q' "${args[@]}"
    printf '\n\n'
    printf '%s%s  Next   Open the private link below in your browser.%s\n' "$CYAN" "$BOLD" "$RESET"
    info "Check the certificate fingerprint. Save both keys during setup."
    printf '\n'
    # exec preserves Ctrl+C and the server's exit status, but skips the EXIT trap.
    cleanup_release
    trap - EXIT
    umask 077
    exec "${args[@]}"
}

# A preview must use the same image as a real run without contacting Docker.
docker_image() {
    if [ "$FROM_SOURCE" = true ]; then
        printf '%s\n' cephalopod-coordination-protocol-server:local
    elif [ "$CHANNEL" = nightly ]; then
        printf 'ghcr.io/%s:%s\n' "$REPO" "${RELEASE_VERSION:-nightly}"
    else
        printf 'ghcr.io/%s:latest\n' "$REPO"
    fi
}

preview_install() {
    local platform components=ccp-client
    step "Dry run"
    if [ "$UNINSTALL" = true ]; then
        info "Check $INSTALL_DIR for CCP binaries, alias and nightly metadata."
        info "Remove eligible binaries, managed MCP files and matching host entries."
        info "Keep profiles, server data, Docker volumes and Codex configuration."
        return
    fi
    if [ "$FROM_SOURCE" = true ]; then
        if [ -f "$REPO_ROOT/Cargo.toml" ] && { [ "$MODE" != docker ] || [ -f "$REPO_ROOT/Dockerfile" ]; }; then
            info "Source     Local checkout at $REPO_ROOT"
        else
            info "Source     Clone https://github.com/${REPO}.git"
        fi
    fi
    if [ "$MODE" = docker ]; then
        info "Image      $(docker_image)"
        info "Start      ccp-server container with volume ccp-server-data"
        return
    fi
    if [ "$FROM_SOURCE" = false ]; then
        platform="$(detect_platform)" || { err "$platform"; return 1; }
        info "Release    GitHub Releases, ${RELEASE_VERSION:-latest $CHANNEL} ($platform)"
        info "Verify     SHA-256 checksums before installing"
    fi
    if [ "$MODE" = both ]; then components="ccp-server and ccp-client"; fi
    info "Install    $components"
    info "Directory  $INSTALL_DIR"
    if [ "$WORKSPACE_MCP" = true ]; then
        info "MCP        Register native and workspace bridges for detected hosts"
    elif [ "$INSTALL_MCP" = true ]; then
        info "MCP        Register the native bridge for detected hosts"
    else
        info "MCP        Leave host settings unchanged"
    fi
    if [ "$START_LOCAL" = true ]; then
        info "Start      Local server in this terminal"
        info "Data       $LOCAL_DATA"
    else
        info "Start      No server"
    fi
}

# ── Main ─────────────────────────────────────────────────────────────────────

banner

# Select the action before allowing any writes, downloads or startup.
INSTALL_MCP=false
if [ "$UNINSTALL" = false ] && [ "$NON_INTERACTIVE" = false ] &&
    [ -z "$ROLE_FLAG" ] && [ "$WORKSPACE_MCP" = false ] &&
    [[ "$INSTALL_ONLY_OPTIONS" != *" --session"* ]] && [ -t 1 ] && (: </dev/tty) 2>/dev/null; then
    choose_install </dev/tty || exit 1
fi
if [ "$START_LOCAL" = true ]; then
    validate_local_setup || exit 1
fi
if [ "$MODE" = client ] || [ "$WORKSPACE_MCP" = true ]; then
    INSTALL_MCP=true
fi
if [ "$DRY_RUN" = true ]; then
    preview_install || exit 1
    printf '\n%s%s  No downloads or changes made.%s\n' "$BOLD" "$CYAN" "$RESET"
    exit 0
fi

if [ "$UNINSTALL" = true ]; then
    uninstall_ccp
    exit $?
fi

# ── Docker mode ──────────────────────────────────────────────────────────────

if [ "$MODE" = "docker" ]; then
    if ! command -v docker &>/dev/null; then
        err "Docker is not installed."
        info "Get it at ${BOLD}https://docs.docker.com/get-docker/${RESET}"
        exit 1
    fi

    if ! docker info >/dev/null 2>&1; then
        err "Docker is not running or the current user cannot access it."
        exit 1
    fi

    image="$(docker_image)"
    if [ "$FROM_SOURCE" = false ]; then
        step "Pulling CCP server image..."
        if ! docker pull "$image"; then
            err "Image pull failed. Check the registry, network, or platform error above."
            info "To build from source explicitly, run:"
            printf '  curl -fsSL %s/install.sh | bash -s -- --docker --from-source --session %q\n' "$REPO_RAW" "$SESSION_NAME"
            exit 1
        fi
    fi

    if [ "$FROM_SOURCE" = true ]; then
        build_dir="$REPO_ROOT"
        temporary_build=false
        if [ ! -f "$build_dir/Dockerfile" ] || [ ! -f "$build_dir/Cargo.toml" ]; then
            if ! command -v git &>/dev/null; then
                err "Git is required to build outside a checkout. Install Git or run from the repo root."
                exit 1
            fi
            build_dir="$(mktemp -d)" || exit 1
            temporary_build=true
            if ! git clone --depth 1 "https://github.com/${REPO}.git" "$build_dir"; then
                rm -rf "$build_dir"
                err "Could not download the source."
                exit 1
            fi
        fi
        step "Building CCP server image..."
        if ! docker build -t "$image" "$build_dir"; then
            if [ "$temporary_build" = true ]; then rm -rf "$build_dir"; fi
            err "Container build failed."
            exit 1
        fi
        if [ "$temporary_build" = true ]; then rm -rf "$build_dir"; fi
    fi

    step "Starting CCP server ${BOLD}(session: $SESSION_NAME)${RESET}"
    if ! docker run -d --name ccp-server --restart unless-stopped \
        -e "CCP_SESSION_NAME=$SESSION_NAME" \
        -e "CCP_AUTH_PORT=${CCP_AUTH_PORT:-1337}" \
        -e "CCP_MTLS_PORT=${CCP_MTLS_PORT:-1338}" \
        -e "CCP_ADVERTISE_HOST=${CCP_ADVERTISE_HOST:-127.0.0.1}" \
        -p "${CCP_PUBLISH_HOST:-127.0.0.1}:${CCP_AUTH_PORT:-1337}:${CCP_AUTH_PORT:-1337}" \
        -p "${CCP_PUBLISH_HOST:-127.0.0.1}:${CCP_MTLS_PORT:-1338}:${CCP_MTLS_PORT:-1338}" \
        -v ccp-server-data:/var/lib/ccp/server "$image"; then
        err "Container startup failed. Check Docker's error above; stop and remove an existing ccp-server container before retrying."
        exit 1
    fi

    echo ""
    ok "Server container started."
    echo ""
    info "Check logs for enrollment tokens:"
    echo -e "  ${DIM}docker logs -f ccp-server${RESET}"
    echo ""
    info "Issue tokens:"
    echo -e "  ${DIM}docker exec ccp-server server issue-token \"$SESSION_NAME\" read${RESET}"
    echo -e "  ${DIM}docker exec ccp-server server issue-token \"$SESSION_NAME\" read_write${RESET}"
    echo ""
    info "Stop and remove the container (the data volume is retained):"
    echo -e "  ${DIM}docker stop ccp-server && docker rm ccp-server${RESET}"
    exit 0
fi

# ── Binary install ───────────────────────────────────────────────────────────

if [ "$MODE" = client ]; then
    step "Installing the CCP client"
else
    step "Installing the CCP server and client"
fi
mkdir -p "$INSTALL_DIR" || exit 1

# Validate every destination before publishing the first component, for all
# channels and source builds. Publication rechecks each resolved destination.
resolve_destination "$INSTALL_DIR/ccp-client" >/dev/null || exit 1
if [ "$MODE" = "both" ]; then
    resolve_destination "$INSTALL_DIR/ccp-server" >/dev/null || exit 1
fi
resolve_destination "$INSTALL_DIR/ccp-nightly.json" >/dev/null || exit 1

if [ "$FROM_SOURCE" = true ]; then
    build_from_source || exit 1
elif [ "$CHANNEL" = "nightly" ]; then
    install_nightly_binaries || exit 1
else
    prepare_stable_release || exit 1
    if [ "$MODE" = "client" ]; then
        download_binary "ccp-client" "$INSTALL_DIR/ccp-client" || exit 1
    else
        download_binary "ccp-server" "$INSTALL_DIR/ccp-server" || exit 1
        download_binary "ccp-client" "$INSTALL_DIR/ccp-client" || exit 1
    fi
fi

if [ "$CHANNEL" != "nightly" ]; then
    rm -f "$INSTALL_DIR/ccp-nightly.json" || exit 1
fi

echo ""
if [ "$MODE" = "client" ]; then
    ok "Installed ${BOLD}ccp-client${RESET}${GREEN} -> $INSTALL_DIR/ccp-client${RESET}"
else
    ok "Installed ${BOLD}ccp-server${RESET}${GREEN} -> $INSTALL_DIR/ccp-server${RESET}"
    ok "Installed ${BOLD}ccp-client${RESET}${GREEN} -> $INSTALL_DIR/ccp-client${RESET}"
fi

# The alias always executes the same installed client and follows its updates.
install_ccp_alias

if [ "$START_LOCAL" = true ]; then
    start_local_setup || exit 1
fi

# ── MCP bridge ───────────────────────────────────────────────────────────────

if [ "$INSTALL_MCP" = true ]; then
    install_mcp_bridge || exit 1
    configure_mcp
elif [ "$MODE" = "both" ]; then
    info "MCP bridge skipped. Run with ${DIM}--client${RESET} later to set up MCP."
fi

ensure_path

installed
if [ "$MODE" = both ]; then
    info "Start your local workspace with"
    printf '    %q up --data-dir %q\n' "$INSTALL_DIR/ccp-server" "$LOCAL_DATA"
    info "For an existing server, reuse its original data directory."
fi
step "Next steps"
info "Enroll in a workspace with an enrollment link:"
printf '    %q enroll\n' "$INSTALL_DIR/ccp-client"
info "Paste your private enrollment link at the hidden prompt."
# Retain the machine-readable final line for scripts.
if [ ! -t 1 ]; then
    if [ -n "$MCP_CONFIG_WARNINGS" ]; then
        printf 'Done, with warnings: %s; see above.\n' "$MCP_CONFIG_WARNINGS"
    else
        printf 'Done.\n'
    fi
fi
