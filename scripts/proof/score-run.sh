#!/usr/bin/env bash
# [PROOF-COVERAGE-ONE-RUN] One complete run of the score tool, from zero: it deletes every piece of evidence, builds and
# questions every proof itself, breaks the code each is about, works out the type of every theorem and measures. It reads no
# result of a proof gate. If any step fails, or the code changes meanwhile, there is no score.
#   score-run.sh OSPREY REPORT_FOLDER
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
osprey=$1 reports=$2
export MLIR_BIN=${MLIR_BIN:?the LLVM tools}
cd "$root/scripts/proof"
bash run-id.sh --start
ir_lean="$root/target/proof/compiled/ir_lean"
mkdir -p "$root/target/proof/compiled"
(cd "$root/src/toolchain/benchmarks/proof/tools" && ELAN_TOOLCHAIN=$(cat lean-toolchain) lake build LlvmSubset)
"$osprey" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$ir_lean"
bash release-ir.sh
bash compiled-proofs.sh "$osprey" "$ir_lean"
bash source-proof-check.sh
bash signed-breaks.sh
bash compiled-proofs.sh --break "$ir_lean"
"$root/target/release/proof-coverage" --repo "$root" repo --osprey "$osprey" --ir-lean "$ir_lean" --mlir-bin "$MLIR_BIN" --out "$reports" > /dev/null
bash run-id.sh --check
