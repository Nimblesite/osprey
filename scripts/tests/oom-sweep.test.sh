#!/usr/bin/env bash
# [MEM-REFUSED-STOP] A compiled program whose heap refuses a block ends with
# status 71. It never writes through NULL (a segmentation fault, status 139)
# and never carries on. Each program in oom-sweep/ is run under ARC and
# ownership with malloc failing from call N onwards, for 39 values of N, and
# under GC with the address space capped.
#   oom-sweep.test.sh <osprey>
# Linux only: the failing malloc is preloaded with LD_PRELOAD.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
here="$root/scripts/tests/oom-sweep"
out="$root/target/oom-sweep"
if [ "$(uname -s)" != Linux ]; then
  echo "oom-sweep: NOT RUN on $(uname -s): it needs LD_PRELOAD"
  exit 0
fi
mkdir -p "$out"
"${CC:-cc}" -shared -fPIC -o "$out/fail_malloc.so" "$here/fail_malloc.c" -ldl
points="$(seq 1 10) 12 15 20 25 30 $(seq 20000 20023)"
runs=0
bad=0

# One run that must end with the memory status.
stopped() {
  local label=$1 status=0
  shift
  "$@" > "$out/last.out" 2> "$out/last.err" || status=$?
  runs=$((runs + 1))
  if [ "$status" != 71 ]; then
    echo "FAIL $label: status $status, expected 71: $(head -c 120 "$out/last.err")"
    bad=$((bad + 1))
  fi
}

for source in "$here"/*.osp; do
  name=$(basename "$source" .osp)
  for memory in arc ownership gc; do
    "$1" "$source" --compile --no-warnings --memory="$memory" -o "$out/$name.$memory" > /dev/null
  done
  for memory in arc ownership; do
    for at in $points; do
      stopped "$name $memory malloc fails from call $at" \
        env FAIL_AT="$at" LD_PRELOAD="$out/fail_malloc.so" "$out/$name.$memory"
    done
  done
  stopped "$name gc under a 200 MB address space" bash -c "ulimit -v 200000; exec '$out/$name.gc'"
done
echo "oom-sweep: $runs runs, $bad failed"
[ "$bad" = 0 ] && [ "$runs" = 395 ]
