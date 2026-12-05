#!/usr/bin/env bash
# Fills the package sources osprey-packages' editor build reads (<checkout>/target/osprey-packages) with
# this checkout's copy of every @osprey package the registry has no approved pin for yet, and the
# Osprey Native host entry its pinned @osprey/native omits (#481) [REPO-SPLIT-CANARY]. A package
# published here cannot have a pin before this repository's CI is green, so its CI builds the package
# manager against the sources it ships; a pinned package keeps the registry's reviewed bytes.
# Usage: scripts/ci/package-sources.sh <osprey-packages checkout>
set -euo pipefail
root=$(git rev-parse --show-toplevel)
staged="$1/target/osprey-packages"
mkdir -p "$staged"
for package in native graphics json vscode uitest; do
    [ -e "$staged/$package" ] && continue
    source="$root/src/osprey/packages/$package"
    # A job that never builds the editor may not lay Osprey Native; the editor build names what is missing.
    [ -f "$source/osprey.toml" ] || { echo "package-sources: @osprey/$package has no pin and no source at $source" >&2; continue; }
    cp -R "$source" "$staged/$package"
    echo "package-sources: @osprey/$package from $source"
done
entry="$staged/native/host/entry.ospml"
if [ -d "$staged/native" ] && [ ! -f "$entry" ] && [ -f "$root/src/toolchain/hosts/kit/app/entry.ospml" ]; then
    mkdir -p "$(dirname "$entry")"
    cp "$root/src/toolchain/hosts/kit/app/entry.ospml" "$entry"
    echo "package-sources: the Osprey Native host entry from src/toolchain/hosts/kit/app"
fi
