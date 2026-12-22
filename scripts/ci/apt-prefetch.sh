#!/usr/bin/env bash
# Downloads the .deb files `apt-get install <packages>` would fetch, 16 at a time, into apt's
# archive cache, so the install that follows downloads nothing. The hosted runner's Azure mirror
# is slow per request rather than per byte: fetched one by one, Playwright's Chromium and WebKit
# libraries on Ubuntu 26 outlasted the Website E2E job's whole timeout. A mirror that crawls is
# left for the next one: one served 47 MB at 70 kB/s and used up a job's ten minutes. This only
# saves time, so whatever it could not fetch is left to the install, which checks every archive.
# Usage: apt-prefetch.sh [apt-get install options] <package>...   (after `apt-get update`)
# APT_ARCHIVES names the folder that install reads, when it is not apt's own.
set -euo pipefail

[ "$#" -gt 0 ] || { echo "apt-prefetch: no packages given" >&2; exit 1; }
archives=${APT_ARCHIVES:-/var/cache/apt/archives}
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT

# --print-uris lists each needed archive as: 'URI' file size hash; each becomes a line "path URI next-URI".
# Hosted runners name their mirror through a mirror list (mirror+file:/etc/apt/apt-mirrors.txt/pool/...),
# which curl cannot fetch; such a URI is rewritten onto the list's first mirror, then its second.
# As root: for a package that is already there, apt also records that it was asked for by name.
sudo apt-get --print-uris -qq install -y "$@" \
  | awk -F"'" -v dir="$staging" '
      function mirror(list,   line, field) {
        if ((getline line < list) <= 0) return ""
        split(line, field, /[ \t]/); sub(/\/$/, "", field[1]); return field[1]
      }
      /^\x27/ {
        uri = next_uri = $2
        if (match(uri, /^mirror\+file:[^ ]*\.txt\//)) {
          list = substr(uri, 13, RLENGTH - 13)
          if (!(list in first)) { first[list] = mirror(list); second[list] = mirror(list); if (second[list] == "") second[list] = first[list] }
          uri = first[list] substr($2, RLENGTH)
          next_uri = second[list] substr($2, RLENGTH)
        }
        split($3, rest, " ")
        print dir "/" rest[1], uri, next_uri
      }' \
  > "$staging/list"
count=$(($(wc -l < "$staging/list")))
echo "apt-prefetch: $count archives"
[ "$count" -gt 0 ] || exit 0

# One curl per archive: a single `curl --parallel` never returns from retrying a dropped transfer (curl 8.18).
# The second try is dropped only when it all but stops: on a slow machine, starting again loses what arrived.
export CURL="curl -fsSL --connect-timeout 20 --speed-time 20 --remove-on-error"
xargs -P 16 -n 3 bash -c '$CURL --speed-limit 262144 -o "$0" "$1" ||
  $CURL --speed-limit 8192 --retry 5 --retry-all-errors -o "$0" "$2"' < "$staging/list" ||
  echo "apt-prefetch: some archives did not arrive; apt fetches them" >&2
echo "apt-prefetch: fetched $(find "$staging" -name '*.deb' | wc -l) of $count archives"
find "$staging" -name '*.deb' -exec sudo mv -t "$archives" {} +
