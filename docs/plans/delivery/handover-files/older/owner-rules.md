# When a loop may change its list in place: accumulator.rs

`owner-rules.patch` applies on 4fbf30e9 of `feat/overwatch-and-proof-kernel`. Nothing of it is on the branch.

**Done**
- `osprey-codegen/src/tco/accumulator/owner_rules.lean`: the rules `allowed` and `inside`, in the subset that osprey-lean writes Rust from (not yet run through it).
- `OwnerRulesProofs.lean`: Lean 4.25 accepts it in about 20 seconds, with no `sorry` and only the standard axioms. `granted_list_has_one_holder` says that where the walk grants the right, no version of the list gets another holder in any number of rounds.

**Until the first step below is done the theorem is about no shipped code. It counts for nothing.**

**Missing**
1. Add `osprey_lean::build_rust("src/tco/accumulator/owner_rules.lean")?` to `osprey-codegen/build.rs`, and include the result in `accumulator.rs`.
2. In `accumulator.rs`, replace `only_reads`, `next_version`, `step`, `in_block`, `each_arm` and `binds` with one walk that has the shape of `Part.walk`: report the kind of each part and the place of each part inside it, and ask the two rules. Points to keep:
   - Call `unwrap_block` before giving a part its kind.
   - Report a part as `insert` only for an insert builtin that the program has not redefined, with exactly two arguments, none named.
   - Report `keeper`, naming a version, for a block or arm that binds a version's name or a list builtin's name again. In role 0 or 5, a statement of a block is code the walk does not enter.
   - Report `loan` for the first argument of a reading builtin that is not redefined, or where `borrows_arg` says yes.
   - In role 3, report anything but a `match`, a block with statements or the self call as `leave`, and refuse it if it names the loop's function.
   - `deferred_ok`, `sites` and `inserts` are set along the walk today. Keep setting them at the same points.
3. Add the source and the proof to `scripts/proof/proof-guard/manifest.txt`, and a target like `_test_divisor_math_proofs` to `scripts/make/proof.mk`.
4. Break the rules and see the proof fail, for example by letting role 0 take kind 1.
5. Two people who did not write it have to sign it. I wrote it, so I can't.

**What the theorem does not cover**
- That the walk reports the body as it is, and that a callee on loan keeps no part of the list (`arc/views.rs`).
- That a version is changed in place only at the last use of its name. Other code decides that.
- The two other ways a fold gets the right: `borrowing_insert` and `record::source`.

**What the generator lacks to write the walk too:** inductive types, recursion over them, and sets of names.

**Check for the change:** `/mnt/project-files/osprey/proof-check/shared-lists/` holds a program generator (`fuzz.py`, `runf.sh`) and three hand-written programs with their expected answers. All pass today under GC and ARC. The paths in `runf.sh` point at my machine.

# Signatures left open
- `ArcCountProofs.fits_header`: not signed. It waits for its "If this is false" sentence. The break to use: in `dup`, `-1` becomes `4294967297`, which makes the theorem false at 2147483647. I have not run that one.
- My list signatures need renewing once `list_rules.lean` stops changing.
- Ten range sentences need the fix in `proof-check/signatures/tidy/range-sentences-fix.patch`, if the author has not pushed it yet.
