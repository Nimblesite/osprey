#!/bin/bash
# $1 compiler $2 out : seconds of each upstream suite, gc
cd /home/user/flosprey; : > $2
one(){ s=$(date +%s.%N); MEMORIES=gc bash scripts/tests/flutter-upstream-suites.sh $1 --vendored $3 >/tmp/up.$$ 2>&1; e=$?; t=$(echo "$(date +%s.%N)-$s"|bc); echo "$t $3 exit $e $(grep -c 'exceeded' /tmp/up.$$) $(grep -m1 -E '^(PASS|FAIL)' /tmp/up.$$)" >> $2; rm -f /tmp/up.$$; }
export -f one
(cd src/osprey/packages/flosprey_test/tests; ls material/*_test.dart widgets/*_test.dart) | xargs -P 3 -I{} bash -c 'one "$@"' _ $1 $2 {}
