#!/usr/bin/env bash
# [IR-LEAN-RELEASE-FLAGS] The one place a proof gate turns runtime C into LLVM IR.
# A theorem about IR says something about a shipped archive only when the IR
# came from the command that archive is built with, so the command is READ from
# `make -n` for the very object and never copied into a gate. `scripts/proof/runtime-ir.test.sh` fails when a flag goes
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

# runtime_commands: every compile command of the runtime archives, one per line, as make prints them. `-B` prints them
# when the archives are already built, and the configuration that only a real build writes is given as a file that exists, so
# a fresh checkout prints the same. Without a single command it fails: nothing is then known about what ships.
runtime_commands() {
  local stamp
  stamp=$(sed -n 's/^NATIVE_RUNTIME_STAMP *[:?]*= *//p' "$root"/scripts/make/*.mk)
  make -n -B --no-print-directory -C "$root" NATIVE_RUNTIME_CONFIG=Makefile "$stamp" | grep -F 'run_bg ' \
    || { echo "runtime-ir: make prints no command that builds the runtime archives" >&2; return 1; }
}

# runtime_object_command <object>: the words of the command that builds one object of the runtime archives, one
# per line: its flags and its source, without the compiler, `-c` and `-o`. The
# objects do not all share one profile (`fiber_runtime.o` has no overflow trap, the `gc/` and `arc/` objects read
# a shim first), so each gate names the object it proves. Paths are from src/toolchain/compiler.
runtime_object_command() {
  local object=$1 line
  line=$(runtime_commands | grep -F -- "-o \"\$stage/$object\"") || { echo "runtime-ir: the archives hold no $object" >&2; return 1; }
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
