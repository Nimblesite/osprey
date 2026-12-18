#!/usr/bin/env bash
# Builds Osprey Native's proof workbench from its registry package, @osprey/workbench, and stages it for
# the VSIX [WORKBENCH-VSIX-PICKUP]. Osprey Native owns the workbench and its native host entry; this
# repository holds neither. scripts/ci/workbench/osprey.lock pins the package and every dependency by
# digest; scripts/ci/workbench-release pins the package client and Osprey Native's launcher, each by its
# release's SHA256SUMS. The launcher writes the host entry into a new project [NATIVE-KIT-TEMPLATE]; the
# given compiler, the one the VSIX ships, builds it with the locked packages to wasm32, so the application
# speaks the extension's native ABI by construction. It needs the wasm32 toolchain (clang, wasm-ld, a
# WASI sysroot).
#   scripts/ci/workbench-bundle.sh <osprey compiler> <apps directory>
set -euo pipefail
USAGE="usage: workbench-bundle.sh <osprey compiler> <apps directory>"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
COMPILER=$(cd "$(dirname "${1:?$USAGE}")" && pwd)/$(basename "$1")
APPS=${2:?$USAGE}
PIN="$ROOT/scripts/ci/workbench-release"
WORK="$ROOT/target/workbench"
fail() { echo "workbench bundle: $1" >&2; exit 1; }
pinned() { local value; value=$(sed -n "s/^$1=//p" "$PIN"); [ -n "$value" ] || fail "$PIN pins no $1="; echo "$value"; }
digest() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
# fetched <url> <file> <sha256>: the file, downloaded once, refused unless it has the pinned digest.
fetched() {
  [ -f "$2" ] || { mkdir -p "$(dirname "$2")"; curl -fsSL --retry 3 -o "$2.part" "$1" || fail "cannot download $1"; mv "$2.part" "$2"; }
  [ -n "$3" ] && [ "$(digest "$2")" = "$3" ] || fail "$2 is not the pinned file from $1"
}
# released <repository> <tag> <pin> <asset>: unpacks the asset into $FOLDER once both digests check out.
released() {
  FOLDER="$WORK/$1/$2"; local url="https://github.com/Nimblesite/$1/releases/download/$2"
  fetched "$url/SHA256SUMS" "$FOLDER/SHA256SUMS" "$(pinned "$3")"
  fetched "$url/$4" "$FOLDER/$4" "$(awk -v name="$4" '$2 == name { print $1 }' "$FOLDER/SHA256SUMS")"
  case "$4" in *.zip) unzip -oq "$FOLDER/$4" -d "$FOLDER";; *) tar -xzf "$FOLDER/$4" -C "$FOLDER";; esac
}
# launcher <tag> <asset>: Osprey Native publishes one checksum per tarball, so each platform's tarball is
# pinned by its own digest (launcher_<platform>=) and unpacked into $FOLDER once it checks out.
launcher() {
  FOLDER="$WORK/osprey-native/$1"
  fetched "https://github.com/Nimblesite/osprey-native/releases/download/$1/$2" "$FOLDER/$2" "$(pinned "launcher_$PLATFORM")"
  tar -xzf "$FOLDER/$2" -C "$FOLDER"
}
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) PLATFORM=darwin-arm64 ZIP=tar.gz EXE= ;;
  Linux-x86_64) PLATFORM=linux-x64 ZIP=tar.gz EXE= ;;
  MINGW*-x86_64|MSYS*-x86_64) PLATFORM=win32-x64 ZIP=zip EXE=.exe ;;
  *) fail "osprey-pkg and osprey-native have no build for $(uname -sm)" ;;
