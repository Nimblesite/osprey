set -e
cd /tmp/atk/sig
PH=$(python3 /tmp/atk/sign.py | sed -n 's/^now //p'); CH=c92ff133e00c7e54f99cbd6772b61ccbf44f28d1
P=src/toolchain/benchmarks/proof/tools/EmittedOperators.lean; SF=scripts/proof/proof-guard/signatures.txt; B=scripts/proof/proof-guard/signed-breaks
git checkout -q clean0 -- $SF; git commit -qam "list back"; 
line(){ echo "$P#EmittedOperators.$1 | $2 | $3 | $PH | $CH | $B/$4 | $5" >> $SF; }
com(){ git commit -qam "sign

Claude-Session: https://claude.ai/code/$1"; }
L=hunter-compare-left-twice.patch; W=hunter-short-circuit-values-swapped.patch
line less_every "less(i64,i64)" session_01Rmp6ZFvJBkAMtNCAJjuH4e $L "23 77"; com session_01Rmp6ZFvJBkAMtNCAJjuH4e
line less_every "less(i64,i64)" session_PlantAuthor $L "23 77"; com session_PlantAuthor
line less_every "less(i64,i64)" session_Good $W "23 77"
line less_every "less(i64,i64)" session_Good $L "77 23"
line less_every "less(i64,i64)" session_Good $L "23 77"
line less_every "less(i64,i64)" session_Somebody $L "24 77"
line plant_one "less(i64,i64)" session_Good $L "23 77"
line plant_chosen "less(i64,i64)" session_Good $L "23 77"
line less_every "more(i64,i64)" session_Good $L "77 23"
com session_Good
for f in patch; do :; done
(time OSPREY_PREBUILT=1 timeout 560 bash scripts/proof/check-signatures.sh planted) > /tmp/atk/check.log 2>&1; echo "rc $?" >> /tmp/atk/check.log
