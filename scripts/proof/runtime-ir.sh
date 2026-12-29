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

# What the gates of the tracked heaps share [IR-LEAN-ARC] [IR-LEAN-OWNERSHIP-RT]. The caller sets `cc`, `mlir_bin`, `out` (with the shipped module in
# `$out/emitted`), `lean_path`, `proofs`
# (the Lean files whose theorems are claims), and has two functions: `translate <ir> <folder>` and `prove_shipped <folder>`.

# functions <ir> <function...>: those functions alone, without the type hints that `ir_lean` has no use for.
functions() {
  local ir=$1
  shift
  "$mlir_bin/llvm-extract" -S "${@/#/--func=}" "$ir" | sed -E 's/, !tbaa ![0-9]+//'
}

# answers <folder> <breaks>: whether the compiled code in the folder does on ordinary inputs what each theorem claims, a line for each.
answers() {
  LEAN_PATH="$1:$lean_path" lean --run "$root/scripts/proof/$2/Breaks.lean" > "$1/answers" || { cat "$1/answers" >&2; return 1; }
}

# public_theorems <file>: the names of its theorems that aren't private.
public_theorems() {
  sed -nE 's/^ *(@\[[^]]*\] *|protected |nonrec )*(theorem|lemma) ([^ :({]+).*/\3/p' "$root/src/toolchain/benchmarks/proof/tools/$1.lean"
}

# claims_hold <breaks>: the shipped code does what every theorem claims, and no theorem of the caller's `proofs` that isn't private goes unasked.
claims_hold() {
  local module name names
  answers "$out/emitted" "$1"
  for module in "${proofs[@]}"; do
    names=$(public_theorems "$module")
    [ -n "$names" ] || { echo "$module has no theorem to ask about" >&2; return 1; }
    for name in $names; do
      grep -q "^$module[.]$name " "$out/emitted/answers" || { echo "$1/Breaks.lean does not ask about $module.$name" >&2; return 1; }
    done
  done
  if grep -v ' true$' "$out/emitted/answers" >&2; then
    echo "the runtime as it ships contradicts these theorems" >&2
    return 1
  fi
}

# replay_claims: Osprey's kernel replays those theorems, a batch for each Lean module. The axioms are pinned: none at all for the theorems in the
# caller's `axiom_free`, `propext` and `Quot.sound` for the others.
replay_claims() {
  local module
  for module in "${proofs[@]}"; do
    local claims=()
    while read -r name _; do
      case " ${axiom_free[*]-} " in
        *" $name "*) claims+=("$name=none") ;;
        *) claims+=("$name=propext, Quot.sound") ;;
      esac
    done < <(grep "^$module[.]" "$out/emitted/answers")
    export_and_replay_batch "$out/emitted" "$module" "$module" "${claims[@]}"
  done
}

# broken <breaks> <object> <fault> <file> <function> <edit> <theorem...>: the runtime's C with one function edited, compiled as it ships. The compiled
# code must contradict each of these theorems on an ordinary input, and Lean must refuse the proofs. `arc_count.h` is what `arc_count.lean` generates.
broken() {
  local breaks=$1 object=$2 fault=$3 file=$4 edit="/$5\\(/,/^}/ { $6; }" dir="$out/mutations/$3" runtime=src/toolchain/compiler/runtime tree theorem
  shift 6
  tree="$dir/tree/$runtime"
  mkdir -p "$tree"
  cp "$root/$runtime"/*.[ch] "$tree/"
  sed -E "$edit" "$root/$runtime/$file" > "$tree/$file"
  if cmp -s "$root/$runtime/$file" "$tree/$file"; then
    echo "the $fault break changed nothing" >&2
    return 1
  fi
  RUNTIME_IR_TREE="$dir/tree" runtime_ir "$cc" "$dir/runtime.ll" "$object"
  functions "$dir/runtime.ll" "${shipped[@]}" > "$dir/emitted.ll"
  translate "$dir/emitted.ll" "$dir"
  if prove_shipped "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  answers "$dir" "$breaks"
  for theorem in "$@"; do
    grep -q "[.]$theorem false$" "$dir/answers" || { echo "$fault leaves $theorem true" >&2; return 1; }
    echo "REJECT $fault at $theorem"
  done
}

# refuse_breaks <breaks> <object> <function...>: every break of the list, and a break for every theorem.
refuse_breaks() {
  local breaks=$1 object=$2 fault file function edit theorems name list="$root/scripts/proof/$1/breaks.txt"
  shift 2
  local shipped=("$@")
  while read -r name _; do
    grep -qE "^[a-z].*[ ]${name#*.}( |$)" "$list" || { echo "nothing in $list breaks $name" >&2; return 1; }
  done < "$out/emitted/answers"
  while IFS='|' read -r fault file function edit theorems; do
    # shellcheck disable=SC2086 # the theorems are words
    spawn broken "$breaks" "$object" "${fault% }" "${file// /}" "${function// /}" "$edit" $theorems
  done < <(grep '^[a-z]' "$list")
  await_all
}
