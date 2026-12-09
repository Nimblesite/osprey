#!/usr/bin/env bash
# Publishes this repository's @osprey packages (<packages>/<name>/osprey.toml with a [package] name)
# into a folder registry with the package client's `publish --folder` [PACKAGE-LOCAL-REGISTRY], so
# each release is checked and digested exactly as the hosted registry checks it. The extension's CI
# tests serve that tree. A package that binds a raw native function is refused by design
# (source.unclassified-builtin); any other refusal is a manifest mistake and fails the staging.
# Usage: scripts/ci/local-registry.sh <osprey-pkg> <registry-root> <packages>
set -euo pipefail

client="$1"
out="$2"
packages="$3"

case "$client" in /*) ;; *) client="$PWD/$client" ;; esac
case "$out" in /*) ;; *) out="$PWD/$out" ;; esac

rm -rf "$out"
mkdir -p "$out"

receipts=$(mktemp "${out}.receipts.XXXXXX")
trap 'rm -f "$receipts"' EXIT
published=0
refused=0
mistakes=0
for manifest in "$packages"/*/osprey.toml; do
  # A gitignored lay from a split-out repository (osprey-native, osprey-packages)
  # is not one of this repository's own packages [REPO-SPLIT] [PACKAGE-LOCAL-REGISTRY].
  git check-ignore -q "$manifest" 2>/dev/null && continue
  project="$(dirname "$manifest")"
  grep -q '^\[package\]' "$manifest" || continue
  # The unfinished Flutter port lists Dart sources, which the released package
  # client cannot publish yet (Nimblesite/osprey-packages#198, #504).
  grep -q '^dart_sources' "$manifest" && { echo "  skipped   $project: Flutter port (#504)"; continue; }
  key="$(sed -n 's/^name = "\(@[^"]*\)"/\1/p' "$manifest" | head -1)"
  report="$(echo "publish --folder $out --project $project" | "$client" 2>&1 || true)"
  if printf '%s\n' "$report" | grep -qx 'status: 0'; then
    printf '%s\n' "$report" | grep -E '^published @[a-z0-9-]+/[a-z0-9-]+ e[0-9]+\.r[0-9]+ sha256:[a-f0-9]{64}$' >> "$receipts"
    published=$((published + 1))
    echo "  published $key"
  else
    refused=$((refused + 1))
    reason="$(printf '%s\n' "$report" | grep -v '^status:' | tr '\n' ' ')"
    echo "  refused   $key: $reason" >&2
    case "$reason" in source.unclassified-builtin*) ;; *) mistakes=$((mistakes + 1)) ;; esac
  fi
done

echo "staged $published packages into $out ($refused refused)"
[ "$mistakes" -eq 0 ] || { echo "stage-local-registry: $mistakes package(s) refused for a manifest mistake" >&2; exit 1; }
[ "$published" -gt 0 ]
mv "$receipts" "${out}.receipts"
