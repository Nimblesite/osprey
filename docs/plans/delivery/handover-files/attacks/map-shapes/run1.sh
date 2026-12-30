#!/bin/bash
n=$1; D=/tmp/atk/mp/$n; rm -rf $D; mkdir -p $D; cp /tmp/atk/mp/$n.lean $D/Fz.lean; cd $D
S=/home/user/osprey; export ELAN_TOOLCHAIN=leanprover/lean4:v4.25.0
{ echo "use std::collections::BTreeMap;"; $S/target/debug/examples/trees - Fz.lean; } > generated.rs 2> gen.txt; g=$?
LEAN_PATH=/tmp/atk/lib2 lean -o Fz.olean Fz.lean > lean.txt 2>&1; l=$?
if [ $g != 0 ]; then echo "$n: refused (lean $l): $(cut -c1-230 gen.txt|head -1)"; exit; fi
[ $l = 0 ] || { echo "$n: LEAN rejects, generator took it: $(grep error lean.txt|head -1)"; exit; }
printf 'import TreeAgree\nimport Fz\nset_option maxHeartbeats 0\n#tree_agree Fz sorted 60 to "%s/cases.rs" renaming "-"\n' $D > Ask.lean
LEAN_PATH=$D:/tmp/atk/lib2 lean Ask.lean > ask.txt 2>&1
cat generated.rs $S/scripts/proof/tree-agree/harness.rs cases.rs > agree.rs
rustc --edition 2021 -A warnings -o agree agree.rs 2> rustc.txt || { echo "$n: NOT RUST/ASK: $(head -3 ask.txt) $(grep -A4 '^error' rustc.txt | head -6)"; exit; }
./agree > a.txt; echo "$n: rc $? $(tail -1 a.txt | cut -c1-200)"
