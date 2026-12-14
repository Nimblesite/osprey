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
POLL_SECONDS=60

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

baseline() {
  local json='{}' dir key
  for dir in "$@"; do
    key=$(key_of "$dir")
    [ -n "$key" ] || { echo "::error::src/osprey/packages/$dir/osprey.toml has no name" >&2; exit 1; }
    json=$(jq -c --arg k "$key" --argjson v "$(newest "$key")" '. + {($k): $v}' <<< "$json")
  done
  echo "$json"
}

wait_live() {
  local base=$1 end=$((SECONDS + DEADLINE_MINUTES * 60)) missing key
  while :; do
    missing=()
    for key in $(jq -r 'keys[]' <<< "$base"); do
      [ "$(newest "$key")" -gt "$(jq -r --arg k "$key" '.[$k]' <<< "$base")" ] || missing+=("$key")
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
