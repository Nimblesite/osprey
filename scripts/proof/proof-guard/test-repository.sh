# [PROOF-GUARD-TESTS] The small clean repository that proof-guard.test.sh plants its fakes in, and what it asks of the guard.
# Sourced with `here`, `work`, `repo`, `cases` and `failed` set.
# shellcheck shell=bash
put() { mkdir -p "$(dirname "$repo/$1")"; cat > "$repo/$1"; }
clean() {
  mkdir -p "$repo"
  git -C "$repo" init -q
  put src/Math.lean <<'EOF'
def double (n : Nat) : Nat := n + n
EOF
  put src/app.osp <<'EOF'
import Math
EOF
  put proofs/MathProofs.lean <<'EOF'
import Math
theorem double_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
  put proofs/Model.lean <<'EOF'
def next (busy : Bool) : Bool := !busy
theorem next_twice (busy : Bool) : next (next busy) = busy := by cases busy <;> rfl
def printTables : IO Unit := IO.println s!"{next true} {next false}"
EOF
  put docs/model-table.json <<'EOF'
[{"busy": true, "next": false}, {"busy": false, "next": true}]
EOF
  put tests/model_replay.rs <<'EOF'
const TABLE: &str = include_str!("../docs/model-table.json");
EOF
  put proofs/Bytes.lean <<'EOF'
import AppIR
theorem digit (byte : Fin 256) : AppIR.isDigit byte = (48 ≤ byte.val && byte.val ≤ 57) := by revert byte; decide
EOF
  put scripts/prove-bytes.sh <<'EOF'
emit-ir src/app.osp > target/AppIR.lean && lean -o target/Bytes.olean proofs/Bytes.lean
scripts/proof-guard.sh --audit scripts/prove-bytes.sh AppIR
EOF
  put guard/Audit.lean <<'EOF'
def main : IO Unit := pure ()
EOF
  put crates/core/Cargo.toml <<'EOF'
[package]
name = "core"
EOF
  put crates/core/src/proofs.rs <<'EOF'
#[kani::proof]
fn add_never_overflows() {}
EOF
  put tests/fixtures/sample.lean <<'EOF'
theorem unfinished : 1 = 2 := by sorry
EOF
  put tests/fixture_test.sh <<'EOF'
check tests/fixtures/sample.lean
EOF
  put Makefile <<'EOF'
proofs:
	lean proofs/MathProofs.lean && lean --run proofs/Model.lean | diff - docs/model-table.json
	scripts/proof-guard.sh --audit proofs
kani:
	cargo kani
	scripts/proof-guard.sh --audit kani
EOF
  put .github/workflows/ci.yml <<'EOF'
jobs:
  proofs:
    steps:
      - run: make proofs
      - run: scripts/prove-bytes.sh
      - run: make kani
EOF
  put README.md <<'EOF'
`double` is proved even in `MathProofs.lean`.
Nothing else here is formally verified.
EOF
  put guard/manifest.txt <<'EOF'
# path | kind | evidence | runner
src/Math.lean | source | src/app.osp |
proofs/MathProofs.lean | proves-source | src/Math.lean | make proofs
proofs/Model.lean | replays | docs/model-table.json;tests/model_replay.rs | proofs
proofs/Bytes.lean | proves-ir | scripts/prove-bytes.sh | scripts/prove-bytes.sh
guard/Audit.lean | tool | the auditor | make proofs
crates/core/src/proofs.rs | kani | crates/core/Cargo.toml | make kani
tests/fixtures/sample.lean | fixture | tests/fixture_test.sh |
EOF
  put guard/allow.txt <<'EOF'
# path | phrase | reason
README.md | Nothing else here is formally verified | says the opposite of a claim
EOF
}
clean
git -C "$repo" add -A
git -C "$repo" -c user.name=test -c user.email=test@example.invalid commit -qm clean
fresh() { git -C "$repo" reset -q --hard; git -C "$repo" clean -qfdx; }
run() { PROOF_GUARD_ROOT=$repo PROOF_GUARD_CONFIG=$repo/guard PROOF_GUARD_TODAY=2026-12-25 bash "$here/proof-guard.sh" "$@" > "$work/out" 2>&1; }
bad() { failed=$((failed + 1)); echo "FAIL: $1"; sed 's/^/    /' "$work/out"; }
# passes NAME [WORDS]: the guard succeeds, and prints WORDS when given.
passes() {
  cases=$((cases + 1))
  if ! run; then bad "$1: the guard failed on a repository with nothing wrong"; elif [ -n "${2:-}" ] && ! grep -qF -- "$2" "$work/out"; then bad "$1: the guard did not print '$2'"; fi
}
# fails NAME WORDS: the guard fails and its report holds WORDS.
fails() {
  cases=$((cases + 1))
  if run; then bad "$1: the guard passed"; elif ! grep -qF -- "$2" "$work/out"; then bad "$1: the guard failed without saying '$2'"; fi
}
edit() { sed "$2" "$repo/$1" > "$work/edit" && cat "$work/edit" > "$repo/$1"; }
line() { echo "$2" >> "$repo/$1"; }
