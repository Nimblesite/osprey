#!/usr/bin/env bash
# [FERROUI-RAW] @osprey/ferroui against libferroui_capi at the pinned FerroUI revision
# (scripts/ferroui-capi-version): the package must be exactly what scripts/ferroui-bindings.py makes of
# FerroUI's own bindings/osprey and declare every ferroui.h function once, every C call it emits must have
# the ABI Clang gives ferroui.h (C11), package and suite raise no warning, and the suite runs under GC and ARC headless (FERROUI_HEADLESS=1,
# FerroUI's CPU renderer) and, on a Mac, in a real window.
# Usage: scripts/tests/ferroui.sh <osprey binary> <coverage dir>
set -euo pipefail
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
prefix=${FERROUI_CAPI_PREFIX:-$(bash "$root/scripts/fetch-ferroui-capi.sh")}
python3 "$root/scripts/ferroui-bindings.py" --check --source "${FERROUI_SRC_DIR:-$HOME/.cache/osprey/ferroui-src}"
export CPATH="$prefix/include" LIBRARY_PATH="$prefix/lib" LD_LIBRARY_PATH="$prefix/lib" DYLD_LIBRARY_PATH="$prefix/lib"
export PATH="$prefix/lib:$PATH"
mkdir -p "$out"
suite="$root/src/osprey/packages/ferroui/tests"
for project in "$root/src/osprey/packages/ferroui" "$suite"; do "$bin" "$project" --check --analyse --warnings-as-errors; done
for memory in gc arc; do
    python3 "$root/scripts/tests/ferroui_abi.py" "$bin" "$suite" "$prefix/include/ferroui.h" "$memory"
    FERROUI_HEADLESS=1 "$bin" test "$suite" --memory="$memory" --coverage-json "$out/headless-$memory.json"
    [ "$(uname -s)" != Darwin ] || "$bin" test "$suite" --memory="$memory" --coverage-json "$out/windowed-$memory.json"
done
