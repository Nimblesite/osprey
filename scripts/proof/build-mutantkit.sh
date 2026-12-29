#!/usr/bin/env bash
# [PROOF-GUARD-MUTANTKIT] Builds MutantKit's judge of proofs from the one commit that mutantkit-commit names, into a folder.
#   build-mutantkit.sh FOLDER
# It stands in for the released binary until MutantKit 0.5.0 is out.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$1"
kit=$(cd "$1" && pwd)
commit=$(cat "$root/scripts/proof/mutantkit-commit")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git init -q "$work"
git -C "$work" fetch -q --depth=1 https://github.com/Nimblesite/mutantkit "$commit"
git -C "$work" checkout -q FETCH_HEAD
[ "$(git -C "$work" rev-parse HEAD)" = "$commit" ] || { echo "build-mutantkit: got another commit than $commit" >&2; exit 1; }
bash "$work/scripts/build-crusher.sh" "$kit"
cp "$work"/scripts/{crush,rebuild,judge-list}.sh "$kit/"
echo "$commit" > "$kit/COMMIT"
