#!/usr/bin/env bash
# [FERROUI-RAW] Packs this system's libferroui_capi (built at scripts/ferroui-capi-version), ferroui.h and
# FerroUI's licence and notice into <out>/ferroui-capi-<version>-<platform>.tar.gz and its .sha256: the
# `ferroui-capi` the release attaches to its GitHub Release and ships on brew and scoop. FerroUI itself
# publishes GitHub release archives only; it is MIT-licensed (https://github.com/wieslawsoltes/FerroUI).
# Usage: scripts/ci/ferroui-capi-dist.sh <version> <out dir>
set -euo pipefail
version=$1
out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
prefix=${FERROUI_CAPI_PREFIX:-$(bash "$root/scripts/fetch-ferroui-capi.sh")}
case "$(uname -s)" in
    Darwin) platform=darwin-arm64 ;;
    Linux) platform=linux-x64 ;;
    MINGW* | MSYS* | CYGWIN*) platform=win32-x64 ;;
    *) echo "ferroui-capi: unsupported system $(uname -s)" >&2; exit 1 ;;
esac
name="ferroui-capi-${version}-${platform}"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name" "$out"
cp -R "$prefix/lib" "$prefix/include" "$stage/$name/"
cp "$prefix/LICENSE" "$stage/$name/LICENSE"
[ ! -f "$prefix/NOTICE-PROJECT.md" ] || cp "$prefix/NOTICE-PROJECT.md" "$stage/$name/"
tr -d '[:space:]' < "$root/scripts/ferroui-capi-version" > "$stage/$name/FERROUI_REVISION"
tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
(cd "$out" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } > "$name.tar.gz.sha256")
echo "$out/$name.tar.gz"
