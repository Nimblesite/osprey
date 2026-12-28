#!/usr/bin/env bash
# [IR-LEAN-RELEASE-FLAGS] The one place a proof gate turns runtime C into LLVM IR.
# A theorem about IR says something about a shipped archive only when the IR
# came from the command that archive is built with, so the command is READ from
# the recipe of the runtime archives for the very object and never copied into a gate. `scripts/proof/runtime-ir.test.sh` fails when a flag goes
# missing here and when a gate compiles runtime C by itself.
#
# The Linux and Windows release archives are built with this same clang [RUNTIME-RELEASE-COMPILER].
# What this does NOT give: the macOS ones are built with Apple's clang
# (`.github/workflows/release.yml`). IR from the gate's clang is that clang's IR, not those binaries.
#
# Source it; the caller sets `root` (the repository).

# INLINING OFF IS NOT THE SHIPPED BUILD. The archives are built with inlining
# on, where a small static function has no IR of its own: it is copied into
# its callers. A gate passes this flag only for functions that would otherwise
# vanish, and what it then proves is each function compiled alone, not the
# archive's callers. A gate that passes it says which functions and why.
RUNTIME_IR_INLINING_OFF=-fno-inline

# runtime_recipe: the commands that build the runtime archives, whatever is built already. `make -n _runtime`
# prints them only while a rebuild is due, so the recipe of the stamp the archives hang on is asked for by name,
# as if nothing were built (`-B`), with the file of the build's settings taken as given (`-o`): on a fresh
# checkout it does not exist yet. The stamp of the generated headers is taken as given too, because make remakes a
# file that it includes even under `-n`, and gates copy the runtime's folder while others ask for the recipe.
runtime_recipe() {
  local paths
  paths=$(printf 'runtime-ir-paths:\n\t@echo $(NATIVE_RUNTIME_CONFIG) $(NATIVE_RUNTIME_STAMP) $(RUNTIME_GENERATED_STAMP)\n' |
    make -s --no-print-directory -C "$root" -f Makefile -f - runtime-ir-paths) || return 1
  # shellcheck disable=SC2086 # three paths
  set -- $paths
  [ $# -eq 3 ] || { echo "runtime-ir: the make files name no runtime stamps" >&2; return 1; }
  make -n -B --no-print-directory -C "$root" -o "$1" -o "$3" "$2"
}

# runtime_object_command <object>: the words of the command that builds one object of the runtime archives, one
# per line, as the archives' recipe has it: its flags and its source, without the compiler, `-c` and `-o`. The
# objects do not all share one profile (`fiber_runtime.o` has no overflow trap, the `gc/` and `arc/` objects read
# a shim first), so each gate names the object it proves. Paths are from src/toolchain/compiler.
runtime_object_command() {
  local object=$1 line
  line=$(runtime_recipe | grep -F -- "-o \"\$stage/$object\"" | head -n 1)
  [ -n "$line" ] || { echo "runtime-ir: the recipe of the runtime archives builds no $object" >&2; return 1; }
  # shellcheck disable=SC2086 # the command's own words
  set -- ${line%%-o \"*}
  while [ $# -gt 0 ] && [ "$1" != -c ]; do shift; done
  [ $# -gt 1 ] || { echo "runtime-ir: no \`-c\` in the command for $object" >&2; return 1; }
  shift
  printf '%s\n' "$@"
}

# runtime_ir <cc> <out.ll> <object> [extra flag...]: the IR of one runtime object, compiled as the archive
# compiles it. Extra flags come last so a gate can add an include or a define; it cannot take a flag away.
# RUNTIME_IR_TREE is a broken copy of the repository to take the sources from.
runtime_ir() {
  local cc=$1 ir=$2 object=$3 words
  shift 3
  # [MATH-CODE-C] The one header the recipe generates: present before clang reads it.
  make -s --no-print-directory -C "$root" src/toolchain/compiler/runtime/arc_count.h >&2 || return 1
  words=$(runtime_object_command "$object") || return 1
  # shellcheck disable=SC2086 # one word per line
  (cd "${RUNTIME_IR_TREE:-$root}/src/toolchain/compiler" && "$cc" -S -emit-llvm $words "$@" -o "$ir")
}
