set -uo pipefail
here=/home/user/osprey/scripts/proof; work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; repo=$work/repo; cases=0; failed=0
source "$here/proof-guard/test-repository.sh"
say2(){ if run; then echo "GREEN  $1"; else echo "red    $1 :: $(grep -m1 -i 'waiting\|generate' $work/out | cut -c1-150)"; fi; }
banner="${banner:-FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION}"
F=proof/osprey-proof-coverage/src/figures.rs
fresh; put $F <<< 'pub fn score() -> usize { walk("src/toolchain/benchmarks/proof/waiting/") }'; say2 "control: names the folder"
fresh; put $F <<< 'pub fn score() -> usize { walk("src/toolchain/benchmarks/proof") }'; say2 "walks the parent folder"
fresh; put $F <<< 'pub fn score(r: &Path) -> usize { walk(r.join("proof").join("waiting")) }'; say2 "join(waiting)"
fresh; put proof/osprey-proof-coverage/src/score/deep.rs <<< 'pub fn score() -> usize { walk("x/proof/waiting/") }'; say2 "module in a subfolder"
fresh; put proof/osprey-proof-coverage/src/manifest.rs <<< 'pub fn score() -> usize { walk("x/proof/waiting/") + 1 }'; say2 "score inside exempt manifest.rs"
fresh; put scripts/score-run.sh <<< 'lean src/toolchain/benchmarks/proof/waiting/Later.lean'; say2 "score shell script compiles it"
fresh; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: something, some day -/"$'\n''theorem later : True := trivial'; say2 "Would generate names no function"
fresh; put proof/waiting/Later.lean <<< "/- $banner"$'\n'"   Would generate: src/nowhere.c#nothing -/"$'\n''theorem later : True := trivial'; say2 "Would generate names a missing file"
