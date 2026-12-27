#!/usr/bin/env bash
# Usage: asan-shared.sh <compiler>
# Prints the link flags that make AddressSanitizer a shared library on Linux with clang, which
# links it into the program by default. Prints nothing for GCC or on macOS: both share it already.
set -euo pipefail

[ "$(uname -s)" = Linux ] || exit 0
"$@" --version | grep -qi clang || exit 0

library="$("$@" -print-file-name="libclang_rt.asan-$(uname -m).so")"
[ -f "$library" ] || library="$("$@" -print-file-name=libclang_rt.asan.so)"
if [ ! -f "$library" ]; then
  echo "asan-shared.sh: $* has no shared AddressSanitizer library" >&2
  exit 1
fi
echo "-shared-libasan -Wl,-rpath,$(dirname "$library")"
