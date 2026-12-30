cd /tmp/atk/dup2; for m in arc gc; do timeout 60 /tmp/atk/sig/target/release/osprey $1.osp --run --no-warnings --memory=$m > $1.$m 2>&1; echo "rc $?" >> $1.$m; done
echo "== $1: $(tail -4 $1.arc | cut -c1-210)"; cmp -s $1.arc $1.gc || echo "   GC DIFFERS: $(tail -3 $1.gc | cut -c1-200)"
