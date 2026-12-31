#!/usr/bin/env bash
# The process table's steps run one at a time [BUILTIN-PROCESS-LOCK].
#
# `system_process_records.h` marks the table as guarded by `process_mutex`, and
# Clang refuses a function that reads or writes it without the lock. This check
# compiles the shipped file, then takes out each `process_lock();` in turn and
# requires Clang to refuse every one: a path that does not take the lock cannot
# ship. A site in the half for another operating system is not compiled on this
# host; it is counted apart and checked where that half builds.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
runtime="$root/src/toolchain/compiler/runtime"
clang="${CLANG:-clang}"
work="$(mktemp -d)"
trap 'find "$work" -delete' EXIT

expand() { "$clang" -E -P -D_GNU_SOURCE -I"$1" "$1/system_runtime.c" 2>/dev/null | cksum; }
compile() { "$clang" -fsyntax-only -Wthread-safety -D_GNU_SOURCE -I"$1" "$1/system_runtime.c" 2>"$work/log"; }

make -s -C "$root" _runtime_generated >/dev/null 2>&1 || true
cp -R "$runtime" "$work/clean"
compile "$work/clean" || { cat "$work/log"; echo "lock-check: the shipped process code does not compile"; exit 1; }

sites=0
elsewhere=0
built="$(expand "$work/clean")"
# Every file that takes the lock, by what it holds: a site that moves to a new file is still checked.
for path in $(grep -l '^ *process_lock();$' "$runtime"/*.[ch]); do
  file=$(basename "$path")
  for line in $(grep -n '^ *process_lock();$' "$path" | cut -d: -f1); do
    cp -R "$runtime" "$work/broken"
    sed -i.bak "${line}d" "$work/broken/$file"
    if [ "$(expand "$work/broken")" = "$built" ]; then
      elsewhere=$((elsewhere + 1))
      find "$work/broken" -delete
      continue
    fi
    sites=$((sites + 1))
    if compile "$work/broken"; then
      echo "lock-check: $file:$line can drop the lock and still compile"
      exit 1
    fi
    grep -q 'Wthread-safety' "$work/log" || { cat "$work/log"; echo "lock-check: $file:$line failed for another reason"; exit 1; }
    find "$work/broken" -delete
  done
done
[ "$sites" -ge 5 ] || { echo "lock-check: only $sites lock sites found"; exit 1; }
echo "lock-check: Clang refuses the process table without its lock at each of $sites sites (not built on this host: $elsewhere)"
