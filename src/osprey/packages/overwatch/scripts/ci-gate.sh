#!/usr/bin/env bash
# [OVERWATCH-CI-GATE] Scans a folder and fails when a function is overfitted to its tests, or when
# nobody has decided about one that the source gives a hint about. The GitHub action runs this, and
# so can anyone by hand. Each setting is an environment variable named after an input of action.yml.
#
# The index is always built anew, and what Overwatch keeps stands outside of the scanned folder: an
# index, vectors or verdicts that came with a checkout could hide a function. A pull request is read
# as a whole, because the nearest test can be in any file, and reported on for what the files it
# changes have a part in. The gate changes no file of the folder it scans ([OVERWATCH-DETECT-ONLY]).
set -euo pipefail

root="${OVERWATCH_PATH:-.}"
diff_only="${OVERWATCH_DIFF_ONLY:-auto}"
base="${OVERWATCH_BASE_REF:-}"
json="${OVERWATCH_JSON_FILE:-target/overwatch.json}"
sarif="${OVERWATCH_SARIF_FILE:-target/overwatch.sarif}"
kept="${OVERWATCH_KEEP:-}"

stop() {
  echo "overwatch gate: $*" >&2
  exit 2
}

binary="${OVERWATCH_BIN:-$(command -v overwatch || true)}"
[[ -n "$binary" && -x "$binary" ]] || stop "there is no overwatch program at '$binary'. Name it in OVERWATCH_BIN"

# The whole path of a folder that may not be there yet.
whole() {
  local path="$1" rest=""
  while [[ ! -d "$path" ]]; do
    rest="/$(basename "$path")$rest"
    path="$(dirname "$path")"
  done
  path="$(cd "$path" && pwd -P)"
  echo "${path%/}$rest"
}
# Each repository has a folder of its own, because a run drops the vectors that it has no use for.
if [[ -z "$kept" ]]; then kept="$HOME/.cache/overwatch/kept/$(basename "$(whole "$root")")"; fi
if [[ -d "$root" && "$(whole "$kept")/" == "$(whole "$root")/"* ]]; then
  stop "'$kept' is inside of the scanned folder, where a pull request could bring along what is kept. Name a folder outside of it in OVERWATCH_KEEP"
fi

if [[ "$diff_only" == auto ]]; then
  diff_only=false
  if [[ "${GITHUB_EVENT_NAME:-}" == pull_request ]]; then diff_only=true; fi
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$(dirname "$json")" "$(dirname "$sarif")"

# What the next run can go on from: the vectors and the judge's verdicts.
digest() { if command -v sha256sum > /dev/null; then sha256sum; else shasum -a 256; fi; }
known() { { cat "$kept/vectors.txt" "$kept/verdicts.json" 2> /dev/null || true; } | digest | cut -d' ' -f1; }
before="$(known)"

args=(scan "$root" --rebuild --keep "$kept"
  --fail-on "${OVERWATCH_FAIL_ON:-undecided}" --fail-over "${OVERWATCH_FAIL_OVER:-0}"
  --json "$json" --sarif "$sarif" --summary "$work/summary.md" --outputs "$work/outputs")
if [[ -n "${OVERWATCH_CONFIG:-}" ]]; then args+=(--config "$OVERWATCH_CONFIG"); fi
while read -r setting; do
  if [[ -n "$setting" ]]; then args+=(--set "$setting"); fi
done <<< "${OVERWATCH_SETTINGS:-}"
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
  after="$(known)"
  {
    if [[ -f "$work/outputs" ]]; then cat "$work/outputs"; else echo "passed=false"; fi
    echo "json-file=$json"
    echo "sarif-file=$sarif"
    echo "kept-digest=$after"
    echo "kept-changed=$([[ "$after" == "$before" ]] && echo false || echo true)"
  } >> "$GITHUB_OUTPUT"
fi
exit "$status"
