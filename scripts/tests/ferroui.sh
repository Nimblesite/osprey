#!/usr/bin/env bash
# [FERROUI-RAW] @osprey/ferroui against libferroui_capi at the pinned FerroUI revision
# (scripts/ferroui-capi-version): the package must be exactly what scripts/ferroui-bindings.py makes of
# FerroUI's own bindings/osprey and declare every ferroui.h function once, every C call it emits must have
# the ABI Clang gives ferroui.h (C11), package and suite raise no warning, and the suite runs under GC and
# ARC headless (FERROUI_HEADLESS=1, FerroUI's CPU renderer: its window's PNG must equal
# tests/goldens/<os>/window.png byte for byte, <os> = linux, windows or darwin-<macOS major>; FERROUI_UPDATE_GOLDENS=1 rewrites it) and, on a Mac, in a
# real window whose menus are read back from AppKit.
# Usage: scripts/tests/ferroui.sh <osprey binary> <coverage dir>
set -euo pipefail
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
prefix=${FERROUI_CAPI_PREFIX:-$(bash "$root/scripts/fetch-ferroui-capi.sh")}
# MSYS2 hands Windows paths (C:/...): ':' would split PATH and LIBRARY_PATH inside them.
! command -v cygpath >/dev/null || prefix=$(cygpath -u "$prefix")
source=${FERROUI_SRC_DIR:-$HOME/.cache/osprey/ferroui-src}
# A prebuilt library (FERROUI_CAPI_PREFIX) comes without FerroUI's sources: check completeness against its header.
if [ -d "$source/.git" ]; then generated=(--source "$source"); else generated=(--header "$prefix/include/ferroui.h"); fi
python3 "$root/scripts/ferroui-bindings.py" --check "${generated[@]}"
mkdir -p "$out"
out=$(cd "$out" && pwd)
suite="$root/src/osprey/packages/ferroui/tests"
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -pedantic -c "$suite/appkit.c" -o "$out/appkit.o"
ar rcs "$out/libferrouitest.a" "$out/appkit.o"
export CPATH="$prefix/include" LIBRARY_PATH="$prefix/lib:$out" LD_LIBRARY_PATH="$prefix/lib" DYLD_LIBRARY_PATH="$prefix/lib"
export PATH="$prefix/lib:$PATH"
for project in "$root/src/osprey/packages/ferroui" "$suite"; do "$bin" "$project" --check --analyse --warnings-as-errors; done
# macOS releases hint text differently, so a Mac compares against its own major version: goldens/darwin-<major>.
case "$(uname -s)" in Darwin) system=darwin-$(sw_vers -productVersion | cut -d. -f1) ;; Linux) system=linux ;; *) system=windows ;; esac
golden="$suite/goldens/$system/window.png"
for memory in gc arc; do
    python3 "$root/scripts/tests/ferroui_abi.py" "$bin" "$suite" "$prefix/include/ferroui.h" "$memory"
    shot="$out/window-$memory.png"
    FERROUI_HEADLESS=1 FERROUI_SHOT="$shot" "$bin" test "$suite" --memory="$memory" --coverage-json "$out/headless-$memory.json"
    if [ -n "${FERROUI_UPDATE_GOLDENS:-}" ]; then
        mkdir -p "$(dirname "$golden")" && cp "$shot" "$golden"
    fi
    cmp "$shot" "$golden" || { echo "ferroui: $shot differs from $golden (FERROUI_UPDATE_GOLDENS=1 rewrites it)" >&2; exit 1; }
    [ "$(uname -s)" != Darwin ] || FERROUI_SHOT="$out/windowed-$memory.png" \
        "$bin" test "$suite" --memory="$memory" --coverage-json "$out/windowed-$memory.json"
done