esac
# OSPREY_NATIVE_SOURCE=<osprey-native checkout>: local only, never CI. Builds the workbench from that checkout's
# sources (its kit host entry, its packages, this repository's @osprey/json) instead of the locked registry release,
# for a compiler change that Native's released packages cannot build yet.
source_build() {
  local native="$1" project="$WORK/source"; mkdir -p "$project"
  printf '[project]\nname = "workbench-source"\nsource_roots = ["%s", "%s", "%s", "%s", "%s", "%s", "%s"]\ndefault_namespace = "workbench"\nentry = "%s"\n\n[modules]\nallow_wildcard_imports = false\n' \
    "$native/src/toolchain/hosts/kit/app" "$native/src/osprey/packages/workbench/src" "$native/src/osprey/packages/native/src" \
    "$native/src/osprey/packages/graphics/src" "$ROOT/src/osprey/packages/json/src" "$native/src/osprey/packages/vscode/src" \
    "$native/src/osprey/packages/workbench/kernel" "$native/src/toolchain/hosts/kit/app/entry.ospml" > "$project/osprey.toml"
  "$COMPILER" "$project" --compile --target=wasm32 --quiet --no-warnings -o "$STAGE/workbench.wasm" \
    || fail "the compiler cannot build the workbench from $native"
  PACKAGE="$native/src/osprey/packages/workbench"; VERSION="source-$(git -C "$native" rev-parse --short HEAD)"
}
CLIENT=$(pinned client); LAUNCHER=$(pinned launcher)
if [ -n "${OSPREY_PKG:-}" ]; then PKG="$OSPREY_PKG"
else released osprey-packages "$CLIENT" client_sums "osprey-pkg-$CLIENT-$PLATFORM.$ZIP"; PKG="$FOLDER/osprey-pkg-$CLIENT-$PLATFORM/osprey-pkg$EXE"; fi
if [ -n "${OSPREY_NATIVE:-}" ]; then NATIVE="$OSPREY_NATIVE"
else launcher "$LAUNCHER" "osprey-native-${LAUNCHER#v}-$PLATFORM.tar.gz"; NATIVE="$FOLDER/osprey-native$EXE"; fi
export OSPREY_PKG="$PKG" OSPREY_BIN="$COMPILER" OSPREY_NATIVE_HOME="$WORK/native-home"
PROJECT="$WORK/vsix"
SCAFFOLD=$(mktemp -d); STAGE=$(mktemp -d); trap 'rm -rf "$SCAFFOLD" "$STAGE"' EXIT
if [ -n "${OSPREY_NATIVE_SOURCE:-}" ]; then source_build "$OSPREY_NATIVE_SOURCE"; else
(cd "$SCAFFOLD" && "$NATIVE" new vsix --host none >/dev/null) || fail "osprey-native $LAUNCHER cannot start a project"
[ -s "$SCAFFOLD/vsix/host/entry.ospml" ] || fail "osprey-native $LAUNCHER wrote no host entry"
rm -rf "$PROJECT/host" "$PROJECT/src" "$PROJECT/.osprey/build" "$PROJECT/osprey.toml" "$PROJECT/osprey.lock"
mkdir -p "$PROJECT"
cp -R "$SCAFFOLD/vsix/host" "$PROJECT/host"
cp "$ROOT/scripts/ci/workbench/manifest.toml" "$PROJECT/osprey.toml"
cp "$ROOT/scripts/ci/workbench/osprey.lock" "$PROJECT/osprey.lock"
FETCH_ARGS=(fetch --project "$PROJECT")
[ -z "${OSPREY_REGISTRY:-}" ] || FETCH_ARGS+=(--registry "$OSPREY_REGISTRY")
"$PKG" "${FETCH_ARGS[@]}" || fail "cannot fetch the locked @osprey/workbench release"
"$PKG" build --release --compiler "$COMPILER" --project "$PROJECT" -- --compile --target=wasm32 --quiet --no-warnings -o "$STAGE/workbench.wasm" \
  || fail "the compiler cannot build the locked @osprey/workbench release to wasm32"
chmod 0644 "$STAGE/workbench.wasm"
# The locked release: its version, and its fetched folder, named by its digest.
read -r VERSION HEX < <(node -e 'const r = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).packages.map(p => p.release)
  .find(r => r.package === "@osprey/workbench" || (r.package?.scope === "osprey" && r.package?.name === "workbench"));
  if (!r) process.exit(1); console.log(`e${r.epoch}.r${r.ordinal} ${r.digest.slice(7)}`)' "$PROJECT/osprey.lock")
PACKAGE="$PROJECT/.osprey/packages/@osprey/workbench/$HEX"
[ -d "$PACKAGE" ] || fail "osprey-pkg fetched no @osprey/workbench $VERSION into $PACKAGE"
fi
cp -R "$PACKAGE/assets" "$STAGE/workbench"
cp -R "$PACKAGE/lessons" "$STAGE/workbench/"
[ ! -d "$PACKAGE/LICENSES" ] || cp -R "$PACKAGE/LICENSES" "$STAGE/workbench/"
cp "$PACKAGE/vscode-host.json" "$STAGE/"
ABI=$(sed -n 's/^#define TD_SHARED_FINGERPRINT_32 "\([0-9a-f]*\)"$/\1/p' "$ROOT/src/toolchain/compiler/runtime/native_abi.h")
OSPREY=$("$COMPILER" --version | sed -n '1s/^osprey //p')
node -e 'const fs = require("fs"), path = require("path"), crypto = require("crypto"); const [stage, version, osprey, abi] = process.argv.slice(1);
  const files = fs.readdirSync(stage, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => path.relative(stage, path.join(entry.parentPath, entry.name)).split(path.sep).join("/")).sort()
    .map(name => [name, crypto.createHash("sha256").update(fs.readFileSync(path.join(stage, name))).digest("hex")]);
  fs.writeFileSync(path.join(stage, "bundle.json"), JSON.stringify({ name: "workbench", version, osprey, abi, files: Object.fromEntries(files) }, null, 2) + "\n")' \
  "$STAGE" "$VERSION" "$OSPREY" "$ABI"
KEY=$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).key)' "$STAGE/vscode-host.json")
case "$KEY" in ''|*[!A-Za-z0-9._-]*) fail "@osprey/workbench $VERSION names no application key";; esac
rm -rf "${APPS:?}/$KEY"; mkdir -p "$APPS"
mv "$STAGE" "$APPS/$KEY"; rm -rf "$SCAFFOLD"; trap - EXIT
echo "  built @osprey/workbench $VERSION with osprey $OSPREY -> $APPS/$KEY"
