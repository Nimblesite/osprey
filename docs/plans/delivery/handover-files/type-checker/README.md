# Review of the issue 995 type checker change (stopped early, handed over)

Compared: released 0.51.2 (`/usr/local/bin/osprey`) with fix/release-blockers @ e60cd7ef (`target/debug/osprey`, `make -s _runtime` first), `--memory=gc` and `arc`, `OSPREY_ARC_DEBUG=1`.

## Rerun
`python3 gen.py m && ./matrix.sh m` (same for gen2/m2, gen3/m3; paths in the scripts point at /tmp/atk, change them). `exp2.sh` prints one compiler's output per program (`NEWBIN=` picks it); `oracle*.py` score those against expected values worked out by hand rules, not by either compiler.

## Cleared on e60cd7ef
- m (1,368 programs, a generic value kept in a let and used at one type; 19 shapes x 9 value types x 8 placements): 2,112 runs right, 0 wrong, 0 leaks, 360 refused. Nothing 0.51.2 ran is refused.
- m2 (931 programs, the kept value used at two types): 0 wrong, 0 leaks on the branch. See `m2/oracle2-output.txt`.
- 8 hand-written handler programs, the 5 handover programs, and the 71 runnable programs under src/osprey/examples and tests: no regression (`corpus-results.txt`).
- `cargo test -p osprey-types -p osprey-codegen`: all pass except `registry_classifies_the_compilers_ambient_builtin_inventory`, which needs `make downstream`. `lowering_6::a_still_generic_lambda_with_no_slot_at_all_is_rejected` passes on e60cd7ef.

## Open: 10 programs 0.51.2 ran correctly and the branch refuses (`m2/regress.txt`)
All one shape: a local `let it = <generic closure>` inside a generic function, used at the function's parameter type and at a second type, e.g. `fn r(p) = { let it = compose(id, id); let v = it(p); let w = it([1.5]); ... }`. 0.51.2 was right only where both types are pointers (lists, strings); with int and float in the same shape it printed 1.0 for 1.5. The branch refuses all of them ("the generic function `id` as a function value" or "a closure value with a still-generic type"). Not judged: accept as an honest refusal, or support it.

## Open: wrong answers and leaks that 0.51.2 has and the branch fixes (need an issue or a comment on 995)
- `let it = id(fn(x) => x)` at top level, `it(1.5)` prints `1.0`. Not in a generic function, so not issue 995's shape. Programs `m/idOfFn-float-top1.osp`, also lists and records (24 runs).
- m2: 174 runs with a wrong value on 0.51.2 (`old BAD` in `m2/oracle2-output.txt`), e.g. a handler in a local let of a generic function: `let it = reading("Ada"); it(fn() => p); it(fn() => 1.5)` prints `7 1.0`, with a list it prints `<handle>`.
- m2: 21 arc runs on 0.51.2 that don't end with 0 live objects (`old LEAK`, record values).

## Not done
- m3 (2,673 programs: the kept value reached through mapList, apply, a record field, a returned function, nested functions, foldList, match): run on both compilers (`m3/results.txt`, the `.diff` files hold both outputs), NOT scored against expected values. Nothing 0.51.2 ran is refused. 124 runs where both ran and the outputs differ (WRONG_DIFF) and 1,052 that only the branch compiles (NEWLY_OK) still need their values checked: write oracle3.py as oracle2.py is written (expected value = the value shown, `[v]` for the mapList use).
- `--memory=ownership`, ML and Dart flavors, modules and projects, the package manager's API tests.
- Reading mentions.rs / info.rs / closure*.rs line by line. No code was changed and there are no commits.
