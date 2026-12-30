#!/bin/bash
# run.sh SEED N : fuzz + compare, strict map order
S=/home/user/osprey; D=/tmp/atk/s$1; rm -rf $D; mkdir -p $D
export ELAN_TOOLCHAIN=leanprover/lean4:v4.25.0
GEN=${GEN:-$S/target/debug/examples/trees}
[ -n "$3" ] && { cp $3 $D/Fz.lean; } || python3 /tmp/atk/fuzz.py $1 $2 $D $GEN
cd $D; { echo "use std::collections::BTreeMap;"; $GEN - Fz.lean; } > generated.rs || exit 9
LEAN_PATH=/tmp/atk/lib2 lean -o Fz.olean Fz.lean > lean.txt 2>&1 || { grep -A6 error lean.txt | head -40; }
printf 'import TreeAgree\nimport Fz\nset_option maxHeartbeats 0\n#tree_agree Fz %s %s to "%s/cases.rs" renaming "-"\n' ${KEYS:-sorted} ${SAMPLES:-25} $D > Ask.lean
LEAN_PATH=$D:/tmp/atk/lib2 lean Ask.lean 2>&1 | head -20
cat generated.rs $S/scripts/proof/tree-agree/harness.rs cases.rs > agree.rs
rustc --edition 2021 -A warnings -C overflow-checks=on -C debuginfo=0 -o agree agree.rs 2> rustc.txt || { grep -c '^error' rustc.txt; grep -A9 '^error' rustc.txt | head -${ERR:-60}; exit 1; }
./agree > answers.txt; echo "exit $?"; grep -v '^ok' answers.txt | cut -c1-400| head -12; tail -1 answers.txt
