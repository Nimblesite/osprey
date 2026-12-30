# Signed theorems whose assumptions nothing backs

Repo Nimblesite/osprey, branch `feat/overwatch-and-proof-kernel`. Signatures deleted in 17f2c616 (127 lines, 56 theorems). No proof file or source was changed.

- 18 files had signatures; the conditions in all 18 were read. The score tool's auditor was run on the 16 that generate code. It was not run on EmittedOperators and EmittedOperatorsWasm.
- 76 signed theorems are left: 75 with two or more signers, 1 with one (`mulWide_exact`).
- `check-signatures.sh`, the proof guard and the score were not rerun after the deletion.
- "Tool" = the auditor lists an assumption with nothing named for it, so the score tool rejects it. "Reading" = something is named, but it does not enforce the assumption, or it is a condition the tool does not list.
- Naming a check is right only when it really enforces the assumption. Otherwise prove it or change the code.

Proof files are in `src/toolchain/benchmarks/proof/tools/`. Runtime files are in `src/toolchain/compiler/runtime/`, codegen in `src/toolchain/crates/osprey-codegen/src/`, bounded in `src/osprey/packages/bounded/src/`.

## CheckedMathProofs.lean (8, tool)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| addSigned_exact, subSigned_exact, mulSigned_exact, addUnsigned_exact, subUnsigned_exact, mulUnsigned_exact | the overflow answer is false | The flag is handed to the caller by `arithmetic/checked.rs`; nothing named or proved says every caller stops on it. Saturating arithmetic uses the flag to pick a bound instead. The `*_right_iff` theorems in ExactArithmeticProofs.lean say more with no assumption, and are still signed |
| divSigned_exact | both fault answers are false | `int_division` in `arithmetic/checked.rs` guards both, except where `may_be_zero` / `may_pass` rule the fault out. Not named. `divSigned_right_iff` assumes nothing |
| remSigned_exact | the zero answer is false | `int_remainder` guards it, except where `may_be_zero` rules it out. Not named. `remSigned_right_iff` assumes nothing |

The slowdown patch in `builder/arithmetic-slowdown.patch` changes this generated code and has not landed.

## DivisorMathProofs.lean (1, tool)
| overflow_check_exact | `divSigned` reports an overflow (left of an arrow inside the claim) | A condition on the code's own answer. State it without the arrow, e.g. as an equation or iff |
|---|---|---|

## FoldMathProofs.lean (1, tool)
| remainder_exact | divisor ≠ 0 | Enforced: `osprey-types/src/arithmetic.rs`, the arm `"%" if right != 0`. The theorem does not name it |
|---|---|---|

## LayoutMathProofs.lean (1, tool)
| aligned_is_the_least_multiple | `real`: alignment ≥ 1 | `align_up` in `c_struct.rs` checks only `aligned_fits`, not the alignment. `lower_field` passes `bits / 8`, 1, or the pointer size, and nothing there refuses 0 |
|---|---|---|
| same | `m` is a multiple and not below the offset (inside the claim) | This is what "least" means, but the tool lists it as unnamed |

## ScoreMathProofs.lean (1, tool)
| pointsAt_best_case | the first `pointsAt` answered false | `isPointedAt` / `mayMatter` in overwatch's `evidence.ospml` ask it. Not named |
|---|---|---|

## HostRulesProofs.lean (2)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| random_draw_fits (tool) | count > 0, for the last part | `host_info.h` asks `osp_random_count_ok`, which accepts 0 too. The 0 case needs its own answer in the claim |
| path_failure_kept | no assumption | Already on a `# refused:` line as a mirror of the code, yet still had one signature. Deleted |

## IntervalMathProofs.lean (18)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| sum_range, difference_range, product_range, quotient_range, remainder_range, mask_range (reading) | `hx`, `hy`: each operand's value lies in the range worked out for it | They name `intervals.ospml#at`, which works the range out and checks no value. It needs a proof over the whole expression that `at` is right |
| narrowed_keeps, narrowed_exact (reading) | `hx`, `hy`: as above. `h`: the comparison held. `narrowed_exact` also `is`: the relation is one of six | They name `tighten`, `refineSide`, `truthBinary`, `relationOf` in `narrow.ospml`. None checks a value. `relationOf` does only give 0 to 5; the rest is unproved |
| sum_known, difference_known, product_known, covers_iff, mask_known, product_exact, quotient_exact, remainder_reached (reading) | `ha` and/or `hb`: low end ≤ high end | `bounds.ospml#ranged` checks it. `literal`, `anyInt` and `join` in `builtins.ospml` make ranges without `ranged`. They look right by reading, but `join` has no proof. Sending them through `ranged` would enforce it |
| mask_reached (tool) | `ha`, `hb` as above, plus `0 ≤ aLo` and `0 ≤ bLo` inside the claim | The last two are unnamed |
| flipped_iff (tool) | the relation is one of six, inside the claim | `relationOf` gives only those. Not named |

