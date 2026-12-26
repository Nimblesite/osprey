#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Downloads URL to FILE for every CI installer.
# Seven retries wait about two minutes in all: GitHub's file server once answered 503 for longer than three (7 s)
# last. It retries every error because the server also answers 403 for a moment, which curl alone takes for a final answer.
# Usage: scripts/ci/fetch.sh FILE URL
set -euo pipefail
exec curl -fsSL --retry 7 --retry-max-time 180 --retry-all-errors -o "$1" "$2"
