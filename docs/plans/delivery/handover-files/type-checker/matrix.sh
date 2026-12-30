#!/bin/bash
# usage: matrix.sh dir -> one line per program and memory mode: class
NEW=/home/user/osprey/target/debug/osprey; OLD=/usr/local/bin/osprey
one() { f=$1; b=$(basename $f .osp)
 for m in gc arc; do
  o=$(OSPREY_ARC_DEBUG=1 timeout 60 $OLD $f --run --quiet --no-warnings --memory=$m 2>&1; echo "rc=$?"); o=$(echo "$o" | grep -v -e peak_live -e "blocks:")
  n=$(OSPREY_ARC_DEBUG=1 timeout 60 $NEW $f --run --quiet --no-warnings --memory=$m 2>&1; echo "rc=$?"); n=$(echo "$n" | grep -v -e peak_live -e "blocks:")
  orc=${o##*rc=}; nrc=${n##*rc=}
  if [ "$o" == "$n" ]; then c=same$nrc; elif [ $orc != 0 ] && [ $nrc == 0 ]; then c=NEWLY_OK; elif [ $orc == 0 ] && [ $nrc != 0 ]; then c=NEWLY_REFUSED; elif [ $orc == 0 ]; then c=WRONG_DIFF; else c=msgdiff; fi
  echo "$c $m $b"
  case $c in NEWLY_OK|NEWLY_REFUSED|WRONG_DIFF) printf '%s\n--- new\n%s\n' "$o" "$n" > $(dirname $f)/$b.$m.diff;; esac
 done; }
export -f one; export NEW OLD
ls $1/*.osp | xargs -P 4 -n 1 bash -c 'one "$0"' > $1/results.txt
awk '{print $1}' $1/results.txt | sort | uniq -c
