#!/usr/bin/env bash
# The quick checks that catch most red pushes, two to four minutes: make before-push. CI runs each of them whole.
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
# [PROOF-GUARD-AUTHORS]: a squash merge loses who wrote a proof unless authors.txt says it.
authors() { cargo run --quiet --release --manifest-path src/toolchain/Cargo.toml -p osprey-proof-coverage --bin proof-coverage -- authors --check; }
# [CI-SPEC-LINKS]: the website clicks every one of them, thirty minutes later.
links() { node --test scripts/ci/spec-links.test.mjs && node scripts/ci/spec-links.mjs; }
format() { cargo fmt --manifest-path src/toolchain/Cargo.toml --all --check; }
thresholds() { node --test scripts/ci/verify-threshold-ratchet.test.mjs && python3 scripts/packages/test-package-coverage.py; }
programs() {
  CHECK_SINCE=$since "$OSPREY_BIN" scripts/ci/check-programs.py --run --quiet --no-warnings | awk '{ print; last = $0 } END { exit last !~ / 0 failed$/ }'
}
# The programs that must fail, with their messages, and each program beside its twins in other flavors.
corpus() {
  if git diff --quiet "$since" -- src/toolchain/crates src/osprey; then echo "no compiler or program changed"; return; fi
  cargo test --manifest-path src/toolchain/Cargo.toml --release -p osprey-cli --test examples_compile --test cross_flavor_ir_equiv --no-fail-fast
}
# Each changed test under src/osprey/tests, and its twin, as the corpus runs it: its answer is its golden, under GC and ARC.
goldens() {
  local stems stem program golden memory out=$PWD/$logs/corpus bad=0 run=0
  stems=$(git diff --name-only "$since" -- src/osprey/tests | sed -nE 's/^(.*\.test)\.osp(ml)?(\.expectedoutput.*)?$/\1/p' | sort -u)
  mkdir -p "$out"
  for stem in $stems; do
    for program in "$stem.osp" "$stem.ospml"; do
      [ -e "$program" ] || continue
      golden=
      for candidate in "$program" "$stem.osp"; do
        for system in "" ".$(uname -s)"; do [ -n "$golden" ] || { [ -e "$candidate.expectedoutput$system" ] && golden=$candidate.expectedoutput$system; }; done
      done
      [ -n "$golden" ] || { echo "no golden: $program"; bad=1; continue; }
      for memory in gc arc; do
        run=$((run + 1))
        OSPREY_ARC_DEBUG=1 zsh src/toolchain/crates/run_test_corpus.sh --worker "$memory" "$out" "$run" "$PWD/$program"
        [ "$(cat "$out/$run.status")" = 0 ] || { echo "FAIL $program ($memory)"; head -n 8 "$out/$run.stderr"; bad=1; }
        diff "$golden" "$out/$run.stdout" | head -n 12 | sed "s|^|$program ($memory): |"
        cmp -s "$golden" "$out/$run.stdout" || bad=1
      done
    done
  done
  return "$bad"
}

checks=(format links planted guard authors thresholds programs corpus goldens)
declare -A running
for check in "${checks[@]}"; do "$check" > "$logs/$check.log" 2>&1 & running[$check]=$!; done
failed=0
for check in "${checks[@]}"; do
  if wait "${running[$check]}"; then echo "PASS $check"; else failed=$((failed + 1)); echo "FAIL $check"; tail -n 30 "$logs/$check.log"; fi
done
[ -z "$(git status --porcelain --untracked-files=no)" ] || echo "before-push: uncommitted changes were checked too, and a push leaves them behind"
echo "before-push: $failed failed"
[ "$failed" -eq 0 ]
