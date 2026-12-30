#!/bin/bash
# cmp.sh SEED: compare what is left with Lean
D=/tmp/atk/r$1; cd $D; export ELAN_TOOLCHAIN=leanprover/lean4:v4.25.0 LEAN_PATH=$D:/tmp/atk/lib
{ echo "use std::collections::BTreeMap;"; ${GEN:-/tmp/atk/trees} - Fz.lean; } > generated.rs || exit 9
lean -o Fz.olean Fz.lean > lean.txt || { head -20 lean.txt; exit 1; }
printf 'import TreeAgree\nimport Fz\nset_option maxHeartbeats 0\n#tree_agree Fz sorted %s to "%s/cases.rs" renaming "-"\n' ${SAMPLES:-20} $D > Ask.lean
lean Ask.lean 2>&1 | head -20
cat generated.rs /home/user/osprey/scripts/proof/tree-agree/harness.rs cases.rs > agree.rs
rustc --edition 2021 -A warnings -C debuginfo=0 -o agree agree.rs 2> rustc.txt || { grep -A9 '^error' rustc.txt | head -40; exit 1; }
./agree > answers.txt; grep -v '^ok' answers.txt | cut -c1-500 | head -20
