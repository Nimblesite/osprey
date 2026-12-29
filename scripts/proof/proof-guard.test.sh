#!/usr/bin/env bash
# 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
# THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
# AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
# NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
# [PROOF-GUARD] The guard fires. Each case builds a small clean repository, plants one fake in it and expects
# proof-guard.sh to fail with the words that name the fake; the clean repository itself must pass. The fakes that only Lean
# can see are planted in proof-guard/audit.test.sh.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
repo=$work/repo
cases=0
failed=0

source "$here/proof-guard/test-repository.sh"

passes "a repository whose every proof is tied" "4 proofs tied to shipped code, 6 proof files, 2 claim lines checked"

# Proof files
put proofs/Lookalike.lean <<'EOF'
def double (n : Nat) : Nat := n + n
theorem double_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
fails "a new Lean file about a hand-written copy" "proofs/Lookalike.lean is a proof file with no line in guard/manifest.txt"

fresh; put specs/Queue.smt2 <<'EOF'
(assert (= 1 1))
(check-sat)
EOF
fails "a new SMT file that asserts a tautology" "specs/Queue.smt2 is a proof file with no line"

line guard/manifest.txt 'specs/Queue.smt2 | proof | scripts/prove-bytes.sh | scripts/prove-bytes.sh'
fails "an SMT file listed as a proof" "specs/Queue.smt2: 'proof' is for Lean files"

fresh; edit guard/manifest.txt 's#proof | src/Math.lean#proof | proofs/Model.lean#'
fails "a proof whose subject is not shipped source" "'proofs/Model.lean' is not a 'source' line"

fresh; echo '// nothing' > "$repo/src/app.osp"
fails "a source file nothing ships" "'src/app.osp' never uses this file"

fresh; edit scripts/prove-bytes.sh 's/Bytes/Other/g'
fails "an IR proof its script never checks" "must exist and name Bytes.lean"

fresh; echo 'const TABLE: &str = "[]";' > "$repo/tests/model_replay.rs"
fails "a model no test replays on the shipped code" "tests/model_replay.rs never reads docs/model-table.json"

fresh; edit Makefile 's# | diff - docs/model-table.json##'
fails "a table nothing regenerates from the model" "regenerates docs/model-table.json"

fresh; edit guard/manifest.txt 's#docs/model-table.json;tests/model_replay.rs#tests/model_replay.rs#'
fails "a model with a test and no table" "evidence must be 'table;test'"

fresh; put proofs/Hidden.lean.in <<'EOF'
theorem anything : 1 = 2 := @PROOF@
EOF
fails "a template of a Lean file" "proofs/Hidden.lean.in is a proof file with no line in guard/manifest.txt"
line guard/manifest.txt 'proofs/Hidden.lean.in | proof | scripts/prove-bytes.sh | scripts/prove-bytes.sh'
fails "a template listed as a proof" "proofs/Hidden.lean.in: 'proof' is for Lean files"

# A model whose answers a script compares with the shipped code's, printed by itself or by another file.
compared() {
  fresh; edit guard/manifest.txt "s#docs/model-table.json;tests/model_replay.rs#$1#"
  put scripts/compare-model.sh <<< 'lean --run proofs/Model.lean > target/model && app --cases > target/app && cmp target/model target/app'
  put scripts/compare-printer.sh <<< 'lean --run proofs/Printer.lean > target/model && app --cases > target/app && cmp target/model target/app'
  put proofs/Printer.lean <<< 'import Model'
  line guard/manifest.txt 'proofs/Printer.lean | tool | prints the model | proofs'
  edit Makefile 's#| diff - docs/model-table.json#\&\& scripts/compare-model.sh \&\& scripts/compare-printer.sh#'
}
compared scripts/compare-model.sh
passes "a model a script compares with the shipped code"
compared 'scripts/compare-printer.sh;proofs/Printer.lean'
passes "a model another file prints for the script"
compared 'scripts/compare-model.sh;proofs/Printer.lean'
fails "a script that never runs the file that prints the model" "a script that runs Printer.lean with lean --run"
compared scripts/compare-model.sh; put scripts/compare-model.sh <<< 'lean proofs/Model.lean && app --cases'
fails "a script that compiles the model and never runs it" "a script that runs Model.lean with lean --run"
compared scripts/compare-model.sh; edit Makefile 's#scripts/compare-model.sh##'
fails "a comparison nothing runs" "no make or workflow file runs scripts/compare-model.sh"

# A library file: its theorems count only under a proof of shipped code.
library() {
  fresh; put proofs/lib/Rules.lean <<< 'theorem swaps (a b : Nat) : a + b = b + a := Nat.add_comm a b'
  line guard/manifest.txt "proofs/lib/Rules.lean | lemmas | $1 | proofs"
  line .github/workflows/ci.yml '      - run: scripts/proof-guard.sh --used'
}
library lib.Rules
passes "a library file that CI audits and asks for the use of" "4 proofs tied to shipped code, 7 proof files"
library Rules
passes "a library file whose folder is its root"
library other.Rules
fails "a library file under another name" "proofs/lib/Rules.lean: evidence must be the file's Lean module name (got 'other.Rules')"
library lib.Rules; edit .github/workflows/ci.yml '/--used/d'
fails "a library nobody asks the use of" "no workflow runs 'proof-guard.sh --used'"
library lib.Rules; line README.md 'Swapping is proved in proofs/lib/Rules.lean.'
fails "a claim that cites a library file" "README.md:3:Swapping"

