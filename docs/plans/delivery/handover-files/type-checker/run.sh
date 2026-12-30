#!/bin/bash
# usage: run.sh file.osp  -> prints differences between OLD and NEW under gc and arc
NEW=/home/user/osprey/target/debug/osprey
OLD=/usr/local/bin/osprey
f=$1; b=$(basename $f .osp)
for m in gc arc; do
  o=$(OSPREY_ARC_DEBUG=1 timeout 60 $OLD $f --run --quiet --memory=$m 2>&1; echo "rc=$?"); o=$(echo "$o" | grep -v -e peak_live -e "blocks:")
  n=$(OSPREY_ARC_DEBUG=1 timeout 60 $NEW $f --run --quiet --memory=$m 2>&1; echo "rc=$?"); n=$(echo "$n" | grep -v -e peak_live -e "blocks:")
  if [ "$o" != "$n" ]; then echo "### DIFF $b [$m]"; echo "--- old"; echo "$o" | head -${LINES_MAX:-12}; echo "--- new"; echo "$n" | head -${LINES_MAX:-12}; else echo "same $b [$m]: $(echo "$n" | tail -3 | tr '\n' '|')"; fi
done
