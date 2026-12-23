#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
# Usage: scripts/package-hosted-client.sh BUILD_ID BINARY_DIR NEW_OUTPUT_DIR
set -eu
release=${1:?supply a unique build ID}
src=${2:?supply a directory containing the six release clients}
out=${3:?supply a new output directory}
case "$release" in
    *[!A-Za-z0-9_-]*) echo "Invalid build ID" >&2; exit 1 ;;
esac
mkdir "$out"
dir="$out/downloads/$release"
mkdir -p "$dir"
digest() {
    file="ccp-client-$1"
    if [ ! -f "$src/$file" ] || [ ! -s "$src/$file" ]; then
        echo "Missing or empty release client: $file" >&2
        exit 1
    fi
    cp "$src/$file" "$dir/$file"
    if command -v sha256sum >/dev/null 2>&1; then
        checksum=$(sha256sum < "$dir/$file")
    else
        checksum=$(shasum -a 256 < "$dir/$file")
    fi
    digest_hex=${checksum%% *}
    case "$digest_hex" in
        *[!0-9a-f]*) echo "Invalid checksum for $file" >&2; exit 1 ;;
    esac
    test "${#digest_hex}" -eq 64
    printf '%s  %s\n' "$digest_hex" "$file" >> "$dir/SHA256SUMS"
}
digest darwin-aarch64
darwin_arm=$digest_hex
digest darwin-x86_64
darwin_x64=$digest_hex
digest linux-aarch64
linux_arm=$digest_hex
digest linux-x86_64
linux_x64=$digest_hex
digest windows-aarch64.exe
windows_arm=$digest_hex
digest windows-x86_64.exe
windows_x64=$digest_hex
sed -e "s/@RELEASE@/$release/g" \
    -e "s/@DARWIN_ARM@/$darwin_arm/g" -e "s/@DARWIN_X64@/$darwin_x64/g" \
    -e "s/@LINUX_ARM@/$linux_arm/g" -e "s/@LINUX_X64@/$linux_x64/g" \
    -e "s/@WINDOWS_ARM@/$windows_arm/g" -e "s/@WINDOWS_X64@/$windows_x64/g" \
    "$(dirname "$0")/setup-client.sh.in" > "$out/setup-client.sh"
sed -e "s/@RELEASE@/$release/g" \
    -e "s/@WINDOWS_ARM@/$windows_arm/g" -e "s/@WINDOWS_X64@/$windows_x64/g" \
    "$(dirname "$0")/setup-client.ps1.in" > "$out/setup-client.ps1"
sh -n "$out/setup-client.sh"
chmod 644 "$out/setup-client.sh" "$out/setup-client.ps1" "$dir"/*
chmod 755 "$dir" "$out/downloads" "$out"
