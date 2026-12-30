f=$1; b=${f%.osp}
for w in N O; do [ $w = N ] && B=/home/user/osprey/target/release/osprey || B=/usr/local/bin/osprey-release
for m in gc arc; do OSPREY_ARC_DEBUG=1 timeout 60 $B $f --run --quiet --no-warnings --memory=$m > $b.$w$m 2>&1; r=$?
 if grep -qE 'cannot compile|error' $b.$w$m; then c=refused; else sed '/peak_live\|blocks:\|exit: 0 live/d' $b.$w$m | cmp -s - $b.exp && c=ok || c=WRONG; fi; echo "$(basename $b) $w $m $c rc=$r"; done; done
