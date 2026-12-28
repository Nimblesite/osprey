#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Who signed a proof file. Source it with `root` set.
guard="$root/scripts/proof/proof-guard"

# signatures_of PROOF...: the lines of signatures.txt about these proofs.
signatures_of() { grep -E "^[^#]*/($(IFS='|'; echo "$*"))\.lean#" "$guard/signatures.txt" || [ $? -eq 1 ]; }

# twice_signed PROOF: a theorem of the file has two signatures.
twice_signed() {
  awk -F' [|] ' -v file="/$1.lean" '{ split($1, at, "#") } !/^ *#/ && substr(at[1], length(at[1]) - length(file) + 1) == file && !seen[$1 FS $3]++ && ++signers[$1] == 2 { found = 1 }
    END { exit !found }' "$guard/signatures.txt"
}
