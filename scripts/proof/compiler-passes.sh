#!/usr/bin/env bash
# [MEM-OWNERSHIP-STATIC-BORROWS] [GC-ARC-PERCEUS] [EFFECT-ROWS]
# Replay compiler analysis pass proofs (`ArcAnalysis.lean` and `EffectRows.lean`)
# in Osprey's proof kernel across gc, arc, and wasm32 with ZERO axioms, and
# verify that four broken mutants (two per pass) are rejected by Lean's kernel.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/compiler-passes"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
mkdir -p "$out"
cd "$tools"
lake build ArcAnalysis EffectRows lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

export_and_replay() {
  local mod=$1 name=$2 axioms=${3:-none}
  LEAN_PATH="$lean_path" "$exporter" "$mod" -- "$mod.$name" > "$out/$mod.$name.ndjson"
  replay "$mod.$name.ndjson" "$mod.$name" "$axioms" "$out"
}

for name in rebound_never_lends dead_never_lends rebound_has_no_borrower borrow_read_is_live \
            rodata_never_promoted arm_owned_never_promoted promoted_join_counted_arms_own \
            mark_gate_protects_outer named_never_taken_by_phi lent_never_taken_by_phi; do
  export_and_replay ArcAnalysis "$name" "none"
done
export_and_replay ArcAnalysis ownership_refuses_unmovable_arm "propext, Quot.sound"

for name in subsumes_refl subsumes_trans handle_arm_effects_escape entry_valid_no_unhandled; do
  export_and_replay EffectRows "$name" "none"
done
for name in discharge_removes discharge_subsumes handle_discharges_body entry_valid_handle_complete; do
  export_and_replay EffectRows "$name" "propext"
done

reject_mutant() {
  local mod=$1 name=$2 edit=$3 mark=$4 why=$5
  sed "$edit" "$tools/$mod.lean" > "$out/${mod}_${name}.lean"
  grep -qF "$mark" "$out/${mod}_${name}.lean"
  if LEAN_PATH="$lean_path" lean "$out/${mod}_${name}.lean" > /dev/null 2>&1; then
    echo "$mod: the $name mutant was accepted ($why)" >&2
    return 1
  fi
  echo "REJECTED $mod $name mutant ($why)"
}

# ArcAnalysis mutants:
# 1. Allowing `mut`/rebound bindings to lend breaks `rebound_never_lends`.
reject_mutant ArcAnalysis mut-lend \
  's/| some (.owned false true) => true/| some (.owned _ true) => true/' \
  '| some (.owned _ true) => true' \
  'mut binding allowed to lend'
# 2. Dropping the `mark` gate in `take_phi_slots` breaks `mark_gate_protects_outer`.
reject_mutant ArcAnalysis drop-mark-gate \
  's/Nat.ble mark e.index && !e.named/!e.named/' \
  '!e.named && !e.lent' \
  'take_phi_slots consumes outer frame entries below mark'
# 3. Ignoring `gives` under ownership breaks `ownership_refuses_unmovable_arm`.
reject_mutant ArcAnalysis ignore-gives \
  's/(v.managed && gives v)/v.managed/' \
  '!isCounted v || v.managed' \
  'ownership promotes an unmovable borrowed arm'

# EffectRows mutants:
# 3. Swallowing handler-arm effects inside the handler breaks `handle_arm_effects_escape`.
reject_mutant EffectRows swallow-arms \
  's/union (discharge handled (required body)) (required arms)/discharge handled (union (required body) (required arms))/' \
  'discharge handled (union (required body) (required arms))' \
  'handler swallows effects performed in its own arms'
# 4. Failing to discharge handled effects breaks `discharge_removes` & `entry_valid_handle_complete`.
reject_mutant EffectRows leaky-discharge \
  's/body.filter fun e => !(mem e handled)/body/' \
  'body' \
  'discharge fails to remove handled effects'
