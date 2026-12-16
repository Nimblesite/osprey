#!/usr/bin/env bash
# Portable bounded parallel job runner for bash 3.2+ (macOS, Linux, Windows MSYS2).
# Usage: source scripts/make/parallel-jobs.sh; run_bg <cmd...>; flush_jobs
OSPREY_BUILD_JOBS=${OSPREY_BUILD_JOBS:-$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)}
_OSPREY_BG_PIDS=()

flush_jobs() {
  local pid rc=0
  for pid in ${_OSPREY_BG_PIDS[@]+"${_OSPREY_BG_PIDS[@]}"}; do
    wait "$pid" || rc=1
  done
  _OSPREY_BG_PIDS=()
  return "$rc"
}

run_bg() {
  "$@" &
  _OSPREY_BG_PIDS+=($!)
  if [ "${#_OSPREY_BG_PIDS[@]}" -ge "$OSPREY_BUILD_JOBS" ]; then
    flush_jobs || return 1
  fi
}
