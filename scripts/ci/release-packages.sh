#!/usr/bin/env bash
# Publishes every Osprey package whose source changed since the previous release
# tag [PACKAGE-HOSTED-PUBLISH-CI] [PACKAGE-PUBLISH-ON-CHANGE]. Called by release.yml.
# The registry grant accepts only refs/heads/main, so this dispatches
# publish-packages.yml on main and exits non-zero unless that run succeeds.
# Usage: scripts/ci/release-packages.sh <tag>
set -euo pipefail

TAG=${1:?usage: release-packages.sh <tag>}
WORKFLOW=publish-packages.yml
POLL_SECONDS=20

previous=$(git describe --tags --abbrev=0 --match 'v[0-9]*' --exclude '*-*' "$TAG^")
changed=()
for manifest in src/osprey/packages/*/osprey.toml; do
  dir=${manifest%/osprey.toml}
  git diff --quiet "$previous" "$TAG" -- "$dir" || changed+=("$(basename "$dir")")
done

if [ ${#changed[@]} -eq 0 ]; then
  echo "No package changed between $previous and $TAG." | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  exit 0
fi
echo "Packages changed between $previous and $TAG: ${changed[*]}" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"

# The registry only accepts runs on main, so main's packages must BE the tag's:
# otherwise this release would ship code it never tagged.
git fetch --quiet origin main
for name in "${changed[@]}"; do
  git diff --quiet "$TAG" origin/main -- "src/osprey/packages/$name" ||
    { echo "::error title=Packages not released::main has moved past $TAG in src/osprey/packages/$name; tag main's HEAD instead"; exit 1; }
done

url=$(gh workflow run "$WORKFLOW" --ref main -f packages="${changed[*]}" | grep -oE 'https://[^ ]+/actions/runs/[0-9]+')
run=${url##*/}
echo "Publishing in $url"
while [ "$(gh run view "$run" --json status -q .status)" != completed ]; do sleep "$POLL_SECONDS"; done

conclusion=$(gh run view "$run" --json conclusion -q .conclusion)
echo "Package publish $conclusion: $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
[ "$conclusion" = success ] || { echo "::error title=Packages did not publish::$url concluded $conclusion"; exit 1; }

# That run proves each package IT published is live; one it skipped as already
# published must still be in the public catalog, or the release is not shipped.
scripts/ci/package-live.sh wait "$(scripts/ci/package-live.sh baseline "${changed[@]}" | jq -c 'map_values(0)')"
