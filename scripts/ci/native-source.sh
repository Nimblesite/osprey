#!/usr/bin/env bash
# Lays @osprey/native (src/osprey/packages/native) from a pinned Nimblesite/osprey-native commit,
# verified by the SHA-256 of its source archive [REPO-SPLIT]. The release builds the VSIX's
# workbench.wasm from these sources, so it reads a reviewed commit, never Native's main
# (scripts/ci/downstream.sh, CI tests only). To bump: set commit, run, and pin the digest it prints.
# Usage: scripts/ci/native-source.sh
set -euo pipefail
root=$(git rev-parse --show-toplevel)
commit=f49e259c9bd835bbfb5ab22bd02260d8f70b5556
sha=cd2beb320d522dfcec1b0ee42f1d137e4a2d0a268b9336a14d4f1ce1730f1aee
package=src/osprey/packages/native
if [ -n "$(git -C "$root" ls-files -- "$package")" ]; then
    echo "native-source: $package is tracked here; Nimblesite/osprey-native owns it" >&2
    exit 1
fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/native-source.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
curl -fsSL --retry 3 -o "$scratch/source.tar.gz" "https://codeload.github.com/Nimblesite/osprey-native/tar.gz/$commit"
if command -v shasum >/dev/null 2>&1; then actual=$(shasum -a 256 "$scratch/source.tar.gz" | cut -d' ' -f1)
else actual=$(sha256sum "$scratch/source.tar.gz" | cut -d' ' -f1)
fi
[ "$actual" = "$sha" ] || { echo "native-source: archive has SHA-256 $actual, expected $sha" >&2; exit 1; }
tar -xzf "$scratch/source.tar.gz" -C "$scratch" "osprey-native-$commit/$package"
rm -rf "${root:?}/$package"
mkdir -p "$(dirname "$root/$package")"
mv "$scratch/osprey-native-$commit/$package" "$root/$package"
echo "native-source: $package at osprey-native $commit"
