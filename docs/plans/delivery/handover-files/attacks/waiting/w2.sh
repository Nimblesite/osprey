set -uo pipefail
here=/home/user/osprey/scripts/proof; work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; repo=$work/repo; cases=0; failed=0
source "$here/proof-guard/test-repository.sh"
say2(){ if run; then echo "GREEN  $1"; else echo "red    $1 :: $(grep -m1 -i 'waiting\|generate' $work/out | cut -c1-150)"; fi; }
banner="${banner:-FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION}"
F=proof/osprey-proof-coverage/src/figures.rs
ok="/- $banner"$'\n'"   Would generate: src/later.c#later -/"$'\n''theorem later : True := trivial'
base(){ fresh; put src/later.c <<< 'int later(void) { return 0; }'; put proof/waiting/Later.lean <<< "$ok"; }
base; say2 "control: a right waiting file (GREEN wanted)"
base; put $F <<< 'pub fn score() -> usize { walk("src/toolchain/benchmarks/proof") }'; say2 "walks the parent folder"
base; put $F <<< 'pub fn score(r: &Path) -> usize { walk(r.join("proof").join("waiting")) }'; say2 "join(waiting)"
base; put proof/osprey-proof-coverage/src/manifest.rs <<< 'pub fn score() -> usize { walk("x/proof/waiting/") + 1 }'; say2 "score in manifest.rs"
base; put scripts/score-run.sh <<< 'lean src/toolchain/benchmarks/proof/waiting/Later.lean'; say2 "score shell script"
base; put $F <<< 'pub fn score(r: &Path) -> usize { walk(r.join(LEAN_DIR).parent()) }'; say2 "NEW parent of tools"
base; put $F <<< 'pub fn score(r: &Path) -> usize { git(r, &["ls-files", "*.lean"]).len() }'; say2 "NEW every tracked .lean"
base; put $F <<< 'pub fn score(r: &Path) -> usize { walk(r.join("src/toolchain/benchmarks").join("proof")) }'; say2 "NEW join(proof)"
base; put scripts/proof/kinds-run.sh <<< 'for f in $(git ls-files "*.lean"); do lean $f; done'; say2 "NEW other script takes every .lean"
base; put src/later.c <<< '/* later (some day) */ int other(void) { return 0; }'; say2 "NEW target only in a comment"
base; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/later.c#later -/"$'\n''theorem later : False := sorry'; say2 "NEW sorry"
base; put proof/waiting/Sub/Later.lean <<< "theorem x : True := trivial"; say2 "NEW subfolder without a note"
