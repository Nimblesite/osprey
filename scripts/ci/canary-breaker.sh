#!/usr/bin/env bash
# Exit 0 and say so when canary <name> is tripped in scripts/ci/canary-breaker.txt; exit 1 when it runs.
# Usage: scripts/ci/canary-breaker.sh <name> [REPO-SPLIT-CANARY-BREAKER]
set -euo pipefail
name=${1:?usage: canary-breaker.sh <name>}
line=$(awk -v n="$name" '$1 == n && $1 !~ /^#/' "$(dirname "$0")/canary-breaker.txt")
[ -n "$line" ] || exit 1
echo "BREAKER $name: tripped, skipped (${line#*# })"
