#!/usr/bin/env bash
# The quick checks that catch most red pushes, about two minutes: make before-push. CI runs each of them whole.
# SINCE is the commit to compare with (default: the pushed branch), OSPREY_BIN the compiler.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export OSPREY_BIN=${OSPREY_BIN:-$PWD/target/release/osprey}
since=$(git merge-base HEAD "${SINCE:-@{upstream\}}") || { echo "before-push: no pushed branch to compare with: set SINCE, 1 failed"; exit 1; }
logs=target/before-push
rm -rf "$logs"
mkdir -p "$logs"

planted() { bash scripts/proof/proof-guard-tested.sh; }
guard() { bash scripts/proof/proof-guard.sh; }
format() { cargo fmt --manifest-path src/toolchain/Cargo.toml --all --check; }
thresholds() { node --test scripts/ci/verify-threshold-ratchet.test.mjs && python3 scripts/packages/test-package-coverage.py; }
programs() {
  CHECK_SINCE=$since "$OSPREY_BIN" scripts/ci/check-programs.py --run --quiet --no-warnings | awk '{ print; last = $0 } END { exit last !~ / 0 failed$/ }'
}

checks=(format planted guard thresholds programs)
declare -A running
for check in "${checks[@]}"; do "$check" > "$logs/$check.log" 2>&1 & running[$check]=$!; done
failed=0
for check in "${checks[@]}"; do
  if wait "${running[$check]}"; then echo "PASS $check"; else failed=$((failed + 1)); echo "FAIL $check"; tail -n 30 "$logs/$check.log"; fi
done
[ -z "$(git status --porcelain --untracked-files=no)" ] || echo "before-push: uncommitted changes were checked too, and a push leaves them behind"
echo "before-push: $failed failed"
[ "$failed" -eq 0 ]
