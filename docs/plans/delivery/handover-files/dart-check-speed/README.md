# Checking big Dart projects (osprey issue #973, stays open): handover

Stopped 29 Dec 2026, about 15:10 Shanghai, on the owner's order. Everything written is pushed: `fix/release-blockers` at 22f68226 (PR #970). No patch is needed; nothing is left unpushed.

## Done and pushed
- Less repeated work in the alias check (71e44281, 77e19b65, a5ce1914), a counting test that fails if the repeats return, and a fix for a missed refusal (a shared list changed by a callback other code keeps) with five test programs.
- 22f68226: first split of the long functions. On it, clippy on osprey-syntax and its 408 tests pass.
- Flosprey's test package, release build: 14.3 s before, 4.1 to 4.6 s after; 0.51.2 takes 2.5 to 2.6 s. Measured before the split, not again after it.

## Not run or unknown
- The osprey-cli Dart suites (dart_flavor, dart_setter_assignments, dart_top_vars_and_ctor_init, dart_host_state) on the pushed state: my one try gave no output in 290 s.
- The comparison of all 1,069 programs on the pushed state. The last one compared an earlier build, before the kept-callback fix: 19 of 1,067 programs differed in their refusals. I judged them sound, but did not read every one line by line.
- clippy on osprey-cli.

## "CI contracts" is red
Run `make _code-rules`. Last run (before merging e9f49bd8, which fixed `missed` and `refusal`): 42 broken. Still to do in `src/toolchain/crates/osprey-syntax/src/dart/`, functions of 20 lines or more:
- alias_again `is_news`; alias_apart `link_worlds`; alias_cells `is_known_with`; alias_doing `do_as`, `names_anew`, `tell_events`, `aged_held`; alias_events `hear`; alias_functions `run_value`, `replay`; alias_given `field_given`; alias_later `later`
- alias_literals `literal_turns`, `literal_built`, `keep_known`, `follow`; alias_near `part`, `reach_from`, `beside`; alias_order `ranks`, `reached`; alias_project `of`; alias_replays `tells`, `settle`, `beside`, `run_from_all`
- alias_scan `new`, `code`; alias_summaries `run`; alias_telling `tell_again`, `refuse_again`; alias_things `met`; alias_told `refuse_missed`, `is_one_of_many`
- constants.rs `followed`, `with_defaults`; parser.rs `parse_stmt` (46) and parser_expr.rs `parse_operand` (77), which grew; osprey-cli tests/dart_flavor/constant_collections.rs `a_change_to_a_constant_collection_is_refused` (22)
- scripts/ci/ci-proof-contract-tests.mjs `assertProofGraph`: asks 76 things, asked 81 before. Another thread's file.

The two tests reported in alias_work.rs: `a_callback_runs_no_more_often_when_there_are_others` and `a_function_is_scanned_no_more_often_when_there_are_others`. 22f68226 puts the asserts in the test bodies. The last run no longer named them, but check on the merged code.

## Speed still missing
- Still slower than 0.51.2 on the Flosprey package (see above).
- menu_anchor.dart alone 14.7 s (0.51.2: 0.18 s). proxy_box.dart and object.dart alone: over 60 s, also before this work (0.51.2: 0.1 to 0.2 s).
- Flutter's 26 suites against 90 s, on the build before the split: icon_button over 90 s and dialog 73 s. scaffold, switch and text_field were over on the build before that and were not timed again.
- Cause found by tracing: groups of functions that call each other (`paint`, `markNeedsUpdate`) grow summaries of about 4,000 cells and 300,000 objects; the same pairs are stored 8 to 30 times. Next idea, untried: merge equal stores in `put_all`/`stores`.

## Scripts (`scripts/`, they use /tmp paths of the old container)
five.sh times five programs; up.sh times the 26 suites; tr.sh and trace.py trace; verify.sh builds a release and compares all programs. verify.sh was just repaired and has not completed a run.
