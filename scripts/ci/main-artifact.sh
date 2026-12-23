#!/usr/bin/env bash
# Unpacks into DIR the newest artifact called NAME that a run of this repository's own main left [CI-PAGES-ARTIFACT].
# The Actions cache is shared by every pull request and drops what is oldest at 10 GB, so a library built for one
# release was gone by the next; an artifact stays for its retention days. Only main's runs count: a pull request, from
# a fork above all, can leave an artifact of any name.
# Prints "found=true" or "found=false", for $GITHUB_OUTPUT; a missing artifact is not an error, since the caller builds.
# Usage: scripts/ci/main-artifact.sh NAME DIR
set -euo pipefail
name=$1 dir=$2
[ -n "${GITHUB_REPOSITORY:-}" ] || { echo "main-artifact: GITHUB_REPOSITORY is not set" >&2; exit 2; }

newest='[.artifacts[] | select(.expired | not)
  | select(.workflow_run.head_branch == "main" and .workflow_run.head_repository_id == .workflow_run.repository_id)]
  | sort_by(.created_at) | last | .id // empty'
id=$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?per_page=100&name=$name" | jq -r "$newest")
[ -n "$id" ] || { echo "found=false"; exit 0; }

zip=$(mktemp)
trap 'rm -f "$zip"' EXIT
gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$id/zip" >"$zip"
mkdir -p "$dir"
unzip -qo "$zip" -d "$dir"
echo "found=true"
