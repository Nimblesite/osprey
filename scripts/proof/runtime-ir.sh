#!/usr/bin/env bash
# [IR-LEAN-RELEASE-FLAGS] The one place a proof gate turns runtime C into LLVM IR.
# A theorem about IR says something about a shipped archive only when the IR
# came from the command that archive is built with, so the command is READ from
# `make -n _runtime` for the very object and never copied into a gate. `scripts/proof/runtime-ir.test.sh` fails when a flag goes
# missing here and when a gate compiles runtime C by itself.
#
# What this does NOT give: the release archives for Linux and Windows are built
# with GCC and the macOS ones with Apple clang (`.github/workflows/release.yml`).
# IR from the gate's clang is that clang's IR, not those binaries.
#
# Source it; the caller sets `root` (the repository).

# INLINING OFF IS NOT THE SHIPPED BUILD. The archives are built with inlining
# on, where a small static function has no IR of its own: it is copied into
# its callers. A gate passes this flag only for functions that would otherwise
# vanish, and what it then proves is each function compiled alone, not the
# archive's callers. A gate that passes it says which functions and why.
RUNTIME_IR_INLINING_OFF=-fno-inline

# runtime_object_command <object>: the words of the command that builds one object of the runtime archives, one
# per line, as `make -n _runtime` prints it: its flags and its source, without the compiler, `-c` and `-o`. The
# objects do not all share one profile (`fiber_runtime.o` has no overflow trap, the `gc/` and `arc/` objects read
# a shim first), so each gate names the object it proves. Paths are from src/toolchain/compiler.
runtime_object_command() {
  local object=$1 line
  line=$(make -n --no-print-directory -C "$root" _runtime 2>/dev/null | grep -F -- "-o \"\$stage/$object\"" | head -n 1)
  [ -n "$line" ] || { echo "runtime-ir: \`make -n _runtime\` builds no $object" >&2; return 1; }
  # shellcheck disable=SC2086 # the command's own words
  set -- ${line%%-o \"*}
  while [ $# -gt 0 ] && [ "$1" != -c ]; do shift; done
  [ $# -gt 1 ] || { echo "runtime-ir: no \`-c\` in the command for $object" >&2; return 1; }
  shift
  printf '%s\n' "$@"
}

# runtime_ir <cc> <out.ll> <object> [extra flag...]: the IR of one runtime object, compiled as the archive
# compiles it. Extra flags come last so a gate can add an include or a define; it cannot take a flag away.
runtime_ir() {
  local cc=$1 ir=$2 object=$3 words
  shift 3
  words=$(runtime_object_command "$object") || return 1
  # shellcheck disable=SC2086 # one word per line
  (cd "$root/src/toolchain/compiler" && "$cc" -S -emit-llvm $words "$@" -o "$ir")
}
