#!/usr/bin/env bash
# Dispatch a GitHub Actions workflow via workflow_dispatch and block until it completes.
# Fails loudly if the run URL cannot be parsed or if the workflow conclusion is not success.
# Usage: scripts/ci/dispatch-workflow.sh <workflow> <label> [gh workflow run args...]
set -euo pipefail

WORKFLOW=${1:?usage: dispatch-workflow.sh <workflow> <label> [gh workflow run args...]}
LABEL=${2:?usage: dispatch-workflow.sh <workflow> <label> [gh workflow run args...]}
shift 2
POLL_SECONDS=${DISPATCH_POLL_SECONDS:-20}

url=$(gh workflow run "$WORKFLOW" "$@" | grep -oE 'https://[^ ]+/actions/runs/[0-9]+')
run=${url##*/}
echo "$LABEL dispatched: $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
while [ "$(gh run view "$run" --json status -q .status)" != completed ]; do sleep "$POLL_SECONDS"; done

conclusion=$(gh run view "$run" --json conclusion -q .conclusion)
echo "$LABEL $conclusion: $url" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
[ "$conclusion" = success ] || { echo "::error title=$LABEL failed::$url concluded $conclusion"; exit 1; }
