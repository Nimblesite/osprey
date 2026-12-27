#!/usr/bin/env bash
# [PROOF-COVERAGE-PARTS] One run of the score over several machines. Each part checks and breaks its share of the proofs and
# packs what it signed; the join takes the packs of one run and nothing else. A share is worked out from the breaks and the
# signatures that each proof has, so there is no list to keep. Source it for score-run.sh with `root` set, in a run that
# `run-id.sh --start` began: everything here goes into the folder that it emptied.
guard="$root/scripts/proof/proof-guard"

# generated_proofs: every proof held against a Lean source that shipped code is generated from.
generated_proofs() { sed -nE 's/^[^#]*\/([A-Za-z]+)\.lean \| proof \| [^|]*\.lean .*/\1/p' "$guard/manifest.txt"; }

# compiled_theorems: every proof about compiled code.
compiled_theorems() { awk -F' [|] ' '!/^#/ { n = split($5, one, " "); for (i = 1; i <= n; i++) print one[i] }' "$root/scripts/proof/compiled-proofs.txt" | sort -u; }

# weights: `cost<TAB>proof` of each generated proof. A signature's break is asked more questions than one of ours.
weights() {
  local proofs source out breaks signatures
  for proofs in $(generated_proofs); do
    out="$root/target/proof/weights/$proofs"
    source=$(awk -F' [|] ' -v proof="/$proofs.lean" '$2 == "proof" && $3 ~ /\.lean$/ && substr($1, length($1) - length(proof) + 1) == proof {print $3}' "$guard/manifest.txt")
    mkdir -p "$out"
    "$root/target/release/proof-coverage" --repo "$root" breaks "$source" "$out" > /dev/null 2>&1 || true
    breaks=$(find "$out" -name '*.lean' | wc -l) signatures=$(signatures_of "$proofs" | wc -l)
    printf '%s\t%s\n' "$((breaks + 2 * signatures))" "$proofs"
  done
}

# share N/M: the proofs of one part. The heaviest goes first, each to the part with the least work so far.
share() {
  weights | sort -t$'\t' -k1,1nr -k2,2 | awk -F'\t' -v part="${1%/*}" -v parts="${1#*/}" '
    { least = 1; for (i = 2; i <= parts; i++) if (load[i] < load[least]) least = i
      load[least] += $1; if (least == part) print $2 }'
}

# signatures_of PROOF...: the lines of signatures.txt about these proofs.
signatures_of() { grep -E "^[^#]*/($(IFS='|'; echo "$*"))\.lean#" "$guard/signatures.txt" || [ $? -eq 1 ]; }

# signed_files FOLDER: `run<TAB>hash<TAB>path` of everything signed there.
signed_files() { cat "$1"/target/proof/signed/*.txt | sort -u; }

# pack NAME: this part's signed files, its signatures of them and its steps, in target/proof/pack/NAME.
pack() {
  local out="$root/target/proof/pack/$1" file
  mkdir -p "$out/target/proof"
  cp -R "$root/target/proof/signed" "$root/target/proof/steps.txt" "$out/target/proof/"
  signed_files "$root" | cut -f3 | while read -r file; do
    mkdir -p "$out/$(dirname "$file")"
    cp "$root/$file" "$out/$file"
  done
}

# signed_as_is FOLDER: nothing in the pack is from another run, or was changed after the part signed it.
signed_as_is() {
  local part=$1 run hash file ours
  ours=$(cat "$root/target/proof/run")
  while IFS=$'\t' read -r run hash file; do
    [ "$run" = "$ours" ] || { echo "$(basename "$part") is from the run $run, not from $ours" >&2; return 1; }
    [ "$(git hash-object --no-filters "$part/$file")" = "$hash" ] || { echo "$(basename "$part"): $file is not what the part signed" >&2; return 1; }
  done < <(signed_files "$part")
}

# unpack FOLDER: takes one pack into this run. What each part says of its signatures goes into the one file that has them all.
unpack() {
  local part=$1 file signed="target/proof/breaks/signed.txt"
  signed_files "$part" | cut -f3 | grep -vxF "$signed" | while read -r file; do
    mkdir -p "$root/$(dirname "$file")"
    cp "$part/$file" "$root/$file"
  done
  mkdir -p "$root/target/proof/signed" "$root/target/proof/breaks"
  find "$part/target/proof/signed" -name '*.txt' ! -name signed-breaks.txt -exec cp {} "$root/target/proof/signed/" \;
  cat "$part/$signed" >> "$root/$signed"
}

# ended_well FOLDER: every step that the part began has to be done.
ended_well() {
  local wrong
  wrong=$(awk -F'\t' '{ last[$1] = $2 } END { for (name in last) if (last[name] != "ok") print name }' "$1/target/proof/steps.txt" | paste -sd, -)
  [ -z "$wrong" ] || { echo "$(basename "$1") failed: $wrong" >&2; return 1; }
}

# nothing_missing: every proof has its answer and every signature was tried. A part that is not there took some of them.
nothing_missing() {
  local proof tried wanted
  for proof in $(generated_proofs) $(compiled_theorems); do
    [ -f "$root/target/proof/answers/$proof.answer" ] || { echo "no part checked $proof" >&2; return 1; }
  done
  wanted=$(grep -cvE '^ *(#|$)' "$guard/signatures.txt") tried=$(wc -l < "$root/target/proof/breaks/signed.txt")
  [ "$tried" -eq "$wanted" ] || { echo "$((tried)) signatures were tried and there are $wanted" >&2; return 1; }
}

# unpack_all FOLDER: the packs of every part of this run.
unpack_all() {
  local part
  for part in "$1"/*/; do
    { ended_well "${part%/}" && signed_as_is "${part%/}" && unpack "${part%/}"; } || return 1
  done
  nothing_missing && bash "$root/scripts/proof/run-id.sh" --sign signed-breaks "$root/target/proof/breaks/signed.txt"
}
