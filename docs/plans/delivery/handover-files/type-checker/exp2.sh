#!/bin/bash
# prints per file: mode, name, and output (gc/arc) from NEW, one line
NEW=${NEWBIN:-/home/user/osprey/target/debug/osprey}
f=$1; b=$(basename $f .osp)
for m in gc arc; do
 n=$(OSPREY_ARC_DEBUG=1 timeout 60 $NEW $f --run --quiet --no-warnings --memory=$m 2>&1 | grep -v -e peak_live -e "blocks:" | tr '\n' '|')
 echo "$b $m $n"
done
