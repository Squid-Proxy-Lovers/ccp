#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
# Usage: scripts/package-hosted-client.sh BUILD_ID BINARY_DIR NEW_OUTPUT_DIR
set -eu
release=${1:?supply a unique build ID}
src=${2:?supply a directory containing the four release clients}
out=${3:?supply a new output directory}
case "$release" in
    *[!A-Za-z0-9_-]*) echo "Invalid build ID" >&2; exit 1 ;;
esac
mkdir "$out"
dir="$out/downloads/$release"
mkdir -p "$dir"
digest() {
    file="ccp-client-$1"
    cp "$src/$file" "$dir/$file"
    if command -v sha256sum >/dev/null 2>&1; then
        checksum=$(sha256sum < "$dir/$file")
    else
        checksum=$(shasum -a 256 < "$dir/$file")
    fi
    printf '%s  %s\n' "${checksum%% *}" "$file" >> "$dir/SHA256SUMS"
    printf '%s' "${checksum%% *}"
}
darwin_arm=$(digest darwin-aarch64)
darwin_x64=$(digest darwin-x86_64)
linux_arm=$(digest linux-aarch64)
linux_x64=$(digest linux-x86_64)
sed -e "s/@RELEASE@/$release/g" \
    -e "s/@DARWIN_ARM@/$darwin_arm/g" -e "s/@DARWIN_X64@/$darwin_x64/g" \
    -e "s/@LINUX_ARM@/$linux_arm/g" -e "s/@LINUX_X64@/$linux_x64/g" \
    "$(dirname "$0")/setup-client.sh.in" > "$out/setup-client.sh"
sh -n "$out/setup-client.sh"
