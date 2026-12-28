#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Downloads URL to FILE for every CI installer.
# Eight retries wait about four minutes in all: GitHub's file server answered 403 for longer than seven (two minutes)
# last, and that cost a whole CI run. It retries every error because the server also answers 403 for a moment, which curl alone takes for a final answer.
# Usage: scripts/ci/fetch.sh FILE URL
set -euo pipefail
exec curl -fsSL --retry 8 --retry-max-time 300 --retry-all-errors -o "$1" "$2"
