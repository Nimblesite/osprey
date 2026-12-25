#!/usr/bin/env bash
# [OVERWATCH-CI-GATE] Scans a folder and fails when a function decides on the
# data of its own tests. The GitHub action runs this, and so can anyone by hand.
# Each setting is an environment variable named after an input of action.yml.
#
# The index is always built anew: one that came with the checkout could hide a
# finding. A pull request is read as a whole, because a test in any file can be
# the evidence, and reported on for the files it changes.
set -euo pipefail

root="${OVERWATCH_PATH:-.}"
diff_only="${OVERWATCH_DIFF_ONLY:-auto}"
base="${OVERWATCH_BASE_REF:-}"
json="${OVERWATCH_JSON_FILE:-target/overwatch.json}"
sarif="${OVERWATCH_SARIF_FILE:-target/overwatch.sarif}"

stop() {
  echo "overwatch gate: $*" >&2
  exit 2
}

binary="${OVERWATCH_BIN:-$(command -v overwatch || true)}"
[[ -n "$binary" && -x "$binary" ]] || stop "there is no overwatch program at '$binary'. Name it in OVERWATCH_BIN"

if [[ "$diff_only" == auto ]]; then
  diff_only=false
  if [[ "${GITHUB_EVENT_NAME:-}" == pull_request ]]; then diff_only=true; fi
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$(dirname "$json")" "$(dirname "$sarif")"

args=(scan "$root" --rebuild
  --fail-on "${OVERWATCH_FAIL_ON:-suspect}" --fail-over "${OVERWATCH_FAIL_OVER:-0}"
  --json "$json" --sarif "$sarif" --summary "$work/summary.md" --outputs "$work/outputs")
if [[ -n "${OVERWATCH_CONFIG:-}" ]]; then args+=(--config "$OVERWATCH_CONFIG"); fi
if [[ -n "${OVERWATCH_JUDGE:-}" ]]; then args+=(--judge "$OVERWATCH_JUDGE"); fi
if [[ "${OVERWATCH_ANNOTATIONS:-false}" == true ]]; then args+=(--gha-annotations); fi

case "$diff_only" in
  false) ;;
  true)
    [[ -n "$base" ]] || stop "diff-only needs base-ref, the commit to compare with"
    git -C "$root" -c core.quotepath=off diff --name-only --relative --diff-filter=d "$base..." > "$work/changed" ||
      stop "cannot compare with '$base'. Check the repository out with fetch-depth: 0"
    args+=(--only-files "$work/changed")
    ;;
  *) stop "diff-only takes auto, true or false, not '$diff_only'" ;;
esac

status=0
"$binary" "${args[@]}" || status=$?

if [[ -n "${GITHUB_STEP_SUMMARY:-}" && -f "$work/summary.md" ]]; then
  cat "$work/summary.md" >> "$GITHUB_STEP_SUMMARY"
fi
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  {
    if [[ -f "$work/outputs" ]]; then cat "$work/outputs"; else echo "passed=false"; fi
    echo "json-file=$json"
    echo "sarif-file=$sarif"
  } >> "$GITHUB_OUTPUT"
fi
exit "$status"
