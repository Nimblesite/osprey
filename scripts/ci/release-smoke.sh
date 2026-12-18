#!/usr/bin/env bash
# Release smoke tests: PROVE each channel shipped by installing or fetching it from
# its PUBLIC endpoint and running it. A publish job's own success is not evidence;
# v0.41.0 went green with its packages unpublished and the site listing v0.40.2.
#   release-smoke.sh brew|tarball|endpoints <version> <commit-sha>
# brew      macOS: `brew install nimblesite/tap/osprey`, then run both flavors
# tarball   Linux: the GitHub Release archive, checksum-verified, then run both flavors
# endpoints Marketplace (every platform validated) + Open VSX serve <version>; the website lists v<version>;
#           the web compiler reports and runs this exact compiler
# Scoop (Windows) is release-smoke.ps1. Each check retries until
# SMOKE_PROPAGATION_MINUTES (default 30) pass, for CDN and index propagation.
set -euo pipefail

CHANNEL=${1:?channel}
VERSION=${2:?version}
COMMIT=${3:?commit sha}
SHORT=${COMMIT:0:8}
REPO=Nimblesite/osprey
DEADLINE=$((SECONDS + ${SMOKE_PROPAGATION_MINUTES:-30} * 60))
POLL_SECONDS=${SMOKE_POLL_SECONDS:-10}
EXPECTED_RUN="smoke 5"

fail() { echo "::error title=Release smoke ($CHANNEL)::$*"; exit 1; }

# Retries `$@` until it succeeds or the propagation deadline passes.
eventually() {
  local what=$1; shift
  until "$@"; do
    [ "$SECONDS" -lt "$DEADLINE" ] || fail "$what"
    echo "waiting: $what"; sleep "$POLL_SECONDS"
  done
  echo "ok: $what"
}

# `osprey --version` must name this release's version and commit.
check_version() {
  local out; out=$("$1" --version)
  [ "$(sed -n 1p <<< "$out")" = "osprey $VERSION" ] || fail "$1 --version printed: $out"
  [[ "$(sed -n 2p <<< "$out")" == "commit $SHORT"* ]] || fail "$1 --version names commit: $out (want $SHORT)"
  echo "ok: $1 is osprey $VERSION commit $SHORT"
}

# Both flavors compile, link and run with exact output.
check_runs() {
  local dir out; dir=$(mktemp -d)
  printf 'let greeting = "smoke"\nprint("${greeting} ${2 + 3}")\n' > "$dir/smoke.osp"
  printf 'greeting = "smoke"\nprint "${greeting} ${2 + 3}"\n' > "$dir/smoke.ospml"
  for program in "$dir/smoke.osp" "$dir/smoke.ospml"; do
    out=$("$1" "$program" --run --quiet) || fail "$program did not run"
    [ "$out" = "$EXPECTED_RUN" ] || fail "$program printed '$out', want '$EXPECTED_RUN'"
    echo "ok: ${program##*.} ran"
  done
}

smoke_brew() {
  brew update
  brew install nimblesite/tap/osprey
  local bin prefix
  bin="$(brew --prefix)/bin/osprey"
  prefix="$(brew --prefix osprey)"
  check_version "$bin"
  check_runs "$bin"
  for artifact in \
    lib/libosprey_runtime_klee_gc.bc \
    lib/libosprey_runtime_klee_arc.bc \
    lib/libosprey_gc_roots.so \
    share/osprey/wasi-shim.mjs \
    share/osprey/proof-tools/ir_lean; do
    [ -e "$prefix/$artifact" ] || fail "Homebrew install missing $artifact"
  done
  echo "ok: Homebrew install carries KLEE bitcode, GC roots pass, wasi-shim.mjs and proof-tools"
}

smoke_tarball() {
  local dir asset digest; dir=$(mktemp -d)
  asset="osprey-$VERSION-linux-x64.tar.gz"
  gh release download "v$VERSION" -R "$REPO" -p "$asset" -D "$dir"
  digest=$(gh release view "v$VERSION" -R "$REPO" --json assets -q ".assets[] | select(.name == \"$asset\") | .digest")
  [ "sha256:$(sha256sum "$dir/$asset" | cut -d' ' -f1)" = "$digest" ] || fail "$asset does not match its release digest $digest"
  tar -xzf "$dir/$asset" -C "$dir"
  local bin="$dir/osprey-$VERSION-linux-x64/osprey"
  [ -x "$bin" ] || fail "$asset holds no osprey-$VERSION-linux-x64/osprey executable"
  check_version "$bin"
  check_runs "$bin"
}

# A listed version installs on a platform only once the Marketplace has validated it there.
marketplace_serves() {
  [ "$(curl -sS --max-time 30 -X POST https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery \
    -H 'Content-Type: application/json' -H 'Accept: application/json;api-version=7.2-preview.1' \
    -d '{"filters":[{"criteria":[{"filterType":7,"value":"nimblesite.osprey"}]}],"flags":17}' |
    jq -r --arg version "$VERSION" '[.results[0].extensions[0].versions[]
      | select(.version == $version and .flags == "validated") | .targetPlatform] | sort | join(" ")')" = "darwin-arm64 linux-x64 win32-x64" ]
}

openvsx_serves() {
  [ "$(curl -sS --max-time 30 -o /dev/null -w '%{http_code}' "https://open-vsx.org/api/nimblesite/osprey/$VERSION")" = 200 ]
}

site_lists_release() {
  # Read the whole page first: in a pipe, grep -q stops at its match, curl then
  # fails to write, and pipefail reports the listed release as missing.
  local page; page=$(curl -sS --max-time 30 https://www.ospreylang.dev/docs/releases/) || return 1
  grep -qE "v${VERSION//./\\.}([^0-9]|$)" <<< "$page"
}

webcompiler_is_release() {
  local about run
  about=$(curl -sS --max-time 30 https://osprey.fly.dev/api | jq -r .compiler)
  [[ "$about" == "osprey $VERSION"$'\n'"commit $SHORT"* ]] || { echo "web compiler reports: $about"; return 1; }
  run=$(curl -sS --max-time 120 -X POST https://osprey.fly.dev/api/run -H 'Content-Type: application/json' \
    -d '{"code":"let greeting = \"smoke\"\nprint(\"${greeting} ${2 + 3}\")"}' | jq -r .programOutput)
  [ "$run" = "$EXPECTED_RUN"$'\n' ] || [ "$run" = "$EXPECTED_RUN" ]
}

smoke_endpoints() {
  local dir status=0 idx=0
  local pids=() logs=()
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' RETURN
  for spec in \
    "marketplace_serves|VS Code Marketplace serves nimblesite.osprey $VERSION" \
    "openvsx_serves|Open VSX serves nimblesite.osprey $VERSION" \
    "site_lists_release|https://www.ospreylang.dev/docs/releases/ lists v$VERSION" \
    "webcompiler_is_release|https://osprey.fly.dev runs osprey $VERSION commit $SHORT"; do
    local fn=${spec%%|*} label=${spec#*|} log="$dir/$idx.log"
    idx=$((idx + 1))
    logs+=("$log")
    ( eventually "$label" "$fn" ) >"$log" 2>&1 &
    pids+=("$!")
  done
  for idx in "${!pids[@]}"; do
    wait "${pids[$idx]}" || status=1
    cat "${logs[$idx]}"
  done
  return "$status"
}

case "$CHANNEL" in
  brew) smoke_brew ;;
  tarball) smoke_tarball ;;
  endpoints) smoke_endpoints ;;
  *) fail "unknown channel '$CHANNEL'" ;;
esac
