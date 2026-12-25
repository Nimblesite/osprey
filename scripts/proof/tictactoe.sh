#!/usr/bin/env bash
# [PROOF-TICTACTOE] The tic-tac-toe film says the Lean and Osprey kernels both
# check that the strategy never loses. Lean compiles `TicTacToe.lean`, Osprey's
# proof kernel replays its theorems under gc, arc and wasm32, and a strategy
# with a wrong partner square must lose its proof.
#   tictactoe.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/tictactoe"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
mkdir -p "$out"
cd "$tools"
lake build TicTacToe lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

export_and_replay_batch "$out" TicTacToe TicTacToe \
  "TicTacToe.o_never_wins=propext, Quot.sound" \
  "TicTacToe.never_loses=propext, Quot.sound"

mutant="$out/TicTacToe_wrong-partner.lean"
mutate_lean TicTacToe.lean 's/| 0 => 1 | 1 => 0/| 0 => 5 | 1 => 6/' "$mutant"
if LEAN_PATH="$lean_path" lean "$mutant" > "$mutant.log" 2>&1; then
  echo "the wrong-partner strategy was accepted" >&2
  exit 1
fi
rejected_at "$mutant" cover "$mutant.log"
echo "REJECTED wrong-partner strategy at cover"
