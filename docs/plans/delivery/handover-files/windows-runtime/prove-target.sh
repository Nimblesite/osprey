# run.sh <target> <gate> [args]: the gate up to its Lean check of the proofs, with another compiler
set -uo pipefail
R=/home/user/osprey; t=$1 g=$2; shift 2; tag=$g${1:+-$1}${LIST_RULES_PART:+-$LIST_RULES_PART}
W=/tmp/bm/tg/$t/$tag; mkdir -p $W; export OSPREY_PROOF_CLANG=/tmp/bm/tg/$t-cc
sed -E '/^(export_and_replay|reject|spawn_replay|check_rejected|fiber_theorems|for name in|if \[\[ \$part != flat|spawn )/,$d' $R/scripts/proof/$g.sh \
 | sed -E "s|^root=.*|root=$R|; s|^out=\"\\\$root/target/proof/|out=\"$W/|; s|^\"\\\$1\" .*ir_lean\" --compile.*|cp $(cat /tmp/bm/tcodir)/ir_lean \"\$out/ir_lean\"|; s|^set -euo pipefail|set -uo pipefail|" > $W/g.sh
bash $W/g.sh $R/target/release/osprey "$@" > $W/log 2>&1
