cd /tmp/atk/sig
PH=$(python3 /tmp/atk/sign.py | sed -n 's/^now //p'); CH=c92ff133e00c7e54f99cbd6772b61ccbf44f28d1
P=src/toolchain/benchmarks/proof/tools/EmittedOperators.lean; SF=scripts/proof/proof-guard/signatures.txt; B=scripts/proof/proof-guard/signed-breaks
git checkout -q clean0 -- $SF; git commit -qam "list back"
L=hunter-compare-left-twice.patch; W=hunter-short-circuit-values-swapped.patch
one(){ echo "$P#EmittedOperators.less_every | $1 | $2 | $PH | $CH | $B/$3 | $4" >> $SF; git commit -qam "sign

Claude-Session: https://claude.ai/code/$2"; }
one "less(i64,i64)" session_Control $L "23 77"
one "less(i64,i64)" session_OtherBreak $W "23 77"
one "more(i64,i64)" session_OtherFunction $L "77 23"
one "less(i64,i64)" session_NoChange $L "77 23"
echo "$P#EmittedOperators.less_every | less(i64,i64) | session_OldHash | 167d02c4b6c0a4c22c6993f02c10155e37c884e2 | $CH | $B/$L | 23 77" >> $SF; git commit -qam "s session_OldHash"
OSPREY_PREBUILT=1 timeout 560 bash scripts/proof/check-signatures.sh planted > /tmp/atk/check2.log 2>&1; echo "rc $?" >> /tmp/atk/check2.log