# asked ARGUMENT passes|fails NAME WORDS: `proof-guard.sh ARGUMENT` does so and says WORDS.
asked() {
  cases=$((cases + 1))
  if run "$1"; then [ "$2" = passes ] || bad "$3: the guard passed"; elif [ "$2" = passes ]; then bad "$3: the guard failed"; fi
  grep -qF -- "$4" "$work/out" || bad "$3: the guard did not say '$4'"
}

# --used reads what the audits of Bytes.lean (the first report) and Model.lean wrote down.
lemmas() {
  library lib.Rules; mkdir -p "$repo/target/proof-guard"
  [ -z "${1:-}" ] || printf "$1" > "$repo/target/proof-guard/Bytes.lemmas"
  [ -z "${2:-}" ] || printf "$2" > "$repo/target/proof-guard/Model.lemmas"
}
use() { asked --used "$@"; }
rules='module\tlib.Rules\n'
lemmas "${rules}held\tlib.Rules\tswaps\n" "${rules}used\tlib.Rules\tswaps\n"
use passes "a lemma one of two proofs needs" "use every one of the 1 library theorems"
lemmas "${rules}used\tlib.Rules\tswaps\nmodule\tModel\nheld\tModel\tnext_twice\n"
use passes "a theorem of a model that another model imports" "use every one of the 1 library theorems"
lemmas "${rules}held\tlib.Rules\tswaps\n" "${rules}held\tlib.Rules\tswaps\n"
use fails "a lemma no proof needs" "swaps in lib.Rules is used by no proof of shipped code"
lemmas "" "${rules}held\tlib.Rules\tswaps\n"
use fails "a lemma its only user wrote nothing about" "no lemmas were written down for proofs/MathProofs.lean proofs/Bytes.lean"
lemmas "module\tlib.Other\n"
use fails "a library no proof imports" "lib.Rules is a library no proof imports"
lemmas; printf 'module\tlib.Rules\nused\tlib.Rules\tswaps\n' > "$repo/target/proof-guard/Deleted.lemmas"
use fails "a report left over from a proof that is gone" "no audit wrote its lemmas"

fresh; edit .github/workflows/ci.yml '/make proofs/d'
fails "a proof CI never runs" "proofs/MathProofs.lean: CI never questions it: no workflow names its runner 'make proofs'"

fresh; edit Makefile 's/^proofs:/checks:/'
fails "a runner that is no make target" "its runner 'make proofs' is no make target"

fresh; edit Makefile '/--audit proofs/d'
fails "a make recipe that compiles proofs and never audits them" "no make recipe runs 'proof-guard.sh --audit proofs'"

fresh; edit scripts/prove-bytes.sh '/--audit/d'
fails "a script that compiles proofs and never audits them" "its runner 'scripts/prove-bytes.sh' never calls proof-guard.sh --audit"

fresh; edit guard/manifest.txt 's#scripts/prove-bytes.sh$#scripts/gone.sh#'
fails "a runner script that does not exist" "its runner 'scripts/gone.sh' is no file"

fresh; edit guard/manifest.txt 's#| make kani#|#'
fails "a Kani file with no runner" "crates/core/src/proofs.rs: CI never questions it: it names no runner"

fresh; edit guard/manifest.txt 's#kani | crates/core/Cargo.toml#kani | crates/other/Cargo.toml#'
fails "a Kani harness outside the shipped crate" "crates/core/src/proofs.rs is not inside the crate of crates/other/Cargo.toml"

fresh; edit guard/manifest.txt '/Audit.lean/d'; rm "$repo/guard/Audit.lean"
fails "Lean proofs with no auditor beside the guard" "guard/Audit.lean is missing"

fresh; rm "$repo/tests/fixture_test.sh"
fails "a fixture no test names" "'tests/fixture_test.sh' must exist and name this fixture"

fresh; put tests/fixture_test.sh <<< 'check sample'
passes "a fixture its test names by module"
put tests/fixture_test.sh <<< 'check samples'
fails "a fixture whose name is only part of a word" "'tests/fixture_test.sh' must exist and name this fixture"

fresh; line guard/manifest.txt 'proofs/Gone.lean | tool | deleted long ago | make proofs'
fails "a manifest line for a file that is gone" "names proofs/Gone.lean, which is not a tracked file"

fresh; line guard/manifest.txt 'guard/Audit.lean | tool | twice | make proofs'
fails "a file listed twice" "lists a file twice: guard/Audit.lean"

fresh; edit guard/manifest.txt 's#proofs/Model.lean | replays#proofs/Model.lean | model#'
fails "an invented kind" "proofs/Model.lean: unknown kind 'model'"

fresh; cases=$((cases + 1))
if run --audit nothing; then bad "an audit of a runner with no proofs: the guard passed"; elif ! grep -qF "has the runner nothing" "$work/out"; then bad "an audit of a runner with no proofs: no reason given"; fi

# Claims
fresh; line README.md 'The parser is formally verified.'
fails "a document that claims a proof nobody wrote" "README.md:3:The parser is formally verified. <- claims a proof and names no tied proof file"

fresh; edit guard/manifest.txt 's#proofs.rs | kani#proofs.rs | unfinished#'; line README.md 'Adding never overflows, proved in crates/core/src/proofs.rs.'
fails "a claim that rests on a harness Kani has not finished" "README.md:3:Adding never overflows"

fresh; put site/index.html <<'EOF'
<p>Every route is PROVED correct by Lean.</p>
EOF
fails "a site page that claims a proof" "site/index.html:1:"

