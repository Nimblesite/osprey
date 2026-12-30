#!/bin/bash
# all.sh dir bin tag modes...
d=$1; export B=$2; t=$3; shift 3; export MODES="$*"
one(){ f=$1; b=$(basename $f .osp); for m in $MODES; do n=$(OSPREY_ARC_DEBUG=1 timeout 60 $B $f --run --quiet --no-warnings --memory=$m 2>&1 | grep -v -e peak_live -e "blocks:" | tr '\n' '|'); echo "$b $m $n"; done; }
export -f one
ls $d/*.osp | xargs -P $(nproc) -n 1 bash -c 'one "$0"' > $d/$t.txt
wc -l $d/$t.txt
