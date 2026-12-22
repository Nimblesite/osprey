#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Installs the website's pinned Playwright browsers, and the Linux libraries they
# need only when some are missing. Both parts do nothing on a machine that already has them.
# Usage: scripts/ci/install-playwright.sh <chromium|webkit>...
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../src/toolchain/website"

if [ "$(uname -s)" = Linux ]; then
  # The dry run exits 1 when it lists missing packages; any other failure stops the script.
  status=0
  report=$(npx playwright install-deps --dry-run "$@") || status=$?
  if [ "$status" -ne 0 ]; then
    grep -q '^Missing system dependencies' <<< "$report" || { echo "$report" >&2; exit "$status"; }
    mapfile -t missing < <(sed -n 's/^  \([^ ]*\)$/\1/p' <<< "$report")
    bash "$here/apt-update.sh"
    bash "$here/apt-prefetch.sh" --no-install-recommends "${missing[@]}"
    npx playwright install-deps "$@"
  fi
fi
npx playwright install "$@"
