#!/usr/bin/env bash
# [MEM-OWNERSHIP-STATIC-VERIFICATION] Check the ledger model in Lean, replay
# every theorem in Osprey's proof kernel under each backend, and require the
# proofs to fail when the model's guards are weakened.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/ownership"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
mkdir -p "$out/mutations"
cd "$tools"
lake build lean4export
lake env lean -DwarningAsError=true --root="$tools" -o "$out/OwnershipLedger.olean" OwnershipLedger.lean
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)
# Each theorem with the axioms its proof term may use: Lean's three standard
# ones at most. A new axiom, `sorryAx` included, fails the comparison.
export_and_replay() {
  local name=$1 axioms=$2 theorem="OwnershipLedger.$1"
  LEAN_PATH="$out:$lean_path" "$exporter" OwnershipLedger -- "$theorem" > "$out/ledger-$name.ndjson"
  replay "ledger-$name.ndjson" "$theorem" "$axioms"
}
# Each theorem exports and replays on its own: run them as bounded parallel jobs.
while read -r name axioms; do
  spawn export_and_replay "$name" "$axioms"
done <<'THEOREMS'
step_preserves propext, Quot.sound
from_empty propext, Quot.sound
lent_pins_owner propext
lent_field_not_freed propext
lent_then_released propext, Quot.sound, Classical.choice
lent_twice_released propext, Quot.sound, Classical.choice
take_moves_owner propext
fold_field_owner propext
append_block_order propext
ffi_copy_bounds propext
ffi_borrow_bounds propext
local_check_ends propext, Quot.sound
taken_field_not_freed propext
take_needs_no_loan propext
taken_freed_once propext, Quot.sound
dead_rejects propext, Quot.sound
edge_frames propext
only_free_kills propext
given_is_gone propext, Quot.sound, Classical.choice
moved_once propext, Quot.sound
join_needs_one_owner propext
borrow_keeps_owner none
retained_text_lower_bound none
read_needs_live propext
one_owner_always propext, Quot.sound
part_outlives_holder propext
take_on_one_path propext, Quot.sound
literal_needs_no_owner propext, Quot.sound
shared_element_refused propext, Quot.sound
capture_leaves_frame propext, Quot.sound
mixed_join_frees_once propext, Quot.sound, Classical.choice
cell_write_frees_old propext, Quot.sound, Classical.choice
lent_element_not_given propext
THEOREMS
await_all
# A model that frees or moves a value while it is lent, or frees through a
# slot that does not own it, must lose its proofs.
mutate() {
  awk -v from="$2" -v to="$3" 'index($0, from) && !done {sub(/if c = owned [a-z]+ then/, to); done = 1} {print} END {exit !done}' \
    OwnershipLedger.lean > "$out/mutations/ledger-$1.lean"
  if lake env lean "$out/mutations/ledger-$1.lean" > "$out/mutations/ledger-$1.log" 2>&1; then
    echo "accepted ledger mutation $1" >&2
    exit 1
  fi
  # The failure must be in the proof of the theorem the mutation violates.
  local first
  first=$(grep -n "^theorem $4 " "$out/mutations/ledger-$1.lean" | cut -d: -f1)
  awk -F: -v first="$first" '/\.lean:[0-9]+:[0-9]+: error:/ && $2 > first && $2 < first + 12 {hit = 1} END {exit !hit}' \
    "$out/mutations/ledger-$1.log"
  echo "REJECT ledger $1 at $4"
}
spawn mutate free-while-lent 'if c = owned owner then some { c with live' \
  'if c.live \&\& c.owners == [owner] then' lent_pins_owner
spawn mutate move-while-lent 'if c = owned source then some (owned destination)' \
  'if c.live \&\& c.owners == [source] then' lent_pins_owner
spawn mutate free-by-any-slot 'if c = owned owner then some { c with live' \
  'if c.live then' taken_field_not_freed
await_all