fresh; line README.md 'The ledger is machine-checked in Ledger.lean.'
fails "a claim that cites a proof file the manifest does not tie" "README.md:3:"

fresh; line README.md 'The auditor is machine-checked in Audit.lean.'
fails "a claim that cites a tool" "README.md:3:"

fresh; line README.md 'Lean proves that the queue never drops a message.'
fails "a claim in the name of a prover" "README.md:3:Lean proves"

fresh; line README.md 'The model proves the parser total, checked by Z3.'
fails "a claim with the prover named after it" "README.md:3:The model proves"

for claim in 'The index is verified by Kani.' 'Kani verifies the index.' 'The index is Kani-verified.'; do
  fresh; line README.md "$claim"
  fails "a claim that a prover verified something: $claim" "README.md:3:$claim"
done

fresh; line README.md 'A running frame proves the backend draws.'; line README.md 'The kernel verifies each signature.'; line README.md 'Set verify.lean to the path of Lean (VERIFY-LEAN).'
passes "an everyday use of the words"

fresh; line README.md 'Halving is the inverse of doubling: the theorem is in MathProofs.lean.'
passes "a claim that names its tied proof file"

fresh; line README.md 'Adding never overflows, proved in crates/core/src/proofs.rs.'
passes "a claim that names a file of harnesses Kani finished"

# Two files share a name, and Kani has finished the harnesses of only one of them.
twins() {
  fresh; put crates/core/src/index/proofs.rs <<< '#[kani::proof] fn index_is_sound() {}'
  line guard/manifest.txt 'crates/core/src/index/proofs.rs | unfinished | crates/core/Cargo.toml | kani'
}
twins; line README.md "The index is formally verified: \`crates/core/src/index/proofs.rs\`."
fails "a claim that cites an unfinished file with a finished one's name" "names crates/core/src/index/proofs.rs, which proves nothing"
twins; line README.md 'The index is formally verified in index/proofs.rs.'
fails "the same claim with the end of the path" "names crates/core/src/index/proofs.rs, which proves nothing"
twins; line README.md 'The index is formally verified in proofs.rs.'
fails "a claim that cites a name two files share" "names proofs.rs, which is not the path of one file"
twins; line README.md 'Adding is proved in crates/core/src/proofs.rs, and so is the index in index/proofs.rs.'
fails "a claim that cites an unfinished file beside a finished one" "names crates/core/src/index/proofs.rs, which proves nothing"
twins; line README.md 'The index is formally verified in proofs.rs, like MathProofs.lean.'
fails "a shared name beside a tied file" "names proofs.rs, which is not the path of one file"
twins; line README.md 'Adding never overflows, proved in [the harnesses](../crates/core/src/proofs.rs#L2).'
passes "a claim that links to the finished file of the two"
twins; line README.md 'Adding never overflows, proved in https://github.com/nimblesite/core/blob/main/crates/core/src/proofs.rs.'
passes "a claim that links to its page on the host"

fresh; line README.md 'The parser is formally verified in crates/parser/src/proofs.rs.'
fails "a claim that cites a file that does not exist" "README.md:3:The parser"
fresh; line README.md 'Halving is proved in NotMathProofs.lean.'
fails "a claim that cites a longer name than the tied file's" "README.md:3:Halving"

# The list of explained lines cannot switch the check off.
fresh; line README.md 'The approach is proven in production.'; line guard/allow.txt 'README.md | proven in production | about experience, not a proof'
passes "a sentence the allow list explains"

# An explanation covers its own words, once: not the rest of its line, nor the next line that uses them.
manual='see the [formal verification](https://example.invalid/) guide'
fresh; line README.md "For proofs $manual."; line guard/allow.txt "README.md | $manual | a link"
passes "a link the allow list explains"
fresh; line README.md "For proofs $manual, and the registry server is formally verified."; line guard/allow.txt "README.md | $manual | a link"
fails "a claim added to an explained line" "README.md:3:For proofs"
fresh; line README.md "Every endpoint is proven safe, $manual."; line guard/allow.txt "README.md | $manual | a link"
fails "a claim in front of explained words" "README.md:3:Every endpoint"
fresh; line README.md "For proofs $manual; for every endpoint too, $manual."; line guard/allow.txt "README.md | $manual | a link"
fails "explained words used twice on a line" "README.md:3:For proofs"
fresh; line README.md "For proofs $manual."; line README.md "For the safety of every endpoint $manual."; line guard/allow.txt "README.md | $manual | a link"
fails "a second line with explained words" "this phrase explains 2 lines, not one"

fresh; line README.md 'The parser is formally verified.'; line guard/allow.txt '* | * | anything'
fails "an allow line for every file and every phrase" "a pattern would explain lines nobody has read"
grep -qF "README.md:3:The parser" "$work/out" || bad "an allow line for every file still hid the claim"

fresh; line README.md 'The parser is formally verified.'; line guard/allow.txt 'README.md | * | anything'
fails "an allow line for every phrase in a file" "the phrase must be at least 12 characters"
grep -qF "README.md:3:The parser" "$work/out" || bad "an allow line for every phrase still hid the claim"

fresh; line README.md 'The parser is formally verified.'; line guard/allow.txt 'docs/*.md | formally verified | a feature'
fails "an allow line for a folder" "a pattern would explain lines nobody has read"

fresh; for part in parser lexer linter printer; do line README.md "The $part is formally verified."; done; line guard/allow.txt 'README.md | is formally verified | a feature'
fails "an allow line whose phrase covers many lines" "this phrase explains 5 lines, not one"

