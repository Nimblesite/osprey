#!/usr/bin/env zsh
# The programs a cross target refuses, held to its list. Sourced by
# run_test_corpus.sh after its main pass, which `OSPREY_CORPUS_PART=lists` ends here.
skips_ok=1
if [[ -n $MANIFEST ]]; then
  # The skip set is PINNED, not merely counted. A skip is a hole in coverage;
  # the only thing that makes one acceptable is that a human agreed to it in
  # review. src/osprey/tests/WASM_UNPORTABLE.txt records every program rejected for a WASM
  # capability AND the diagnostic reason, and compares the actual set to it
  # EXACTLY — in both directions:
  #
  #   * a NEW skip fails the build, so nobody can quietly make a program
  #     unportable, or add one that never runs on this target;
  #   * a REMOVED skip also fails, forcing the manifest to ratchet DOWN when a
  #     feature is ported instead of leaving a stale entry as cover;
  #   * a CHANGED reason fails, so a program cannot start skipping for a
  #     different — possibly accidental — reason under the same line.
  #
  # There is no regeneration flag on purpose. Editing this file is a deliberate,
  # reviewable act; a `--update` switch would turn every new hole into one
  # keystroke. [WASM-TARGET-EFFECTS]
  echo "TEST_CORPUS_SKIPPED=$skipped TARGET=$TARGET (pinned by ${MANIFEST#$ROOT/})"
  for item in $SKIPPED; do echo "  $TARGET skip: $item"; done
  actual=${(F)SKIPPED}
  actual=$(print -r -- "$actual" | LC_ALL=C sort)
  if [[ -f "$MANIFEST" ]]; then
    expected=$(grep -vE '^[[:space:]]*(#|$)' "$MANIFEST" | LC_ALL=C sort)
  else
    expected=""
    echo "MISSING $MANIFEST — the skip set is unpinned." >&2
  fi
  if [[ "$actual" != "$expected" ]]; then
    skips_ok=0
    echo "$TARGET SKIP SET CHANGED. Skips are holes; this set is reviewed, not inferred." >&2
    echo "Port the feature, or justify the change and edit ${MANIFEST#$ROOT/}:" >&2
    diff -u <(print -r -- "$expected") <(print -r -- "$actual") | sed -n '3,$p' | sed 's/^/  /' >&2
  fi
fi
if [[ $CORPUS_PART == lists ]]; then
  source "${0:A:h}/corpus_ownership.sh"
  [[ $fail -eq 0 && $skips_ok -eq 1 && $refusals_ok -eq 1 ]]
  exit
fi
