#!/bin/bash
NEW=/home/user/osprey/target/debug/osprey; OLD=/usr/local/bin/osprey
f=$1; d=$(dirname $f)
for m in gc arc; do
  o=$(cd $d && OSPREY_ARC_DEBUG=1 timeout 20 $OLD $f --run --quiet --no-warnings --memory=$m </dev/null 2>&1; echo "rc=$?"); o=$(echo "$o" | grep -v -e peak_live -e "blocks:")
  n=$(cd $d && OSPREY_ARC_DEBUG=1 timeout 20 $NEW $f --run --quiet --no-warnings --memory=$m </dev/null 2>&1; echo "rc=$?"); n=$(echo "$n" | grep -v -e peak_live -e "blocks:")
  orc=${o##*rc=}; nrc=${n##*rc=}
  if [ "$o" == "$n" ]; then c=same; elif [ $orc != 0 ] && [ $nrc == 0 ]; then c=NEWLY_OK; elif [ $orc == 0 ] && [ $nrc != 0 ]; then c=NEWLY_FAIL; elif [ $orc == 0 ]; then c=OUT_DIFF; else c=msgdiff; fi
  echo "$c $m $f"
  case $c in NEWLY_FAIL|OUT_DIFF) k=/tmp/atk/corpus/$(echo $f | tr '/' '_').$m.diff; diff <(echo "$o") <(echo "$n") | head -30 > $k;; esac
done
