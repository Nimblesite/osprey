# arc count and reclaim, handed over 2026-12-27 by the fake-memory-proofs thread

Patch: arc-count-and-reclaim.patch, made on 73051412 (feat/overwatch-and-proof-kernel). Apply with `git apply`.
Already on the branch: arc_let_go and arc_hold (memory_arc.c), EmittedArcCount.lean's 8 step theorems, arc_count.lean.

## In the patch, checked by Lean on the release-flag IR
- EmittedArcCount.every_sequence: from n owners, any retains and releases, reclaimed once when releases catch up with n plus retains, else never (plain counting). The 8 step theorems become private.
- EmittedArcCount.never_reclaimed_past_the_limit.
- EmittedArcReclaim.raw_freed_once, string_freed_once: the shipped arc_release_zero_locked, any size. A planted double free and a planted leak each broke both.
- Needs: noinline arc_pool_keep and arc_drop_masked (memory_arc_drop.h); ir-import.sh takes a range on a call answer and freeze.

## Not finished
- The arc-ir-lean.sh gate with these additions never finished a run (two runs hit a 590 s limit). Kernel replay axioms for the new theorems are guesses.
- _test_arc_count_proofs FAILS with the patch: ArcCountProofs keeps only fits_header, so the guard says no theorem is about counted or frees.
- arc_count.lean's 4 functions: counted and frees have no signable theorem. Nothing here is signed.
- fits_header's sentence is in the patch and not on the branch.

## Since written
The branch is at 3717f160 and already has fits_header with its sentence, so nothing was pushed. The patch no longer applies whole: skip its ArcCountProofs.lean hunk, and redo the ci.yml, proof.mk and manifest lines by hand if they fail.
