#!/bin/bash
D=/tmp/atk/s$1; rm -rf $D; mkdir -p $D
GEN=${GEN:-/home/user/osprey/target/debug/examples/trees}
python3 /tmp/atk/fuzz.py $1 $2 $D $GEN; python3 /tmp/atk/loop.py $D; cp $D/Fz.lean /tmp/atk/k$1.lean
/tmp/atk/run.sh $1 0 /tmp/atk/k$1.lean
