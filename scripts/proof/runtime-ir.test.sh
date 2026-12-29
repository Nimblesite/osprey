#!/usr/bin/env bash
# [IR-LEAN-RELEASE-FLAGS] Fails when `runtime-ir.sh` leaves a flag of an object's
# archive command out, and when a proof gate compiles runtime C without it.
#   runtime-ir.test.sh [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/runtime-ir.sh"
cc=${1:-${OSPREY_PROOF_CLANG:-cc}}
work=$(mktemp -d)
# Whatever stops this script, the runtime's build folder is back where it was. Make writes a new one as soon as it reads its files.
bin="$root/src/toolchain/compiler/bin"
restore() { if [ -d "$work/bin-away" ]; then rm -rf "$bin" && mv "$work/bin-away" "$bin"; fi; }
trap 'restore; rm -rf "$work"' EXIT
trap 'exit 130' INT TERM
failed=0
fail() { printf 'FAIL %s\n' "$1" >&2; failed=1; }

# 1. Every flag of an object's command reaches the compiler. The expected lists are written here by hand, from
#    scripts/make/config.mk and the recipe of `_runtime`: when an object gains a flag, its list gains it too.
printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$@" > "%s/args"\n' "$work" > "$work/cc"
chmod +x "$work/cc"
# reaches <object> <source> <flag...>: the fake compiler got each flag and the object's source.
reaches() {
  local object=$1 source=$2 flag
  shift 2
  runtime_ir "$work/cc" "$work/none.ll" "$object" -DEXTRA
  for flag in "$@" "$source" -S -emit-llvm -DEXTRA; do
    grep -qxF -- "$flag" "$work/args" || fail "$object: the compiler never got $flag"
  done
  grep -qxF -- -c "$work/args" && fail "$object: the compiler got -c, so it wrote an object and no IR"
  grep -qxF -- "$RUNTIME_IR_INLINING_OFF" "$work/args" && fail "$object: inlining went off without the gate asking"
  return 0
}
hardened=(-fPIC -O2 -fno-omit-frame-pointer -D_FORTIFY_SOURCE=2 -fstack-protector-strong
  -fsanitize=signed-integer-overflow -fsanitize-trap=signed-integer-overflow -D_GNU_SOURCE)
reaches bin/memory_arc.o runtime/memory_arc.c "${hardened[@]}" -std=c11
reaches bin/memory_ownership.o runtime/memory_ownership.c "${hardened[@]}" -std=c11
reaches bin/list_runtime.o runtime/list_runtime.c "${hardened[@]}" -std=c11
reaches bin/arc/list_runtime.o runtime/list_runtime.c "${hardened[@]}" -std=c11 runtime/osp_arc_shim.h
reaches bin/file_runtime.o runtime/file_runtime.c "${hardened[@]}"
reaches bin/system_runtime.o runtime/system_runtime.c "${hardened[@]}"
# The fiber runtime ships without the overflow trap, the fortified calls and the stack protector.
reaches bin/fiber_runtime.o runtime/fiber_runtime.c -fPIC -O2 -fno-omit-frame-pointer -std=c11 -D_GNU_SOURCE
grep -qF -- -fsanitize "$work/args" && fail "bin/fiber_runtime.o: the gate added a trap the archive does not have"
if runtime_ir "$work/cc" "$work/none.ll" bin/no_such_object.o 2> /dev/null; then fail "an object the archives do not hold was compiled"; fi