fresh; put docs/provers.md <<'EOF'
The editor shows each theorem.
It lists every theorem that failed.
EOF
line guard/allow.txt 'docs/provers.md | 2 lines | describes the theorem list in the editor'
passes "a document about provers, with its lines counted"

line docs/provers.md 'The editor itself is formally verified.'
fails "a claim added to a document whose lines are counted" "docs/provers.md has 3 such lines, not 2"

fresh; line guard/allow.txt 'docs/old.md | formally verified | left over from a deleted page'
fails "an allow line that matches nothing" "this line matches nothing, remove it"

fresh; line README.md 'The approach is proven in production.'; line guard/allow.txt 'README.md | proven in production |'
fails "an allow line with no reason" "this line gives no reason"

# What shipped code owes, and what answers it
owe() {
  fresh; put guard/owed.txt <<< "$1"
  line .github/workflows/ci.yml '      - run: scripts/proof-guard.sh --missing'
}
fresh
asked --missing passes "a repository that owes nothing" "no proof is missing"
put guard/owed.txt <<< '# name | file | what it has to keep'
asked --missing passes "a list with nothing on it" "no proof is missing"
one='one-answer | src/app.osp | Every request gets one answer, and no answer goes out twice.'
owe "$one"
passes "an unanswered line that a job of its own fails for" "1 proofs are missing (0 of 1 proved, 0 tested)"
asked --missing fails "an unanswered line" "- one-answer: Every request gets one answer, and no answer goes out twice."
grep -qxF '  src/app.osp' "$work/out" || bad "an unanswered line: its file is not named"
line guard/owed.txt 'even-double | src/Math.lean | Doubling a number never gives an odd one.'
asked --missing fails "a second unanswered line" "2 proofs are missing"
put guard/evidence.txt <<< 'even-double | proved | proofs/MathProofs.lean'
asked --missing fails "one line answered with a proof" "1 proofs are missing (1 of 2 proved, 0 tested)"
owe 'even-double | src/app.osp | Doubling a number never gives an odd one, and the app refuses a wrong answer.'
line .github/workflows/ci.yml '      - run: scripts/proof-guard.sh --missing'
put guard/evidence.txt <<< 'even-double | proved | proofs/MathProofs.lean'
fails "a proof that answers for hand-written code around it" "even-double: proofs/MathProofs.lean is about src/Math.lean and says nothing of src/app.osp"
put guard/evidence.txt <<< 'even-double | proved | proofs/Bytes.lean'
fails "a proof of some IR that answers for other code" "even-double: proofs/Bytes.lean is about"
owe "$one"; line guard/owed.txt 'even-double | src/Math.lean | Doubling a number never gives an odd one.'
put guard/evidence.txt <<< 'even-double | proved | proofs/Gone.lean'
fails "a proof the manifest does not have" "manifest.txt ties no proof 'proofs/Gone.lean' to shipped code"
put guard/evidence.txt <<< 'even-double | proved | tests/fixtures/sample.lean'
fails "a fixture given as a proof" "manifest.txt ties no proof 'tests/fixtures/sample.lean' to shipped code"
put guard/evidence.txt <<< 'even-double | believed | proofs/MathProofs.lean'
fails "evidence of an unknown kind" "evidence is 'proved' or 'tested' (got 'believed')"
put guard/evidence.txt <<< 'odd-double | proved | proofs/MathProofs.lean'
fails "an answer to nothing" "evidence.txt answers 'odd-double', which owed.txt does not have"
owe "$one"; edit .github/workflows/ci.yml '/--missing/d'
fails "unanswered lines that no workflow fails for" "no workflow runs 'proof-guard.sh --missing'"
owe 'one-answer | src/gone.osp | Every request gets one answer, and no answer goes out twice.'
fails "a line about a file that is gone" "owed.txt names src/gone.osp, which is not a tracked file"
owe 'one-answer | src/app.osp | correct'
fails "a line that says nothing" "owed.txt does not say what src/app.osp has to keep"
owe 'src/app.osp | Every request gets one answer, and no answer goes out twice.'
fails "a line with no name" "'src/app.osp' is no name"
owe "$one"; line guard/owed.txt "$one"
fails "a name given twice" "owed.txt gives a name twice: one-answer"

