#!/usr/bin/env bash
# [IR-LEAN-DIFFERENTIAL] Hold the word semantics of LlvmSubset, which every
# theorem about emitted code runs on, to LLVM's own. LlvmTable.lean prints about
# 260,000 small functions, each with one operation on constants and the answer
# the model gives. LLVM's constant folder has to agree with every one, and has
# to disagree with each version of the semantics that has one mistake planted in
# it. Osprey's kernel replays the theorems that carry the table to every word.
#   llvm-table.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/llvm-table"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
cd "$tools"
# The audit after this gate looks at every module of the library, and the library does not import LlvmSubset.Counts, LlvmSubset.Words, LlvmSubset.Placed or LlvmSubset.Given.
lake build LlvmSubset LlvmSubset.Counts LlvmSubset.Words LlvmSubset.Placed LlvmSubset.Given lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)
# Lean's interpreter follows a remainder of two doubles through thousands of calls.
ulimit -s unlimited 2> /dev/null || ulimit -s "$(ulimit -H -s)"

# ask <folder> <lean path> <table> <part>: what LLVM folds one part of the table to,
# and one line for each function whose answer is not the model's.
ask() {
  LEAN_PATH=$2 lean --run "$3" "$4" > "$1/$4.ll" || { grep -m 20 'error' "$1/$4.ll" >&2; return 1; }
  "$mlir_bin/opt" -S -passes=instsimplify "$1/$4.ll" -o "$1/$4.folded.ll"
  awk '
    /^define / { name = $0; sub(/^define [^"]*"/, "", name); sub(/"\(\).*$/, "", name); asked++ }
    /^  ret / { if (name ~ /= poison$/ ? $3 == "poison" : $0 == "  ret i1 true") agreed++; else print "DISAGREE " name ", LLVM:" $0 }
    END { print "asked " asked + 0 ", agreed " agreed + 0 }
  ' "$1/$4.folded.ll" > "$1/$4.answers"
}

# agree <part> <least number of cases>: LLVM gives the model's answer every time.
agree() {
  ask "$out/cases" "$lean_path" LlvmTable.lean "$1"
  local printed summary
  printed=$(grep -c '^define ' "$out/cases/$1.ll")
  summary=$(tail -n 1 "$out/cases/$1.answers")
  if (( printed < $2 )) || [[ $summary != "asked $printed, agreed $printed" ]]; then
    grep -m 20 DISAGREE "$out/cases/$1.answers" >&2 || true
    echo "$1: LLVM and the Lean semantics differ ($printed cases printed, at least $2 wanted, $summary)" >&2
    return 1
  fi
  echo "AGREE $1: LLVM gives the model's answer in $printed cases"
}

# reject <fault> <file> <edit> <part> <case>: the same table under a semantics with
# one mistake planted in it. LLVM must contradict it at the case named. The table's
# theorems are cut off, because they can catch the mistake before LLVM is asked.
reject() {
  local fault=$1 file=$2 edit=$3 part=$4 case=$5 dir="$out/mutations/$1" module from
  rm -rf "$dir" && mkdir -p "$dir/LlvmSubset"
  ln -s "$tools/.lake/build/lib/lean/LlvmSubset/"*.olean "$dir/LlvmSubset/"
  mutate_lean "LlvmSubset/$file" "$edit" "$dir/LlvmSubset/$file" || { echo "the $fault mutation changed nothing" >&2; return 1; }
  mutate_lean LlvmTable.lean "/^\/-! ### From the table's words to every word/,\$d" "$dir/LlvmTable.lean"
  for module in Float64 Compute; do
    from=$tools
    if [[ $module.lean == "$file" ]]; then from=$dir; elif [[ $module == Float64 ]]; then continue; fi
    rm "$dir/LlvmSubset/$module.olean"
    LEAN_PATH="$dir:$lean_path" lean --root="$from" -o "$dir/LlvmSubset/$module.olean" "$from/LlvmSubset/$module.lean" > "$dir/$module.log" \
      || { cat "$dir/$module.log" >&2; return 1; }
  done
  ask "$dir" "$dir:$lean_path" "$dir/LlvmTable.lean" "$part"
  if ! grep -qF "DISAGREE $case =" "$dir/$part.answers"; then
    echo "LLVM did not contradict $fault at $case" >&2
    return 1
  fi
  echo "REJECT $fault at $case"
}

mkdir -p "$out/cases" "$out/emitted" "$out/mutations"
spawn agree sum 20000
spawn agree divide 10000
spawn agree bits 15000
spawn agree shift 15000
spawn agree order 20000
spawn agree compare 50000
spawn agree overflow 30000
spawn agree promise 60000
spawn agree cast 5000
spawn agree address 250
spawn agree float 11000

# 1. The one division whose answer does not fit, answered.
spawn reject srem-min-guard Compute.lean '/^def signedRem /,/^\/--/ s/intEq b 0 || (.*) then/intEq b 0 then/' divide 'srem i8 -128, -1'
# 2. A shift to the right that rounds towards zero.
spawn reject ashr-to-zero Compute.lean 's/(Int.negSucc (quotientAt bits u d))/(Int.negOfNat (quotientAt bits (u + 1) d))/' shift 'ashr i8 -5, 1'
# 3. A shift by the whole width, answered.
spawn reject shl-whole-width Compute.lean '/^def shiftLeftBits /,/^\/--/ s/intLe (Int.ofNat bits) b/intLt (Int.ofNat bits) b/' shift 'shl i8 1, 8'
# 4. Bit operations that stop after 64 bits, as they did.
spawn reject bits-past-64 Compute.lean 's/if Nat.ble bits 64 then 64 else bits/64/' bits 'and i128 -1, -1'
# 5. An unsigned maximum that reads the sign.
spawn reject umax-signed Compute.lean '/| .umax =>/,/| .umin =>/ s/unsigned/asSigned/' order 'call i8 @llvm.umax.i8(i8 -1, i8 0)'
# 6. An unsigned comparison that reads the sign.
spawn reject ult-signed Compute.lean '/| .ult, .int a/ s/unsigned/asSigned/g' compare 'icmp ult i8 -1, 0'
# 7. An overflow that is not reported.
spawn reject overflow-hidden Compute.lean 's/\[!fitsSigned bits exact\]/[false]/' overflow 'sadd.with.overflow i8 127, 1 over'
# 8. `nuw` ignored.
spawn reject nuw-ignored Compute.lean "s/(!unsigned' || keeps .*) then/true then/" promise 'add nuw i8 -1, 1'
# 9. `disjoint` ignored.
spawn reject disjoint-ignored Compute.lean 's/if intEq shared 0 then/if true then/' promise 'or disjoint i8 3, 1'
# 10. `samesign` ignored.
spawn reject samesign-ignored Compute.lean 's/if intLt (asSigned bits a) 0 == intLt (asSigned bits b) 0 then/if true then/' promise 'samesign i8 -1, 1'
# 11. The end of a range taken for one of its words.
spawn reject range-end-inside Compute.lean 's/let before := intLt/let before := intLe/' promise 'range(i8 0, 3) 3'
# 12. A narrow number that keeps its sign when it becomes an address, as it did.
spawn reject address-signed Compute.lean 's/| .inttoptr => if Nat.beq source.bits 64 .*/| .inttoptr => v/' cast 'inttoptr i32 -1 to ptr'
# 13. The first index of an address counted in bytes.
spawn reject index-in-bytes Compute.lean 's/first.toNat \* ty.size/first.toNat/' address 'getelementptr i16, i64 1'
# 18. A step back taken forwards.
spawn reject back-step-forwards Compute.lean 's/(n - ((-first).toNat/(n + ((-first).toNat/' address 'getelementptr i64, i64 -1 from 4096'
# 14. The two zeros unequal.
spawn reject zeros-unequal Float64.lean '/| .oeq =>/ s/(f64IsZeroMag ma && f64IsZeroMag mb) || //' float 'fcmp oeq 0, -9223372036854775808'
# 15. A remainder of zero without the sign of the number divided.
spawn reject zero-remainder-sign Float64.lean 's/then (if sa then f64SignBit else 0)/then 0/' float 'frem -4616189618054758400, 4607182418800017408'
# 16. A division that reads the sign.
spawn reject udiv-signed Compute.lean '/^def unsignedDivide /,/^\/--/ s/unsigned bits lhs/asSigned bits lhs/' divide 'udiv i8 -128, 3'
# 17. An unsigned sum that stops one short of the greatest number.
spawn reject uadd-short Compute.lean '/^def unsignedAddSat /,/^\/--/ s/(whole - 1)/(whole - 2)/' sum 'call i8 @llvm.uadd.sat.i8(i8 -1, i8 1)'
await_all

# From the words of the table to every word.
LEAN_PATH="$lean_path" lean -DwarningAsError=true -o "$out/emitted/LlvmTable.olean" LlvmTable.lean
spawn_replay_chunks "$out/emitted" LlvmTable every_word 5 \
  "LlvmTable.wrap_one=propext, Quot.sound" \
  "LlvmTable.wrap_balances=propext, Quot.sound" \
  LlvmTable.add_adds=propext \
  LlvmTable.sub_subtracts=propext \
  LlvmTable.mul_multiplies=none \
  LlvmTable.divides_passes=propext \
  "LlvmTable.sdiv_truncates=propext, Quot.sound" \
  "LlvmTable.srem_keeps_sign=propext, Quot.sound" \
  "LlvmTable.udiv_divides=propext, Quot.sound" \
  "LlvmTable.urem_leaves=propext, Quot.sound" \
  "LlvmTable.unsigned_nonneg=propext, Quot.sound" \
  "LlvmTable.shift_passes=propext, Quot.sound" \
  "LlvmTable.lshr_divides=propext, Quot.sound" \
  "LlvmTable.ashr_floors=propext, Quot.sound" \
  LlvmTable.slt_compares=propext \
  LlvmTable.sle_compares=propext
await_all
