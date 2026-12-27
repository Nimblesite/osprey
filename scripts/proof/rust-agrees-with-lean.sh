#!/usr/bin/env bash
# [MATH-CODE-RUST-AGREES] Lean runs each definition of SOURCE, the Rust generated from SOURCE runs the same
# inputs, and every answer must be the same line. The generator is not proved: this is the check that what it
# wrote says what Lean says, on the words where 64-bit arithmetic changes its mind. It is a test of those inputs,
# not a proof for all inputs. With PLANT set to a sed script, the generated Rust is changed first and the run
# must FAIL: that shows the comparison can fail.
#   [PLANT=<sed script>] rust-agrees-with-lean.sh FOLDER SOURCE
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="$ROOT/$2"
OUT="$ROOT/target/proof/$1/agree"
ELAN_TOOLCHAIN="$(cat "$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
rm -rf "$OUT" && mkdir -p "$OUT"
cargo run --quiet --manifest-path "$ROOT/src/toolchain/Cargo.toml" -p osprey-lean --example agree -- "$SOURCE" "$OUT"
[ -z "${PLANT:-}" ] || sed -i.bak -E "$PLANT" "$OUT/agree.rs"
# Lean needs every file under its root, so it runs from the repository.
cd "$ROOT"
lean -o "$OUT/$(basename "$SOURCE" .lean).olean" "$SOURCE"
LEAN_PATH="$OUT" lean --run "$OUT/agree.lean" > "$OUT/lean.txt"
cd "$OUT"
# Overflow checks on: an operation the generator failed to spell as wrapping stops the run instead of wrapping.
rustc --edition 2021 -C overflow-checks=on -C opt-level=1 -o agree agree.rs
./agree > rust.txt
lines=$(wc -l < lean.txt | tr -d ' ')
[ "$lines" -gt 0 ] || { echo "FAIL: $2 printed nothing" >&2; exit 1; }
if ! cmp -s lean.txt rust.txt; then
  diff lean.txt rust.txt | head -6 >&2 || true
  echo "FAIL: the Rust generated from $2 does not answer what Lean answers" >&2
  exit 1
fi
echo "ok $2: $lines answers, the generated Rust and Lean agree on every one"
