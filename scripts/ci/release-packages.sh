#!/usr/bin/env bash
# Every release ships every Osprey package that changed since ITS OWN last
# successful publish, and only those [PACKAGE-HOSTED-PUBLISH-CI]
# [PACKAGE-PUBLISH-ON-CHANGE]. Called by release.yml.
# It offers every publishable package to publish-packages.yml, whose plan skips each one
# unchanged since its last successful publish run. Measuring "changed" per package,
# not since the previous tag, means a package that missed a release (v0.41.0
# shipped none of its 32) goes out on the next one instead of being forgotten.
# The registry grant accepts only refs/heads/main, so the run is dispatched on
# main; it fails unless every package it publishes is live in the public catalog.
# Afterwards every package must be in that catalog, or this release fails.
# Usage: scripts/ci/release-packages.sh <tag>
set -euo pipefail

TAG=${1:?usage: release-packages.sh <tag>}
WORKFLOW=publish-packages.yml
POLL_SECONDS=20

# Every package except those src/osprey/packages/unpublished.txt holds back.
packages=()
for manifest in src/osprey/packages/*/osprey.toml; do
  dir=${manifest%/osprey.toml}
  grep -qxF "${dir##*/}" src/osprey/packages/unpublished.txt || packages+=("${dir##*/}")
done

# Main's packages must BE the tag's, or this release would ship code it never tagged.
git fetch --quiet origin main
git diff --quiet "$TAG" origin/main -- src/osprey/packages ||
  { echo "::error title=Packages not released::main has moved past $TAG in src/osprey/packages; tag main's HEAD instead"; exit 1; }

url=$(gh workflow run "$WORKFLOW" --ref main -f packages="${packages[*]}" | grep -oE 'https://[^ ]+/actions/runs/[0-9]+')
run=${url##*/}
echo "Publishing every package changed since its last publish in $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
while [ "$(gh run view "$run" --json status -q .status)" != completed ]; do sleep "$POLL_SECONDS"; done

conclusion=$(gh run view "$run" --json conclusion -q .conclusion)
echo "Package publish $conclusion: $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
[ "$conclusion" = success ] || { echo "::error title=Packages did not publish::$url concluded $conclusion"; exit 1; }

# A package the run skipped as unchanged must still be live from its earlier publish.
scripts/ci/package-live.sh wait "$(scripts/ci/package-live.sh baseline "${packages[@]}" | jq -c 'map_values(0)')"