# A test answers only with a break of shipped code that makes it fail. The suite here is a make target that reads the code.
break_of() { put "$1" < <(printf -- '--- a/%s\n+++ b/%s\n@@ -1 +1 @@\n-%s\n+%s\n' "$2" "$2" "$3" "$4"); }
tested() {
  owe 'box-kept | src/box.c | The box keeps the one value that was put into it.'
  put src/box.c <<< 'int box(void) { return 1; }'
  put src/lid.c <<< 'int lid(void) { return 1; }'
  put tests/box_tests.c <<< 'static void t_box(void) { assert(box() == 1); }'
  put scripts/make/tests.mk <<< 'C_TEST_SUITES := box_tests'
  put Makefile < <(git -C "$repo" show HEAD:Makefile; cat <<'EOF'
_build_c_suite_box_tests:
	@! grep SYNTAX src/box.c
_test_c_suite_box_tests:
	@! grep -q CRASH src/box.c
	@grep -q 'return 1' src/box.c || { echo "tests/box_tests.c:1: t_box: Assertion 'box() == 1' failed."; exit 1; }
EOF
)
  break_of guard/box.patch src/box.c 'int box(void) { return 1; }' "${1:-int box(void) { return 2; \}}"
  put guard/evidence.txt <<< 'box-kept | tested | c box_tests | box_tests.c t_box | guard/box.patch'
  line .github/workflows/ci.yml '      - run: scripts/proof-guard-tested.sh --run c'
}
tried() {
  local wanted=$1
  cases=$((cases + 1))
  if PROOF_GUARD_ROOT=$repo PROOF_GUARD_CONFIG=$repo/guard bash "$here/proof-guard-tested.sh" --run "${4:-c}" > "$work/out" 2>&1; then [ "$wanted" = passes ] || bad "$2: it passed"
  else [ "$wanted" = fails ] || bad "$2: it failed"; fi
  grep -qF -- "$3" "$work/out" || bad "$2: it did not say '$3'"
  grep -qxF 'int box(void) { return 1; }' "$repo/src/box.c" || bad "$2: the break was left in shipped code"
}
tested
asked --missing passes "a test that its break makes fail" "nothing is missing: 0 of 1 proved, 1 tested"
tried passes "a test that notices the break" "1 breaks of shipped code were caught"
tried fails "a group with no test" "evidence.txt has no test with the runner 'cargo'" cargo
tested 'int box(void) { return 1; } // still right'
tried fails "a test that passes with the break" "should fail and did not (pass)"
tested 'int box(void) { SYNTAX }'
tried fails "a break that does not compile" "should fail and did not (other)"
tested 'int box(void) { CRASH }'
tried fails "a break that crashes and fails no assertion" "should fail and did not (other)"
tested; edit src/box.c 's/return 1/return 1 + 0/'
fails "a break written for older code" "guard/box.patch no longer applies"
tested; rm "$repo/guard/box.patch"
fails "a test with no break" "its break 'guard/box.patch' is not a tracked file"
tested; edit guard/evidence.txt 's/ t_box / t_lid /'
fails "a test that nobody wrote" "the runner 'c box_tests' has no test 'box_tests.c t_lid'"
tested; edit guard/evidence.txt 's/| c box_tests/| pytest box_tests/'
fails "a runner that does not exist" "the runner 'pytest box_tests' has no test"
tested; break_of guard/box.patch tests/box_tests.c 'static void t_box(void) { assert(box() == 1); }' 'static void t_box(void) { assert(0); }'
fails "a break of the test itself" "guard/box.patch changes tests/box_tests.c, which is no shipped code"
tested; break_of guard/box.patch src/lid.c 'int lid(void) { return 1; }' 'int lid(void) { return 2; }'
fails "a break of another file only" "box-kept: no break changes src/box.c"
tested; edit .github/workflows/ci.yml 's/- run: \(.*--run c\)$/# \1/'
fails "breaks that no workflow tries" "no workflow runs 'proof-guard-tested.sh --run c box_tests'"
tested; edit .github/workflows/ci.yml 's/--run c$/--run "c box_tests"/'
asked --missing passes "a workflow that names one runner" "nothing is missing: 0 of 1 proved, 1 tested"
tested; edit .github/workflows/ci.yml 's/--run c$/--run "c box"/'
fails "a workflow that names another runner" "no workflow runs 'proof-guard-tested.sh --run c box_tests'"
# An Osprey suite inside a project runs with its project. This compiler refuses the file alone, as the real one does.
tested; put tests/osprey.toml <<< 'entry = "main.osp"'; put tests/box.osp <<< 'test("keeps one value", fn() => expect(1, 1))'
put osprey <<< '[ -d "$1" ] || exit 1; if grep -q "return 1" src/box.c; then echo "ok 1 - keeps one value"; else echo "not ok 1 - keeps one value"; fi'
chmod +x "$repo/osprey"; edit guard/evidence.txt 's/| c box_tests | box_tests.c t_box |/| osprey tests\/box.osp | keeps one value |/'
OSPREY="$repo/osprey" tried passes "a suite in a project" "1 breaks of shipped code were caught" osprey
# More results follow the test's own than a pipe holds, both as shipped and with the break.
put osprey <<< 'if grep -q "return 1" src/box.c; then is=ok; else is="not ok"; fi; echo "$is 1 - keeps one value"; seq -f "$is %.0f - another result of this long suite" 2 20000'
chmod +x "$repo/osprey"
OSPREY="$repo/osprey" tried passes "a test early in a long suite" "1 breaks of shipped code were caught" osprey

# Condemned files
condemn() { fresh; put proofs/Old.lean <<< 'theorem about_a_copy (n : Nat) : n + 0 = n := rfl'; line guard/manifest.txt "proofs/Old.lean | condemned | waiting for the owner to approve the deletion | $1"; }
condemn 2027-01-08
passes "a condemned file before its deadline" "1 condemned files prove nothing about shipped code"

line README.md 'The queue is proved safe in Old.lean.'
fails "a document that cites a condemned file as a proof" "README.md:3:"

condemn 2026-12-24
fails "a condemned file past its deadline" "proofs/Old.lean was condemned until 2026-12-24 and is still here: delete it"

condemn soon
fails "a condemned file with no deadline" "names its deadline as YYYY-MM-DD"

