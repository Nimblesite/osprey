#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Downloads URL to FILE for every CI installer.
# Eight retries wait about four minutes in all: GitHub's file server answered 403 for longer than seven (two minutes)
# last, and that cost a whole CI run. It retries every error because the server also answers 403 for a moment, which curl alone takes for a final answer.
# With a SHA256, a download with another hash is refused.
# Usage: scripts/ci/fetch.sh FILE URL [SHA256]
set -euo pipefail
curl -fsSL --retry 8 --retry-max-time 300 --retry-all-errors -o "$1" "$2"
[ -z "${3:-}" ] || {
  # macOS has shasum, and no sha256sum.
  sum=$(if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi)
  [ "${sum%% *}" = "$3" ] || { rm -f "$1"; echo "fetch: $2 has another hash: ${sum%% *}" >&2; exit 1; }
}
