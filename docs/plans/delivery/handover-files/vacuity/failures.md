# Theorems that stay true for useless code

Checked at 99742d3a2. "Lean" means that Lean accepted the statement about the wrong code (the files beside this one).
"Read" means that it follows from the statement and was not run. Every fix has to keep or strengthen the claim.

## Signed before, now withdrawn

| Theorem | Wrong code that it accepts | How shown | What a fix has to say |
|---|---|---|---|
| All 8 in EmittedLinuxDeadline and the same 8 in EmittedWindowsDeadline | A poll that always answers 0 passes 7 of them (`late_work_ends` is the exception, and a poll that always answers 1 passes that). A commit that always answers 0 passes `late_result_is_refused` and `accepted_result_stays`. | Read | One theorem for each system: what poll, ended and commit answer after any history, exactly, in both directions, and outside a fiber |
| PositivityProofs, all 5 | `declared` always answers `[]`, so no declaration is ever looked at. The whole unchanged proof file still compiles. | Lean | `Takes` and `Leads` written with `Map.lookup` or the entries, not with the shipped `declared`, `parametersOf`, `owner` |
| replacements_compose | `mapTypeVars` hands the type back, or always answers the same type | Lean | What the type becomes, against a specification of its own |
| mapped_mentions_iff | `anyTypeVar` always answers no | Lean | The same |
| no_such_variable_iff_unchanged | Both at once: never replaces, never finds | Lean | The same |
| ArcCount fits_header | `counted` and `frees` always answer no | Lean | The exact count and answer of `dup`, `drop`, `counted`, `frees` as integers |
| ArcCount frees_iff_drop_empties | The same two | Lean | The same |
| shields_roundtrip | enter and leave both hand the count back | Lean | Drop it: `enter_finally_shields` says it properly |
| asks_clock_iff_clock_matters | `asksClock` and `isOver` always answer no | Lean | What `isOver` answers, exactly, joined with the clock being read only when it matters |
| skipping_the_clock_changes_nothing | `isOver` always answers no | Lean | The same |
| first_failing_lane_wins | `lane * 8 + kind`: past 32 bits, so the device cuts it off and a later lane wins | Read; the overflow was computed | Join with `every_fault_is_read_back` |
| chunk_stays_inside | One lane for each dispatch whenever the kernel may fail | Read | A kernel that may fail runs all that is left, or exactly the most that fit |

## New or repaired, not signed

| Theorem | Wrong code that it accepts | How shown | What a fix has to say |
|---|---|---|---|
| next_cap_grows_and_fits | Always ask for 2147483647 elements | Lean | Also at most `max 64 (4 * cap)`, and at least twice `cap` |
| EmittedFlatListGrowth flat_next_cap_grows | The same | Read | The same |
| share_revokes_every_write, partial_append_never_hangs_chunks; in the emitted files share_revokes_all_writes, share_revokes_all_flat_writes, append_partial_never_grants_spine, prepend_never_grants_spine, prepend_front_never_grants_tail_front, prepend_front_never_fills_tail | Every rule always answers no | Lean for the shape | One theorem for each rule: allowed exactly when |
| append_then_fills_until_full | `ownAfterAppend` always answers 3, the spine right | Read | Join with the partial append |
| concat_stays_in_the_buffer | Always 0, copy | Read | As the source theorem `concat_flat_stays_inside` does: 0 for no other reason |
| every_fault_is_read_back | The word is only the kind, the lane is lost | Computed for lane 23 | Join with `first_failing_lane_wins` |
| signals_tell_apart | A normal exit reports its code plus one | Read | The status itself: the code, or minus the signal |
| chunk_run_holds | `chunkReadable` always answers no | Read | Say when it answers yes |
| fieldEnd_exact | `endFits` always answers no | Read | Assume that the exact sum fits, not that `endFits` says so |
| CheckedMath divSigned_fault | A wrong quotient with the right flag | Read | Delete: `divSigned_right_iff` says all of it |
| mulSignedByParts_same, mulUnsignedByParts_same | Both sides always answer the same thing | Read | The exact product, as `mulSigned_right_iff` does |
| a_contradiction_has_no_number, an_overlap_has_a_number | `overlaps` always yes passes the first, always no passes the second | Read | One theorem, true exactly when some number is in both |
| only_the_last_drop_reclaims, an_extra_hold_changes_nothing | The first: a drop that never lowers a count above 1. The second: a hold that counts nothing, except that it pins the largest count, with a drop that never lowers or reclaims | Read | What `arc_hold` and `arc_let_go` answer and leave, for every count |

## Pass by reading, still to be run in the tool

They fix the answer for every input, and the shipped code stands on one side only: the ten `_right_iff`, slice_bound_inside,
slice_stays_in_the_list, concat_flat_stays_inside, random_draw_fits, win_mode_bits_exact, ffi_valid_span_iff, alignedFits_iff,
endFits_iff, wraps_iff, unsigned_wraps_iff, sleeper_wakes_in_time, enter_finally_shields, wait_ends_with_its_budget,
cutoff_never_wraps, response_gets_its_limit, kind_is_the_remainder, shift_reached, hull_is_least, both_iff, mulWide_exact,
hit_iff_held, compares_as_meant, and the 91 on the operators, flags and the Windows file mode in the emitted IR.
