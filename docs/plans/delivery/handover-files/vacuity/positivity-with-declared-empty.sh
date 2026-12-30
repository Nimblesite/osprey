cd /home/user/osprey; T=src/toolchain/benchmarks/proof/tools; root=$PWD
L=$(cd $T && lake env printenv LEAN_PATH); D=/tmp/p/lz/d; rm -rf $D; mkdir -p $D
# compile shipped sources
S=src/toolchain/crates/osprey-types/src
export LEAN_PATH=$D:$L
find src -name sorted_map.lean -not -path '*/target/*' | head
(cd $(dirname $(find src -name sorted_map.lean -not -path '*/target/*'|head -1)) && lean -o $D/sorted_map.olean sorted_map.lean)
lean -o $D/type_rules.olean $S/type_rules.lean
# every declaration of the program is overlooked
python3 - <<'P'
import re
t=open('/home/user/osprey/src/toolchain/crates/osprey-types/src/effect_rows/positivity.lean').read()
a="""  match written.lookup name with
  | some types => types
  | none => []

/-- The declared type that"""
assert a in t
t=t.replace(a,"""  match written.lookup name with
  | some _ => []
  | none => []

/-- The declared type that""")
open('/tmp/p/lz/d/positivity.lean','w').write(t)
P
echo "== declared answers nothing"; (cd $D; lean -o positivity.olean positivity.lean 2>&1 | head -8)
for m in TypeFacts; do lean -o $D/$m.olean $T/$m.lean 2>&1 | grep error; done
lean -o $D/PositivityFacts.olean $T/PositivityFacts.lean 2>&1 | head -20
lean -o $D/PositivityProofs.olean $T/PositivityProofs.lean 2>&1 | grep error | head
ls $D
