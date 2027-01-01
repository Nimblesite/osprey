#!/usr/bin/env bash
# [BENCH-RELEASE] Adds the benchmark run that each release measured to this checkout, so the website's /benchmarks
# page lists it. Every release carries its own run as a file named benchmarks-<date>-<cpu>.json.
# Usage: scripts/ci/benchmark-runs.sh OWNER/REPO   (GH_TOKEN must be set)
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=${1:?usage: benchmark-runs.sh OWNER/REPO}
runs=src/toolchain/benchmarks/results/runs
assets=$(gh api --paginate "repos/$repo/releases" \
  --jq '.[].assets[] | select(.name | test("^benchmarks-[a-z0-9-]+[.]json$")) | "\(.name) \(.url)"')
while read -r name url; do
  [ -n "$name" ] || continue
  gh api -H 'Accept: application/octet-stream' "$url" > "$runs/${name#benchmarks-}"
  echo "added ${name#benchmarks-}"
done <<< "$assets"
make -C src/toolchain/benchmarks bench-page
