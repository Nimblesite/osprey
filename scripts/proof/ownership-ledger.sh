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
dead_rejects propext, Quot.sound
only_free_kills propext
read_needs_live propext
THEOREMS
await_all
# A model that frees through a slot that does not own the value, or reads a
# freed one, must lose its proofs.
mutate() {
  mutate_lean OwnershipLedger.lean "$2" "$out/mutations/ledger-$1.lean"
  if lake env lean "$out/mutations/ledger-$1.lean" > "$out/mutations/ledger-$1.log" 2>&1; then
    echo "accepted ledger mutation $1" >&2
    exit 1
  fi
  rejected_at "$out/mutations/ledger-$1.lean" "$3" "$out/mutations/ledger-$1.log"
  echo "REJECT ledger $1 at $3"
}
spawn mutate free-by-any-slot 's/if c = owned owner then some { c with/if c.live then some { c with/' only_free_kills
spawn mutate read-after-free 's/if c.live && c.owners.contains slot/if c.owners.contains slot/' read_needs_live
await_all
