# usage: run.sh name lang suffix generator... ; root = packages dir
n=$1 lang=$2 suf=$3; shift 3
rm -rf /tmp/mk/out-$n
cd /tmp/mk
OSP=${OSP:-/usr/local/bin/osprey}
cat > /tmp/mk/test-$n.sh <<T
out=\$(mktemp); $OSP test $n/tests --quiet > \$out 2>/dev/null; rc=\$?
[ \$rc = 0 ] && diff -q <(head -n -1 \$out) $n/tests/expected_output.txt >/dev/null; r=\$?; [ \$rc = 0 ] || r=1; rm -f \$out; exit \$r
T
( time /tmp/mk/mutantkit run /home/user/osprey/src/osprey/packages /tmp/mk/out-$n $lang $suf --source $n/src --jobs ${J:-4} --max-compile-error 95 "$@" --build $OSP $n/tests --check --quiet --test bash /tmp/mk/test-$n.sh ) > /tmp/mk/$n.log 2>&1
grep -v SURVIVED /tmp/mk/$n.log
