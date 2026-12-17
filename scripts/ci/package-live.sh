#!/usr/bin/env bash
# A package counts as deployed only when the PUBLIC catalog serves a release newer
# than it did before the run [PACKAGE-HOSTED-PUBLISH-CI] [PACKAGE-PUBLISH-ON-CHANGE].
# A green publish job alone means the registry accepted an intent, not that the
# package shipped; v0.41.0 went green with none of its 32 changed packages live.
#   package-live.sh baseline <dir>...   prints JSON {"<key>": <newest release rank>}
#   package-live.sh wait <baseline-json> polls until every key has a newer release;
#                                        exits 1 naming each one still missing
set -euo pipefail

CATALOG=${OSPREY_CATALOG:-https://packages-api.ospreylang.dev/v1/packages}
DEADLINE_MINUTES=${PACKAGE_LIVE_MINUTES:-240}
POLL_SECONDS=${PACKAGE_LIVE_POLL_SECONDS:-15}
PARALLEL=${PACKAGE_LIVE_PARALLEL:-8}

# The registry key: `name` in the manifest's [package] table (e.g. "@osprey/flash-attn").
key_of() {
  awk -F'"' '/^\[/ { in_package = ($0 == "[package]") }
    in_package && /^name[[:space:]]*=/ { print $2; exit }' "src/osprey/packages/$1/osprey.toml"
}

# The newest live release as one comparable number (epoch * 1e6 + ordinal); 0 if none.
newest() {
  curl -sS --max-time 30 --retry 3 "$CATALOG/$1" |
    jq -r 'if .releases then ([.releases[] | .epoch * 1000000 + .ordinal] | max // 0) else 0 end'
}

# Fetch newest release ranks for all keys in parallel (bounded by $PARALLEL) into `$1/<idx>`.
fetch_all() {
  local outdir=$1; shift
  local pids=() idx=0 key rc=0 p
  for key in "$@"; do
    newest "$key" >"$outdir/$idx" &
    pids+=("$!")
    idx=$((idx + 1))
    if [ "${#pids[@]}" -ge "$PARALLEL" ]; then
      for p in "${pids[@]}"; do wait "$p" || rc=1; done
      pids=()
      [ "$rc" -eq 0 ] || return 1
    fi
  done
  for p in ${pids[@]+"${pids[@]}"}; do wait "$p" || rc=1; done
  [ "$rc" -eq 0 ]
}

baseline() {
  local json='{}' dir key tmp idx=0
  local keys=()
  for dir in "$@"; do
    key=$(key_of "$dir")
    [ -n "$key" ] || { echo "::error::src/osprey/packages/$dir/osprey.toml has no name" >&2; exit 1; }
    keys+=("$key")
  done
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN
  fetch_all "$tmp" ${keys[@]+"${keys[@]}"}
  for key in ${keys[@]+"${keys[@]}"}; do
    json=$(jq -c --arg k "$key" --argjson v "$(cat "$tmp/$idx")" '. + {($k): $v}' <<< "$json")
    idx=$((idx + 1))
  done
  echo "$json"
}

wait_live() {
  local base=$1 end=$((SECONDS + DEADLINE_MINUTES * 60)) missing key tmp idx rank
  local keys=()
  while IFS= read -r key; do
    if [ -n "$key" ]; then keys+=("$key"); fi
  done < <(jq -r 'keys[]' <<< "$base")
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN
  while :; do
    # A read that fails leaves 0, so its package stays missing and the next poll asks again.
    idx=0
    for _ in ${keys[@]+"${keys[@]}"}; do echo 0 >"$tmp/$idx"; idx=$((idx + 1)); done
    fetch_all "$tmp" ${keys[@]+"${keys[@]}"} || echo "The catalog did not answer every request; asking again."
    missing=()
    idx=0
    for key in ${keys[@]+"${keys[@]}"}; do
      rank=$(cat "$tmp/$idx")
      rank=${rank:-0}
      [ "$rank" -gt "$(jq -r --arg k "$key" '.[$k]' <<< "$base")" ] || missing+=("$key")
      idx=$((idx + 1))
    done
    [ ${#missing[@]} -eq 0 ] && { echo "Every package is live: $(jq -r 'keys | join(" ")' <<< "$base")"; return 0; }
    if [ "$SECONDS" -ge "$end" ]; then
      echo "::error title=Packages not deployed::not live in $CATALOG after ${DEADLINE_MINUTES}m: ${missing[*]}"
      return 1
    fi
    echo "Waiting for scan and reviewer approval: ${missing[*]}"
    sleep "$POLL_SECONDS"
  done
}

case "${1:-}" in
  baseline) shift; baseline "$@" ;;
  wait) wait_live "${2:?baseline JSON}" ;;
  *) echo "usage: package-live.sh baseline <dir>... | wait <baseline-json>" >&2; exit 2 ;;
esac
