# list_rules.lean: half done, for Fable

Pushed: 9a272831 on feat/overwatch-and-proof-kernel. All theorems there check, 42 planted breaks are refused,
and the runtime builds.

`list-rules-wip.patch` applies on 9a272831. It does NOT check yet.

## In the patch
- Code: canFillTail and the tail half of canFillFront take only levels 2 and 3 (were `>= 2`), and canFillTail refuses
  a negative slot. 10 new planted breaks (branch 33, ownSpine 4, quad 4097, first cap 65, chunk start +1, ...).
- Proofs: the mirrors are replaced. `Step` names each runtime operation that records a level and says which parts it
  allocates (tail, front, tree). Each write rule then has an iff: yes exactly when the slot is in bounds and no other
  list reaches that part. Also: an ownership word outside 0..3 writes nothing; join, capacity, slice bound (stated as
  "number of places before index"), chunk readable, chunk start, chunk run.

## Missing
Three of the five kept (previously signed) theorems need their proofs updated for the new code:
- share_revokes_every_write: the goal for canFillTail now has `0 ≤ m → branch ≤ m` with `0 = ownSpine` in the
  hypotheses; unfold ownSpine and simp.
- append_then_fills_until_full: needs `0 ≤ tailCount` as a conclusion side (statement becomes `0 ≤ c ∧ c < 32`), or
  drop it: tail_written_exactly_when_safe covers it.
- next_cap_grows_and_fits: used next_cap_exact, now removed. Take the `exact` block from capacity_grows.
The new theorems reported no errors, but the file has not compiled as a whole. After that: source-breaks,
rules-agree, `make _runtime`, C checks list_tests and list_take_{gc,arc}_tests.

## Weak points for signers
- `Step` is hand-written from list_runtime.c. That it matches what the C allocates is not proved.
- Nothing proves the tree returns the leaf that holds the list's elements (not claimed by any theorem).
