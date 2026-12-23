#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
# Offline installer checks with a fake download transport and native client.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp/home" PATH="$tmp/tools:$PATH" SITE="$tmp/public"
mkdir "$tmp/tools"
for os in darwin linux; do
    for arch in aarch64 x86_64; do
        printf '%s\n' '#!/bin/sh' '[ "$*" = "remote-sessions --help" ] && echo --profile' "# $os-$arch" > "$tmp/ccp-client-$os-$arch"
    done
done
for arch in aarch64 x86_64; do
    printf '%s\n' '#!/bin/sh' '[ "$*" = "remote-sessions --help" ] && echo --profile' "# windows-$arch" > "$tmp/ccp-client-windows-$arch.exe"
done
cat > "$tmp/tools/curl" <<'CURL'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://ccp.spl.team/downloads/*) file="$SITE/${1#https://ccp.spl.team/}" ;;
        -o) echo download >> "$HOME/downloads"; cp "$file" "$2"; exit ;;
    esac
    shift
done
exit 1
CURL
cat > "$tmp/tools/uname" <<'UNAME'
#!/bin/sh
case "$1" in -s) echo "$OS" ;; -m) echo "$ARCH" ;; esac
UNAME
chmod +x "$tmp/tools/"*
chmod 700 "$tmp"/ccp-client-*
(umask 077; scripts/package-hosted-client.sh check "$tmp" "$SITE")
# The public tree must be readable by the separate web server user.
test -z "$(find "$SITE" -type d ! -perm 755 -print)"
test -z "$(find "$SITE" -type f ! -perm 644 -print)"
dest="$HOME/.local/bin/ccp-client"
for spec in Darwin:arm64:darwin-aarch64 Darwin:x86_64:darwin-x86_64 Linux:aarch64:linux-aarch64 Linux:x86_64:linux-x86_64; do
    tail=${spec#*:}
    export OS="${spec%%:*}" ARCH="${tail%%:*}"
    sh "$SITE/setup-client.sh"
    cmp "$dest" "$tmp/ccp-client-${spec##*:}"
done
sh "$SITE/setup-client.sh"
test "$(find "$HOME" -name '.ccp-backup.*' | wc -l)" -eq 3
test "$(wc -l < "$HOME/downloads")" -eq 4
# Git Bash can run as an x64 process on ARM64 Windows.
(
    unset PROCESSOR_ARCHITEW6432
    export OS=MINGW64_NT-10.0 ARCH=x86_64 PROCESSOR_ARCHITECTURE=AMD64
    sh "$SITE/setup-client.sh"
    cmp "$dest.exe" "$tmp/ccp-client-windows-x86_64.exe"
    export PROCESSOR_ARCHITEW6432=ARM64
    sh "$SITE/setup-client.sh"
    cmp "$dest.exe" "$tmp/ccp-client-windows-aarch64.exe"
    sh "$SITE/setup-client.sh"
    test "$(wc -l < "$HOME/downloads")" -eq 6
    for arch in aarch64 x86_64; do
        hash=$(awk -v name="ccp-client-windows-$arch.exe" '$2==name {print $1}' "$SITE/downloads/check/SHA256SUMS")
        test -n "$hash"
        grep -Fq "$hash" "$SITE/setup-client.ps1"
    done
    test "$(wc -l < "$SITE/downloads/check/SHA256SUMS")" -eq 6
)
cp "$tmp/ccp-client-darwin-aarch64" "$dest"
echo broken > "$SITE/downloads/check/ccp-client-linux-x86_64"
if sh "$SITE/setup-client.sh"; then exit 1; fi
cmp "$dest" "$tmp/ccp-client-darwin-aarch64"
mv "$dest" "$tmp/preserved"
ln -s "$tmp/preserved" "$dest"
if sh "$SITE/setup-client.sh"; then exit 1; fi
test -L "$dest"
cmp "$dest" "$tmp/ccp-client-darwin-aarch64"
for shell in sh bash; do
    : > "$tmp/ccp-client-linux-x86_64"
    if "$shell" scripts/package-hosted-client.sh check "$tmp" "$tmp/empty-$shell"; then exit 1; fi
    mv "$tmp/ccp-client-linux-x86_64" "$tmp/empty-file"
    if "$shell" scripts/package-hosted-client.sh check "$tmp" "$tmp/missing-$shell"; then exit 1; fi
done
printf '#!/bin/sh\nexit 0\n' > "$tmp/ccp-client-linux-x86_64"
SITE="$tmp/noop"
scripts/package-hosted-client.sh check "$tmp" "$SITE"
mv "$dest" "$tmp/old-link"
cp "$tmp/preserved" "$dest"
if sh "$SITE/setup-client.sh"; then exit 1; fi
cmp "$dest" "$tmp/preserved"
mv "$tmp/ccp-client-windows-x86_64.exe" "$tmp/removed-exe"
if scripts/package-hosted-client.sh check "$tmp" "$tmp/no-win"; then exit 1; fi
