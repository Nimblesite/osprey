P=/home/user/flosprey/src/osprey/packages
t(){ s=$(date +%s.%N); timeout 60 ${C:-/tmp/fast2/release/osprey} $P/$1 --check >/tmp/t.out.$2 2>&1; r=$?; echo "$2 exit $r $(echo "$(date +%s.%N)-$s"|bc|cut -c1-6) lines $(grep -vc '^SCAN\|^RUNANY\|^OUTER' /tmp/t.out.$2) scans $(grep -c ^SCAN /tmp/t.out.$2)"; }
t flosprey/lib/src/material/menu_anchor.dart menu & t flosprey/lib/src/rendering/proxy_box.dart proxy & t flosprey/lib/src/rendering/object.dart object & wait
t flosprey/tests flosprey & t go_router/tests go_router & wait
