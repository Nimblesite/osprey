#!/usr/bin/env bash
# Publish every platform VSIX under artifacts/ to one editor store. [EDITOR-VSCODE]
# One upload per VSIX: vsce silently uses only the first when several are globbed
# into a single call. An upload is tried three times, because a store timing out
# once failed v0.42.1's release; --skip-duplicate makes a repeat safe when the
# store accepted the upload and only its answer was lost. A hyphenated tag
# (v1.2.3-rc.1) is a prerelease.
# Usage: scripts/ci/publish-vsix.sh <store name> <publisher command...>
set -euo pipefail

STORE=${1:?usage: publish-vsix.sh <store name> <publisher command...>}
shift
ATTEMPTS=3
RETRY_SECONDS=${PUBLISH_RETRY_SECONDS:-30}

args=(publish --skip-duplicate)
[[ "${GITHUB_REF_NAME:-}" != *-* ]] || args+=(--pre-release)

upload() {
  local vsix=$1 attempt publisher=("${@:2}")
  for ((attempt = 1; attempt <= ATTEMPTS; attempt++)); do
    echo "Publishing $vsix (attempt $attempt)"
    "${publisher[@]}" "${args[@]}" --packagePath "$vsix" && return 0
    echo "::warning::$STORE did not accept $vsix on attempt $attempt of $ATTEMPTS"
    [ "$attempt" -eq "$ATTEMPTS" ] || sleep "$RETRY_SECONDS"
  done
  echo "::error::$STORE refused $vsix after $ATTEMPTS attempts"
  return 1
}

published=0
for vsix in artifacts/*/*.vsix; do
  [ -f "$vsix" ] || continue
  upload "$vsix" "$@"
  published=$((published + 1))
done
[ "$published" -gt 0 ] || { echo "::error::no VSIX artifacts found to publish"; exit 1; }
echo "Published $published VSIX(es) to $STORE"