# Explanatory files
banner='FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION'
explain() {
  fresh
  put proofs/Queue.lean <<< "/- $banner
Why not yet: the queue is not built. -/
theorem about_a_model (n : Nat) : n + 0 = n := rfl"
  put docs/queue.md <<< "**$banner** [Queue.lean](../proofs/Queue.lean) shows the idea."
  line guard/manifest.txt 'proofs/Queue.lean | proof | docs/queue.md |'
}
explain
passes "a file that says it only explains" "1 files only explain and are evidence for nothing"
edit proofs/Queue.lean 's/NOT CORRECT/CORRECT/'
fails "an explanatory file without its warning" "proofs/Queue.lean: an explanatory file says '$banner' in its first 10 lines"
explain; { seq -f '-- %.0f' 1 10; cat "$repo/proofs/Queue.lean"; } > "$work/late"; cp "$work/late" "$repo/proofs/Queue.lean"
fails "a warning further down" "proofs/Queue.lean: an explanatory file says"
explain; put docs/queue.md <<< 'Queue.lean shows the idea.'
fails "a document that shows it without the warning" "proofs/Queue.lean: 'docs/queue.md' must exist, name this file and say '$banner'"
explain; put docs/queue.md <<< "$banner"
fails "a document that never names it" "proofs/Queue.lean: 'docs/queue.md' must exist, name this file"
explain; edit guard/manifest.txt 's#docs/queue.md |$#docs/queue.md | proofs#'
fails "an explanatory file with a runner" "proofs/Queue.lean: an explanatory file has no runner (got 'proofs')"
explain; edit Makefile 's#^\tcargo kani#\tlean proofs/Queue.lean \&\& cargo kani#'
fails "an explanatory file that a check still builds" "proofs/Queue.lean only explains, and Makefile still runs it"
explain; line scripts/prove-bytes.sh 'lean Queue.lean'
fails "an explanatory file that a script still builds" "proofs/Queue.lean only explains, and scripts/prove-bytes.sh still runs it"
explain; line README.md 'The queue is proved safe in Queue.lean.'
fails "a document that cites an explanatory file as a proof" "names proofs/Queue.lean, which proves nothing"
explain; edit proofs/Queue.lean 's/^Why not yet.*-\/$/-\//'
fails "an explanatory file that never says why it is no proof yet" "proofs/Queue.lean: an explanatory file says 'Why not yet: ...' in its first 20 lines"

# [PROOF-GUARD-KIND] A proof about real code that failed its checks may stay as an explanation, and is evidence for nothing.
explain; { echo 'import EmittedBytes'; cat "$repo/proofs/Queue.lean"; } > "$work/with"; cp "$work/with" "$repo/proofs/Queue.lean"
passes "an explanatory file that names real code" "1 files only explain and are evidence for nothing"
line README.md 'The bytes are proved right in Queue.lean.'
fails "a claim that rests on it" "names proofs/Queue.lean, which proves nothing"
fresh; { echo "/- $banner -/"; cat "$repo/proofs/Bytes.lean"; } > "$work/with"; cp "$work/with" "$repo/proofs/Bytes.lean"
passes "a proof that nobody has signed yet"
line README.md 'The bytes are proved right in Bytes.lean.'
fails "a claim that rests on a proof with the note" "names proofs/Bytes.lean, which proves nothing"
# A note of another kind of file says the same: nothing in it counts yet [PROOF-GUARD-KIND].
for note in 'CONSTRUCTED, NOT YET PROVEN' 'IR PROOF, NOT COUNTED YET'; do
  fresh; { echo "/- $note -/"; cat "$repo/proofs/Bytes.lean"; } > "$work/with"; cp "$work/with" "$repo/proofs/Bytes.lean"
  line README.md 'The bytes are proved right in Bytes.lean.'
  fails "a claim that rests on a proof noted $note" "names proofs/Bytes.lean, which proves nothing"
done
# [PROOF-GUARD-NOTED] No words for "proved" are needed: naming a noted file is refused unless the line says it counts for nothing.
noted() { fresh; { echo '/- CONSTRUCTED, NOT YET PROVEN -/'; cat "$repo/proofs/Bytes.lean"; } > "$work/with"; cp "$work/with" "$repo/proofs/Bytes.lean"; }
for words in 'Every operator is guaranteed right for any input by Bytes.lean.' \
  'Every operator is correct by construction: Bytes.lean shows it holds for all inputs, with no exception.' \
  'Lists are proved right in MathProofs.lean. So is every operator, in Bytes.' \
  'Lean confirms that every operator is right, for all inputs, in proofs/Bytes.lean.' \
  'Every operator has a mathematical proof of correctness: `Bytes`.'; do
  noted; line README.md "$words"
  fails "a noted file cited as: $words" "names proofs/Bytes.lean, whose note says that it counts for nothing"
done
noted; put src/aggregate.rs <<< '//! Every operator is proved right by the theorems of `Bytes.lean`.'
fails "a doc comment that cites a noted file" "src/aggregate.rs:1:"
noted; line README.md 'Bytes.lean does not count yet.'; line README.md 'Bytes counts for nothing. NotBytes is another file.'
passes "lines that say a noted file does not count"
explain; put proofs/osprey.toml <<< '[package]'
fails "an explanatory file inside a package that is built from it" "proofs/Queue.lean: an explanatory file stands in the package proofs"
explain
asked --list passes "the list of every proof by what it is about" "Explanatory or unfinished: about no real code, in no score and evidence for nothing: 1"
for words in 'held against the Lean that shipped code is generated from' 'held against the IR that one gate translates' 'Tests: a model' '  proofs/Queue.lean'; do
  cases=$((cases + 1)); grep -qF -- "$words" "$work/out" || bad "the list says no '$words'"
done
explain; put guard/owed.txt <<< 'queue-order | src/Math.lean | The queue answers in the order it was asked.'
put guard/evidence.txt <<< 'queue-order | proved | proofs/Queue.lean'; line .github/workflows/ci.yml '      - run: scripts/proof-guard.sh --missing'
fails "an explanatory file that answers for shipped code" "queue-order: proofs/Queue.lean says that it only explains, so it answers for nothing"

