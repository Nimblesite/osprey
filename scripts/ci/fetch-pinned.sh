#!/usr/bin/env bash
# Fetches the sparse PATHs of one pinned revision of a Nimblesite repository into target/ci-inputs/REPO, for the
# website's playground. Does nothing when that revision is already there.
# Usage: scripts/ci/fetch-pinned.sh REPO REVISION PATH...
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$1 rev=$2
shift 2
dir=target/ci-inputs/$repo
[ "$(git -C "$dir" rev-parse --verify --quiet HEAD 2>/dev/null)" != "$rev" ] || [ ! -e "$dir/.git" ] || exit 0
rm -rf "$dir"
mkdir -p "$dir"
git -C "$dir" init --quiet
git -C "$dir" sparse-checkout set --no-cone "$@"
git -C "$dir" fetch --quiet --depth 1 --filter=blob:none "https://github.com/Nimblesite/$repo.git" "$rev"
git -C "$dir" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
