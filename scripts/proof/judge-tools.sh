#!/usr/bin/env bash
# [PROOF-GUARD-MUTANTKIT] What the scripts share that have MutantKit judge proofs and try signatures. Nothing here judges anything.
# Source it with `root` set.
tools="$root/src/toolchain/benchmarks/proof/tools"
guard="$root/scripts/proof/proof-guard"
work="$root/target/proof/compiled"
verdicts="$root/target/proof/mutantkit"
kit=${MUTANTKIT:-/opt/mutantkit}
ELAN_TOOLCHAIN=$(cat "$tools/lean-toolchain")
export ELAN_TOOLCHAIN

# rows FILE: the lines of a list, each field without the spaces around it, joined by ` | `. No comments. Every list is read through this, so that no
# way of writing a line hides it.
rows() { awk -F'|' '/^[ \t]*(#|$)/ { next } { line = ""; for (i = 1; i <= NF; i++) { gsub(/^[ \t\r]+|[ \t\r]+$/, "", $i); line = line (i > 1 ? " | " : "") $i } print line }' "$1"; }

# proof_files: the path of every proof file in the manifest that is held against code. One held against a document counts for nothing, and says so itself.
proof_files() { rows "$guard/manifest.txt" | awk -F' [|] ' '$2 == "proof" && $3 !~ /\.md$/ { print $1 }'; }

# path_of PROOF FIELD: that field of the proof file's line in the manifest: 1 its path, 3 what it is held against. No two proof files share a name (alike).
path_of() { rows "$guard/manifest.txt" | awk -F' [|] ' -v proof="/$1.lean" -v field="$2" '$2 == "proof" && substr("/" $1, length($1) + 2 - length(proof)) == proof && !seen++ { print $field }'; }

# alike: each file name that two proof files have. MutantKit and the signatures know a proof by its name.
alike() { proof_files | sed 's|.*/||' | sort | uniq -d; }

# module_file MODULE: the file of a module of ours; empty for one of Lean's.
module_file() {
  local file=${1//.//}.lean
  if [ -f "$tools/$file" ]; then echo "${tools#"$root/"}/$file"; return; fi
  rows "$guard/manifest.txt" | awk -F' [|] ' -v file="/$file" '($2 == "source" || $2 == "lemmas") && substr($1, length($1) - length(file) + 1) == file && !seen++ { print $1 }'
}

# stands_on FILE: `module=file` for everything of ours that a file imports, each after what it imports itself.
stands_on() {
  local import file
  while read -r import; do
    file=$(module_file "$import")
    if [ -z "$file" ] || [[ " ${reached:-} " == *" $import "* ]]; then continue; fi
    reached="${reached:-} $import"
    stands_on "$root/$file"
    echo "$import=$root/$file"
  done < <(sed -nE 's/^(public )?import +([^ ]+).*/\2/p' "$1")
}

# counts FILE: whether a proof file claims to count [PROOF-GUARD-KIND].
counts() { ! head -10 "$root/$1" | grep -E 'FOR EXPLANATORY VALUE ONLY|CONSTRUCTED, NOT YET PROVEN|IR PROOF, NOT COUNTED YET' > /dev/null; }
counted_file() { counts "$(path_of "$1" 1)"; }

# fitting GIGABYTES: how many checks that each take so much memory this machine has room for, and never more than its cores.
fitting() {
  local cores fit
  cores=$(getconf _NPROCESSORS_ONLN)
  fit=$(awk -v each="$1" '/^MemAvailable:/ { print int($2 / 1000000 / each) }' /proc/meminfo 2> /dev/null || true)
  [ "${fit:-$cores}" -ge 1 ] || fit=1
  echo $((${fit:-$cores} < cores ? ${fit:-$cores} : cores))
}

# emit OSPREY OUT PROGRAM MEMORY [wasm32]: the IR a compiler makes of an Osprey program, for this machine or for wasm32.
emit() { "$1" "$root/$3" --llvm "--memory=$4" "--target=${5:-native}" > "$2"; }

# why LOG: the first complaint in it, on one line.
why() { (grep -m1 -E 'error|REFUSED|FAILED' "$1" || tail -1 "$1") | sed "s|$root/||g"; }