# 2. The flags show in real IR: a probe that only compiles under the hardened command, and whose IR carries the
#    overflow trap, the stack protector and the frame chain.
cat > "$work/probe.c" <<'PROBE'
#if !defined(_GNU_SOURCE) || _FORTIFY_SOURCE != 2 || __STDC_VERSION__ != 201112L || !defined(__PIC__) || !defined(__OPTIMIZE__)
#error "runtime-ir.sh dropped an archive flag"
#endif
int probe(int word);
int probe(int word) { return word + 1; }
PROBE
# shellcheck disable=SC2046 # one word per line
"$cc" -S -emit-llvm $(runtime_object_command bin/memory_arc.o | grep -vx runtime/memory_arc.c) "$work/probe.c" -o "$work/probe.ll"
for mark in 'llvm.sadd.with.overflow.i32' 'sspstrong' '"frame-pointer"=' 'llvm.ubsantrap'; do
  grep -qF -- "$mark" "$work/probe.ll" || fail "the probe's IR has no $mark"
done

# 3. The command is found whatever is built: with a rebuild due, with the archives up to date, and with none.
state() { runtime_object_command bin/memory_arc.o > /dev/null 2>&1 || fail "no command for bin/memory_arc.o with $1"; }
state "the tree as it stands"
if [ -d "$bin" ]; then
  mv "$bin" "$work/bin-away"
  state "no runtime built"
  restore
fi
if [ -f "$bin/.native-runtime.stamp" ]; then
  cp -p "$bin/.native-runtime.stamp" "$work/stamp"
  touch "$bin/.native-runtime.stamp"
  state "the runtime up to date"
  touch -r "$work/stamp" "$bin/.native-runtime.stamp"
fi

# 4. Asking for a command writes nothing: gates copy the runtime's folder while others ask, and a generated header
#    that is written meanwhile leaves the copy without a file it has listed.
generated="$bin/.runtime-generated.mk"
echo "# not written again" >> "$generated"
runtime_object_command bin/memory_arc.o > /dev/null || fail "no command for bin/memory_arc.o with the headers current"
grep -qx '# not written again' "$generated" || fail "asking for the command of an object wrote the generated headers again"
sed -i.bak '/^# not written again$/d' "$generated" && rm -f "$generated.bak"

# 5. No gate turns C into IR by itself.
while IFS= read -r script; do
  case "$(basename "$script")" in runtime-ir.sh|runtime-ir.test.sh) continue ;; esac
  grep -qF -- '-emit-llvm' "$script" && fail "$(basename "$script") compiles C to IR without runtime-ir.sh"
done < <(find "$root/scripts/proof" -maxdepth 1 -name '*.sh')

# 6. A theorem that nobody asks about fails the gate: one alone, a whole file of them, and a file that has none.
asked="$work/asked"
mkdir -p "$asked/src/toolchain/benchmarks/proof/tools" "$work/emitted"
printf 'theorem a : True := trivial\n@[simp] theorem b : True := trivial\nprivate theorem hidden : True := trivial\n' \
  > "$asked/src/toolchain/benchmarks/proof/tools/One.lean"
printf 'theorem c : True := trivial\n' > "$asked/src/toolchain/benchmarks/proof/tools/Two.lean"
printf 'def nothing := 0\n' > "$asked/src/toolchain/benchmarks/proof/tools/Three.lean"
# asked_about <answers> <file...>: claims_hold over these files, when the breaks give these answers.
asked_about() (
  root=$asked out=$work given=$1
  shift
  proofs=("$@")
  answers() { printf '%b' "$given" > "$1/answers"; }
  claims_hold breaks 2> /dev/null
)
asked_about 'One.a true\nOne.b true\nTwo.c true\n' One Two || fail "claims_hold refuses files whose theorems are all asked about"
asked_about 'One.a true\nTwo.c true\n' One Two && fail "claims_hold lets a theorem through that nobody asks about"
asked_about 'One.a true\nOne.b true\n' One Two && fail "claims_hold lets a whole file through that nobody asks about"
asked_about 'One.a true\nOne.b true\nTwo.c false\n' One Two && fail "claims_hold lets a false answer through"
asked_about 'One.a true\nOne.b true\n' One Three && fail "claims_hold lets a file without theorems through"

[ "$failed" = 0 ] && echo "ok runtime-ir: each runtime proof gate compiles its object as the archive does"
exit "$failed"