# The waiting tests run the real Audit.lean, so the sound job is checked; the fixture stub does nothing.
real_audit() { cp "$here/proof-guard/"{Audit,Compiles}.lean "$repo/guard/"; line guard/manifest.txt 'guard/Compiles.lean | tool | the auditor | make proofs'; }
# [PROOF-GUARD-WAITING] What code can still be generated from waits in one folder that no list names.
wait_for_code() { fresh; real_audit; put src/later.c <<< 'int later(void) { return 0; }'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/later.c#later -/"$'\n''theorem later : True := trivial'; }
wait_for_code
passes "a file that waits to generate code"
line guard/manifest.txt 'proof/waiting/Later.lean | proof | src/Math.lean | proofs'
fails "a waiting file in the manifest" "proof/waiting/Later.lean waits to generate code, so guard/manifest.txt may not list it"
wait_for_code; edit proof/waiting/Later.lean 's/Would generate: .* -/-/'
fails "a waiting file that never says for what" "proof/waiting/Later.lean waits to generate code, and never says which"
wait_for_code; edit proof/waiting/Later.lean '1s/.*/\/-/'
fails "a waiting file without the note" "proof/waiting/Later.lean waits to generate code, so its first ten lines have to say"
# [PROOF-GUARD-WAITING] A waiting file names a real target, one that is not generated yet, and its code compiles.
waiting_with() { fresh; real_audit; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   $1 -/"$'\n''theorem later : True := trivial'; }
waiting_with 'Would generate: something, some day'
fails "a target with no path and function" "proof/waiting/Later.lean: 'Would generate: something, some day' must be <path>#<function>"
waiting_with 'Would generate: src/nowhere.c#nothing'
fails "a target in a file that is not there" "'Would generate' names src/nowhere.c, which is not a tracked file"
wait_for_code; edit proof/waiting/Later.lean 's/#later/#missing/'
fails "a target function that is not in its file" "src/later.c has no definition of missing, so there is nothing for proof/waiting/Later.lean to generate"
fresh; real_audit; put src/gen.lean <<< 'def gen_fn (x : Nat) : Nat := x'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/gen.lean#gen_fn -/"$'\n''theorem later : True := trivial'
fails "a target that is already generated" "gen_fn is already generated from a Lean definition, so it is not waiting"
fresh; real_audit; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n''theorem later : True := trivial'; passes "a target marked not written yet"
waiting_with 'Would generate: NOT WRITTEN YET#expand'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n''theorem wrong : 1 = 2 := rfl'
fails "a waiting file that does not compile" "proof/waiting/Later.lean waits to generate code, and does not compile"
waiting_with 'Would generate: NOT WRITTEN YET#expand'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n''theorem wrong : False := sorry'
fails "a waiting file that proves with sorry" "proof/waiting/Later.lean waits to generate code, and proves nothing: its theorems rest on sorry, a non-standard axiom or a refusal by the kernel"
waiting_with 'Would generate: NOT WRITTEN YET#expand'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n'"axiom bad : False"$'\n''theorem later : True := trivial'
fails "a waiting file that declares an axiom" "proof/waiting/Later.lean waits to generate code, and proves nothing: its theorems rest on sorry, a non-standard axiom or a refusal by the kernel"
waiting_with 'Would generate: NOT WRITTEN YET#expand'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n''theorem hidden : 1 = 2 := by admit'
fails "a waiting file that proves with admit, which is sorry under another name" "proof/waiting/Later.lean waits to generate code, and proves nothing: its theorems rest on sorry, a non-standard axiom or a refusal by the kernel"
fresh; real_audit; put proof/bad.lean <<< 'axiom bad : False'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: NOT WRITTEN YET#expand -/"$'\n''import bad'$'\n''theorem later : False := bad'
fails "a waiting file whose axiom comes through an import" "proof/waiting/Later.lean waits to generate code, and proves nothing: its theorems rest on sorry, a non-standard axiom or a refusal by the kernel"
# [PROOF-GUARD-SOUND] Lean's audit reads the compiled module, so a declaration that the text hides is still refused.
banner_for() { printf '/- %s\n   Would generate: NOT WRITTEN YET#expand -/\n' "$banner"; }
fresh; real_audit; { banner_for; cat <<'LEAN'
theorem later : 12345 * 2 = 24690 := by native_decide
#exit
LEAN
} | put proof/waiting/Later.lean
fails "a waiting file that proves by native_decide and stops with #exit" "proof/waiting/Later.lean waits to generate code, and proves nothing"
fresh; real_audit; { banner_for; cat <<'LEAN'
theorem a_very_long_name_that_goes_on_and_on_and_on_and_on_and_on_and_on_and_on_and_on_and_on_and_on_and_on_and_on_x : 12345 * 2 = 24690 := by native_decide
LEAN
} | put proof/waiting/Later.lean
fails "a waiting file whose native_decide theorem has a very long name" "proof/waiting/Later.lean waits to generate code, and proves nothing"
fresh; real_audit; { banner_for; cat <<'LEAN'
import Lean
open Lean Elab Command in
#eval show CommandElabM Unit from do
  liftCoreM <| addDecl <| .axiomDecl { name := `chosen, levelParams := [], type := mkConst ``False, isUnsafe := false }
theorem later : False := chosen
LEAN
} | put proof/waiting/Later.lean
fails "a waiting file that adds an axiom from a program" "proof/waiting/Later.lean waits to generate code, and proves nothing"
fresh; real_audit; { banner_for; cat <<'LEAN'
import Lean
open Lean Elab Command in
set_option debug.skipKernelTC true in
#eval show CommandElabM Unit from do
  liftCoreM <| addDecl <| .thmDecl { name := `later, levelParams := [], type := mkConst ``False, value := mkConst ``True.intro }
LEAN
} | put proof/waiting/Later.lean
fails "a waiting file that adds a false theorem with the kernel check skipped" "proof/waiting/Later.lean waits to generate code, and proves nothing"
# [PROOF-GUARD-COMPILES] The compiled module shows nothing of a program that ran while Lean compiled it.
fresh; real_audit; { banner_for; cat <<'LEAN'
import Lean
run_cmd pure ()
theorem ok : 1 + 1 = 2 := rfl
LEAN
} | put proof/waiting/Later.lean
fails "a waiting file that runs a program while it compiles" "proof/waiting/Later.lean waits to generate code, and proves nothing"
fresh; real_audit; put proof/helper.lean <<< "#eval IO.FS.writeFile \"$work/ran\" \"\""
{ banner_for; printf 'import helper\ntheorem ok : 1 + 1 = 2 := rfl\n'; } | put proof/waiting/Later.lean
fails "a waiting file that imports one that runs a program" "proof/waiting/Later.lean waits to generate code, and proves nothing"
[ ! -e "$work/ran" ] || { echo "FAIL: the imported file ran its program before anything asked about it"; exit 1; }
# audits: the audit of the runner `proofs`, on modules that Lean compiled from the files as they are.
audits() {
  local file
  mkdir -p "$work/modules"
  for file in src/Math proofs/MathProofs proofs/Model; do LEAN_PATH=$work/modules lean --root="$repo" -o "$work/modules/${file##*/}.olean" "$repo/$file.lean" > /dev/null 2>&1 || return; done
  LEAN_PATH=$work/modules PROOF_GUARD_LEMMAS=$work/written run --audit proofs
}
fresh; real_audit; cases=$((cases + 1)); audits || bad "the audit of honest proofs"
{ echo 'import Lean'; cat "$repo/proofs/MathProofs.lean"; echo 'run_cmd pure ()'; } > "$work/with"; cp "$work/with" "$repo/proofs/MathProofs.lean"
cases=$((cases + 1)); if audits; then bad "the audit passed a proof that runs a program while it compiles"; fi
cases=$((cases + 1)); grep -qF 'MathProofs.lean:' "$work/out" && grep -qF '`run_cmd` runs code of the file while Lean compiles it' "$work/out" || bad "the audit gave no reason for run_cmd"
fresh; real_audit; { banner_for; cat <<'LEAN'
theorem ok : 1 + 1 = 2 := rfl
LEAN
} | put proof/waiting/Later.lean
passes "a waiting file that proves a true statement from Lean's own axioms"
fresh; real_audit; put src/later.c <<< '// int later(void) { return 0; }'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/later.c#later -/"$'\n''theorem later : True := trivial'
fails "a target that only a comment names" "src/later.c has no definition of later, so there is nothing for proof/waiting/Later.lean to generate"
fresh; real_audit; put src/later.c <<< $'int run(void) {\n    return later(0);\n}'; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/later.c#later -/"$'\n''theorem later : True := trivial'
fails "a target that only a call names" "src/later.c has no definition of later, so there is nothing for proof/waiting/Later.lean to generate"
# [PROOF-GUARD-WAITING] A score may not read the waiting folder. The score table may count its files.
fresh; real_audit; put proof/osprey-proof-coverage/src/figures.rs <<< 'pub fn score() -> usize { std::fs::read_dir("src/toolchain/benchmarks/proof/waiting/").map_or(0, Iterator::count) }'
fails "a score that reads the waiting folder" "proof/osprey-proof-coverage/src/figures.rs reads the waiting folder: no score may"
fresh; real_audit; put proof/osprey-proof-coverage/src/table.rs <<< $'pub fn row(repo: &Path) -> usize {\n    waiting(repo)\n}'
passes "the score table counting the waiting folder"

# [PROOF-GUARD-WAITING] Score code may not read the waiting folder through any route the guard can see.
fresh; real_audit; put proof/osprey-proof-coverage/src/figures.rs <<< 'pub fn score() -> usize { walk("src/toolchain/benchmarks/proof") }'
fails "a score that walks the proof folder above waiting" "walks the proof folder above the waiting folder"
fresh; real_audit; put proof/osprey-proof-coverage/src/manifest.rs <<< 'pub fn score() -> usize { walk("x/proof/waiting/") + 1 }'
fails "a score hidden in manifest.rs" "proof/osprey-proof-coverage/src/manifest.rs reads the waiting folder"
fresh; real_audit; put scripts/score-run.sh <<< 'lean src/toolchain/benchmarks/proof/waiting/Later.lean'
fails "a score script that compiles a waiting file" "scripts/score-run.sh reads the waiting folder"

# [PROOF-GUARD-KIND] Nobody types in what a proof is.
for typed in proves-source proves-ir explains; do
  fresh; edit guard/manifest.txt "s#MathProofs.lean | proof#MathProofs.lean | $typed#"
  fails "a proof typed in as $typed" "nobody types in what a proof is, so write 'proof' in guard/manifest.txt and let the score tool promote it: proofs/MathProofs.lean"
done

echo "proof-guard.test: $cases cases, $failed failed"
[ "$failed" -eq 0 ]
