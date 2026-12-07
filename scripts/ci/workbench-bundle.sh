#!/usr/bin/env bash
# Picks up the proof workbench Osprey Native deployed and stages it into the VSIX bundle
# [WORKBENCH-VSIX-PICKUP]. Osprey Native owns the workbench; this repository holds none of it and
# builds none of it: the one release pinned in scripts/ci/workbench-release is downloaded, checked
# against the pinned digest and against this extension's native ABI, and unpacked whole.
#   scripts/ci/workbench-bundle.sh src/toolchain/vscode-extension/bin/<platform>
# WORKBENCH_BUNDLE=<file> stages that archive instead of downloading it; the digest still applies.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DEST=${1:?usage: workbench-bundle.sh <bin/platform directory>}
PIN="$ROOT/scripts/ci/workbench-release"
ASSET=osprey-workbench-any.tar.gz
fail() { echo "workbench bundle: $1" >&2; exit 1; }
pinned() { sed -n "s/^$1=//p" "$PIN"; }
TAG=$(pinned tag); DIGEST=$(pinned sha256)
[ -n "$TAG" ] && [ -n "$DIGEST" ] || fail "$PIN must pin tag= and sha256="
ARCHIVE=${WORKBENCH_BUNDLE:-$ROOT/target/workbench/$TAG/$ASSET}
if [ ! -f "$ARCHIVE" ]; then
  mkdir -p "$(dirname "$ARCHIVE")"
  curl -fsSL --retry 3 -o "$ARCHIVE.part" "https://github.com/Nimblesite/osprey-native/releases/download/$TAG/$ASSET" \
    || fail "cannot download $ASSET from Osprey Native release $TAG"
  mv "$ARCHIVE.part" "$ARCHIVE"
fi
if command -v sha256sum >/dev/null 2>&1; then ACTUAL=$(sha256sum "$ARCHIVE"); else ACTUAL=$(shasum -a 256 "$ARCHIVE"); fi
[ "${ACTUAL%% *}" = "$DIGEST" ] || fail "$ARCHIVE has digest ${ACTUAL%% *}, but $PIN pins $DIGEST"
STAGE=$(mktemp -d); trap 'rm -rf "$STAGE"' EXIT
tar -xzf "$ARCHIVE" -C "$STAGE"
for PART in bundle.json vscode-host.json; do [ -s "$STAGE/$PART" ] || fail "release $TAG carries no $PART"; done
OURS=$(sed -n 's/^#define TD_SHARED_FINGERPRINT_32 "\([0-9a-f]*\)"$/\1/p' "$ROOT/src/toolchain/compiler/runtime/native_abi.h")
THEIRS=$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).abi)' "$STAGE/bundle.json")
[ -n "$OURS" ] && [ "$OURS" = "$THEIRS" ] || fail "release $TAG was built for native ABI $THEIRS, but this extension speaks $OURS; Osprey Native must redeploy against this compiler"
KEY=$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).key)' "$STAGE/vscode-host.json")
case "$KEY" in ''|*[!A-Za-z0-9._-]*) fail "release $TAG names no application key";; esac
rm -rf "$DEST/apps/$KEY"; mkdir -p "$DEST/apps"
mv "$STAGE" "$DEST/apps/$KEY"; trap - EXIT
echo "  staged Osprey Native's $KEY $TAG -> $DEST/apps/$KEY"
