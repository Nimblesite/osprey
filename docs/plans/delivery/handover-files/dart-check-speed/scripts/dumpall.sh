#!/bin/bash
# $1 compiler, $2 label
F=/home/user/flosprey/src/osprey; O=/home/user/osprey
rm -rf /tmp/dumps/$2; mkdir -p /tmp/dumps/$2
one(){ n=$(echo "$2" | tr '/' '_'); ALIAS_DUMP=/tmp/dumps/$3/$n.dump timeout 60 $1 "$2" --check >/tmp/dumps/$3/$n.out 2>&1; }
export -f one
{ echo $F/packages/flosprey/tests; echo $F/packages/go_router/tests; echo $F/examples/flosprey/wonderous/tests
  find $F $O/src/osprey $O/src/toolchain $O/tests $O/examples -name osprey.toml -not -path '*/target/*' 2>/dev/null | xargs grep -l dart 2>/dev/null | xargs -n1 dirname
  find $O/src $F -name '*.dart' -not -path '*/target/*' -not -path '*/vendor/*' 2>/dev/null; } | awk '!s[$0]++' > /tmp/dumps/$2.list
wc -l < /tmp/dumps/$2.list
xargs -a /tmp/dumps/$2.list -P 4 -I{} bash -c 'one "$@"' _ $1 {} $2
cat /tmp/dumps/$2/*.dump | wc -c