## IntervalHullProofs.lean (5, tool)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| greatest_range, least_range | each value lies in its range | As for `sum_range` |
| shift_range | the value and the count lie in their ranges | As for `sum_range` |
| a_shared_number_overlaps | one number lies in both ranges | A condition of the claim, unnamed |
| shift_reached | `counts`: cLo ≤ cHi. `low`: 0 ≤ cLo. `high`: cHi < 64 | `shiftRightInterval` in `builtins.ospml` checks none before the call. `countKnown` in `interval_hull.lean` branches on the count and falls back to a wider range |

## ChannelRulesProofs.lean (5, tool)
`capacityOk` is enforced by `fiber_channels.h#channel_create`; that part is fine.
| Theorem | Assumes | In the shipped code |
|---|---|---|
| channel_is_a_queue, every_cell_inside_buffer, reachable_buffer_in_range | parts inside the claim: `match` in `run` / `answers`, `if` in `InRange` | The auditor flags these. They may be only how the helper definitions are written: check that before changing anything |
| put_adds_at_the_back, take_removes_the_front | `range`: the buffer is in range, backed by `reachable_buffer_in_range`; the same `if`; for take also `count = 0` | `range` falls with the theorem it leans on |

## ProcessTableProofs.lean (6)
| Theorem | Condition | In the shipped code |
|---|---|---|
| only_its_release_ends_a_handle (tool) | the event is not this handle's release | An `∨` in the claim |
| claim_answer_is_true (tool) | which of three cases holds | An `∨` in the claim |
| near_handles_have_their_own_slots (tool) | both handles ≥ 1 | `processSlot` takes any number, and no check is named |
| released_handle_never_returns (reading) | the handle was already issued (`next ≤ wanted ∨ …`) | Nothing named refuses a release of a number not issued yet |
| issued_number_is_spent (reading) | the claim gave a handle (`claimed < 1 ∨ …`) | A condition on the code's own answer. Doubtful, so deleted |
| dead_handle_stays_dead (reading) | the handle was live and then dead, from the empty start table | A condition on the code's own answers. Doubtful, so deleted |

## WaitRulesProofs.lean (4, tool)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| wait_ends_with_its_budget | `began`: started ≤ now | Names `fiber_deadline.h#fiber_cutoff_remaining_ms`, which reads the clock and compares nothing with the start. `wait_rules.lean` itself says "not proved: that the clock never goes back" |
| same | started ≥ 0 and budget > 0 (`∨` in the claim) | `cutoffMs` handles the other cases; `no_budget_or_clock_waits_for_nothing` is about them |
| no_budget_or_clock_waits_for_nothing | `began` as above, or the clock failed. `none`: no budget, or a failed clock | `began` as above; `none` is unnamed |
| response_gets_its_limit | limit ≥ 0 and `started` not within `limit` of the largest int (`∨` in the claim) | `http_server_response.c#write_time_left` passes the constant `HTTP_WRITE_TIMEOUT_MS`; nothing checks `started` against the top of the range |
| sleep_ends_by_the_deadline | `0 ≤ left`, `0 ≤ wanted` (inside the claim) | `sleepMs` handles negatives; the claim leaves them out |

## GpuFaultRulesProofs.lean (4, tool)
| Theorem | Assumes | In the shipped code |
|---|---|---|
| every_fault_is_read_back, refusal_names_the_fault, first_failing_lane_wins | `Lane`: 0 ≤ lane < 1073741823 and kind is 1, 2 or 3 | `gpu_device_lib.metal#osprey_publish_fault` packs any lane and kind it gets and checks neither. `gpu_fault_rules.lean` itself says it is not proved that kernels publish their own lane number |
| first_failing_lane_wins | also `before`: first lane < second lane | The case the claim is about, unnamed |
| chunk_stays_inside | `some`: base ≥ 0. `left`: base < count. Also `mayFail` inside the claim | `gpu_runtime.c#launch_chunks` starts at base 0 and stops at base = count, but `osprey_gpu_launch` refuses only a count below 0. **With count 0 it asks for a chunk while base = count, so `left` is false and 0 lanes are dispatched.** Read from the code, not run |

## Signatures kept on theorems with a condition
| Theorem | Enforced by |
|---|---|
| sum_exact, difference_exact, product_exact, negation_exact (FoldMath) | `osprey-types/src/arithmetic.rs`: `x_fits(..).then(..)` |
| fieldEnd_exact (LayoutMath) | `c_struct.rs#field_end`: `if end_fits` |
| ffi_index_exact, ffi_element_stays_inside (HostRules) | `ffi_runtime.c`: `osp_ffi_borrow` asks both; `osp_ffi_allocate` makes a cell only from an accepted span, and `element` checks the index against it |
| buffer_holds_every_cell (ChannelRules) | `fiber_channels.h#channel_create` |
| an_overlap_has_a_number (IntervalHull) | `builtins.ospml#meet` passes `overlaps` to `ranged` |
| concat_flat_stays_inside (ListRules) | says what each answer of the rule means; the auditor lists no assumption. Its caller, `list_flat.h:195`, was not read further |
| the six comparisons in EmittedOperators and EmittedOperatorsWasm | the parameter type `i64` |
