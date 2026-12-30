# Match search: handover (2026-12-30)

`match-search.patch` applies to `fix/release-blockers` at f8dc2e0d. It replaces `match-search` and `match-search-2`. Nothing of it is pushed or committed.

## Done
- `osprey-types/build.rs` writes the search from `match_space.lean` and `match_search.lean` in `src/pattern/usefulness/`. The handwritten search in `usefulness.rs` and `matrix.rs` is gone; `render.rs` is new; `failures.rs` uses the generated types.
- `make _test_match_search_proofs`: Lean accepts `MatchSearchProofs.says_what_is_missing`. When the search finds nothing, no value escapes. When it names a value, that value is missing; this half leaves out open record patterns (`{ a: 1, .. }`). Axioms: propext, Classical.choice, Quot.sound.
- The osprey-types tests pass with it: 1138 and 34. The release compiler builds.
- It counts for nothing until MutantKit passes it and two others sign it.

## Left
1. Clippy is red on the generated Rust: identical match arms, `&Option<T>`, `Option::map` by hand, one single-pattern `match`, and the wildcard import in `usefulness.rs`. Suppressing is not allowed: change the Lean source (then the proofs) or the generator.
2. osprey-lean needs its own test for `calls_with` (`tree/types.rs`): a self-call that goes on with another list is plain recursion, not a walk. `shipped.rs` could take the match search too. The osprey-lean suite has not run since the rebase.
3. `trees-agree-with-lean.sh agree-match-space` (already in `proof.mk`) fails: `Slot` has no `ToExpr`.
4. Compare the old and new compiler on every program and on the failscompilation goldens. Not run. The osprey-types tests that pin witnesses are the only check so far. Witnesses may show a literal where the old search showed `_`.
5. Tests first for `cases/`: `b.osp` is a complete match that the old search refuses ("no arm for `P { a: false, b: _ }`"). `a.osp` passes `--check` and fails to compile ("cannot find `b`"): a separate bug, not looked into, no issue filed. Check if a release has either one; then an issue is needed.
6. A closed record pattern `{ a, b }` beside `P { .. }` on the same record type still counts as another constructor, so the search errs on the safe side: it may refuse a complete match.
7. For an `any` scrutinee the reachability of a constructor arm after arms of another type is outside the theorem (`fits` is false there).
8. Records: `authors.txt` for the new Lean files and `match_*.lean` (author session_01Rmp6ZJ1N6UuVbAgU6GsKEz), `seconds.txt`, spec 0007 and `MathToCode.md`, `docs/plans/proofs/error-model-theorems.md`. Then `proof-guard.sh`, `repo-rules.py`, `spec-links.mjs`, and MutantKit: `compiled-proofs.sh --judge COMPILER MatchSearchProofs`.
9. Then the `implicit-failure` lint [ERR-MATCH] on top (plan line 46). The Auditor's order: the spec first, then the definition. If the search can't be said without the code, it isn't a spec.

`older-fiber-rework-12195024.patch` is an old stash that the pushed fiber proof replaced. Kept only so that nothing is lost.

Seen while handing over: with the new compiler `cases/b.osp` passes the match check and then hits the bug of `a.osp`.
REGRESSION to fix before a push: `cases/c.osp` (a record pattern on a union, which is an error) now also gets a wrong second error, "This match arm can never run".
`record_fields` says that a union's constructor has no record fields, so the search finds nothing for the open pattern.
