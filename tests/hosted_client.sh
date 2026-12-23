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
        printf '%s\n' '#!/bin/sh' '[ "$*" = "remote-sessions --help" ]' "# $os-$arch" > "$tmp/ccp-client-$os-$arch"
    done
done
cat > "$tmp/tools/curl" <<'CURL'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://ccp.spl.team/downloads/*) file="$SITE/${1#https://ccp.spl.team/}" ;;
        -o) cp "$file" "$2"; exit ;;
    esac
    shift
done
exit 1
CURL
printf '%s\n' '#!/bin/sh' 'case "$1" in -s) echo "$OS" ;; -m) echo "$ARCH" ;; esac' > "$tmp/tools/uname"
chmod +x "$tmp/tools/"*
scripts/package-hosted-client.sh check "$tmp" "$SITE"
dest="$HOME/.local/bin/ccp-client"
for spec in Darwin:arm64:darwin-aarch64 Darwin:x86_64:darwin-x86_64 Linux:aarch64:linux-aarch64 Linux:x86_64:linux-x86_64; do
    tail=${spec#*:}
    export OS=${spec%%:*} ARCH=${tail%%:*}
    sh "$SITE/setup-client.sh"
    cmp "$dest" "$tmp/ccp-client-${spec##*:}"
done
sh "$SITE/setup-client.sh"
test "$(find "$HOME" -name '.ccp-backup.*' | wc -l)" -eq 3
echo broken > "$SITE/downloads/check/ccp-client-linux-x86_64"
if sh "$SITE/setup-client.sh"; then exit 1; fi
cmp "$dest" "$tmp/ccp-client-linux-x86_64"
mv "$dest" "$tmp/preserved"
ln -s "$tmp/preserved" "$dest"
if sh "$SITE/setup-client.sh"; then exit 1; fi
test -L "$dest"
cmp "$dest" "$tmp/ccp-client-linux-x86_64"
