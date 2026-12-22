#!/usr/bin/env bash
# Stop a real LLDB at Osprey source lines in a C host that links a `--debug` Mac
# archive, in both flavors, before and after `dsymutil` collects the symbols.
# [IOS-TARGET-DEBUG] [DEBUGGER-BUILD]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
compiler=${OSPREY_BIN:-$root/target/release/osprey}
# Outside the repository: macOS privacy protection stalls a debugged program that
# lives under ~/Documents until someone answers its prompt.
scratch=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$scratch"' EXIT
sdk=$(xcrun --sdk macosx --show-sdk-path)

cat >"$scratch/app.osp" <<'OSP'
fn widen(seed: int) = {
    let widened = satAdd(seed, 40)
    satAdd(widened, 2)
}
OSP
cat >"$scratch/app.ospml" <<'OSPML'
widen : int -> int
widen seed =
    widened = satAdd seed 40
    satAdd widened 2
OSPML
cat >"$scratch/host.c" <<'C'
#include "app.h"
#include <stdio.h>
int main(void) {
    if (osprey_main() != 0) return 1;
    printf("%lld\n", (long long)osprey_widen(7));
    return 0;
}
C

expect() { # <label> <text> <file>
    grep -qF -- "$2" "$3" || { echo "FAIL $1: no '$2' in:"; cat "$3"; exit 1; }
}

debug_session() { # <label> <source> <line>
    # A hung debugger must fail the job, not stall it.
    perl -e 'alarm 120; exec @ARGV' xcrun lldb --batch --no-lldbinit \
        -o "breakpoint set --file $2 --line $3" -o run \
        -o "frame variable seed widened" -o bt -o "breakpoint delete --force" -o continue \
        "$scratch/host" >"$scratch/lldb.txt" 2>&1 || { cat "$scratch/lldb.txt"; exit 1; }
    expect "$1" "stop reason = breakpoint" "$scratch/lldb.txt"
    expect "$1" "widen(seed=7) at $2:$3" "$scratch/lldb.txt"
    expect "$1" "seed = 7" "$scratch/lldb.txt"
    expect "$1" "widened = 47" "$scratch/lldb.txt"
    expect "$1" "main at host.c:5" "$scratch/lldb.txt"
    expect "$1" "exited with status = 0" "$scratch/lldb.txt"
}

for case in app.osp:3 app.ospml:4; do
    source=${case%:*} line=${case#*:}
    for memory in arc ownership; do
        label="$source $memory"
        (cd "$scratch" && "$compiler" "$source" --debug --target=macos --memory=$memory --compile -o app.a)
        xcrun --sdk macosx clang -target arm64-apple-macos12.0 -isysroot "$sdk" \
            -g -O0 -std=c11 -Wall -Wextra -Werror -c "$scratch/host.c" -o "$scratch/host.o"
        xcrun --sdk macosx clang -target arm64-apple-macos12.0 -isysroot "$sdk" \
            "$scratch/host.o" "$scratch/app.a" -o "$scratch/host"
        [[ $("$scratch/host") == 49 ]] || { echo "FAIL $label: wrong result"; exit 1; }
        xcrun dwarfdump --debug-info "$scratch/app.a" >"$scratch/dwarf.txt"
        for name in widen seed widened; do
            expect "$label dwarf" "DW_AT_name	(\"$name\")" "$scratch/dwarf.txt"
        done
        expect "$label dwarf" "$source" "$scratch/dwarf.txt"
        debug_session "$label archive" "$source" "$line"
        # The host's dSYM must carry the archive's symbols once the archive is gone.
        xcrun dsymutil "$scratch/host"
        rm "$scratch/app.a" "$scratch/host.o"
        debug_session "$label dSYM" "$source" "$line"
        rm -rf "$scratch/host.dSYM"
    done
done
echo "==> macOS debug archives stop LLDB at source lines with values, in both flavors"
