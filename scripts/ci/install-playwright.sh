#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Installs the website's pinned Playwright browsers, and the Linux libraries they
# need only when some are missing. Both parts do nothing on a machine that already has them.
# Usage: scripts/ci/install-playwright.sh <chromium|webkit>...
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../src/toolchain/website"

# Reads the missing packages into `missing`. The dry run exits 1 when it lists some; it fails any
# other way when apt has no package lists to look them up in.
find_missing() {
  local report status=0
  missing=()
  report=$(npx playwright install-deps --dry-run "$@" 2>&1) || status=$?
  [ "$status" -ne 0 ] || return 0
  grep -q '^Missing system dependencies' <<< "$report" || { echo "$report" >&2; return 1; }
  mapfile -t missing < <(sed -n 's/^  \([^ ]*\)$/\1/p' <<< "$report")
}

if [ "$(uname -s)" = Linux ]; then
  find_missing "$@" 2>/dev/null || { bash "$here/apt-update.sh"; find_missing "$@"; }
  if [ "${#missing[@]}" -gt 0 ]; then
    bash "$here/apt-prefetch.sh" --no-install-recommends "${missing[@]}"
    npx playwright install-deps "$@"
  fi
fi
npx playwright install "$@"
