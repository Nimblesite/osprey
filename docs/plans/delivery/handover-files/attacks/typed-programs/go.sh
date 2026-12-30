#!/bin/bash
# go.sh COUNT SEED...: four at once
cd /tmp/atk; n=$1; shift
printf '%s\n' "$@" | SAMPLES=${SAMPLES:-10} xargs -P4 -I{} sh -c "timeout 500 python3 fz.py {} $n 2>&1 | cut -c1-900 > o{}; ./cmp.sh {} >> o{} 2>&1"
for s in "$@"; do cat o$s; done
