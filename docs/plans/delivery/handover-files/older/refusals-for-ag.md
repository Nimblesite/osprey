# Proofs I did not sign, and what would fix each

Repo Nimblesite/osprey, branch `feat/overwatch-and-proof-kernel`, judged at 2340a206. Proof files are in `src/toolchain/benchmarks/proof/tools/`.

"Refused" has a `# refused:` line in `signatures.txt`. "Held" has none: fix it and it can be signed.

## Fix the assumption

| Theorem | What is wrong | Fix |
|---|---|---|
| WaitRulesProofs `wait_ends_with_its_budget` (held) | Assumes `started ≤ now`. The function it names reads the clock and compares nothing with the start | Drop the assumption. When `now` is before `started` the same formula holds; only `now < 0` needs its own answer, 0 |
| WaitRulesProofs `no_budget_or_clock_waits_for_nothing` (held) | Same assumption. Without it the claim is false: with no budget and `now` before `started`, `msLeft` answers `started - now`, not 0 | Put that case in the claim, or make the code answer 0 |
| GpuFaultRulesProofs `chunk_stays_inside` (held) | Assumes `base < count`, and says `launch_chunks` loops only while that holds. It is `for (;;)` with `base == count` tested after the dispatch, and `osprey_gpu_launch` refuses only a negative count. A count of 0 reaches it with `base = count` | Assume `base ≤ count` |
| GpuFaultRulesProofs `first_failing_lane_wins`, `every_fault_is_read_back` (held) | The assumption about the lane is true, but the named function `emit.rs#checked` doesn't enforce it | Name what does: `if (lane >= count) return` and the loops in `gpu_device/entries.rs`, the count from `chunkLanes` in `gpu_runtime.c#launch_chunks`, and the three fault codes in `gpu_device_lib.metal` |
| DeadlineRulesProofs `enter_finally_shields` (held) | Assumes `canExpire` answered true, so it covers a count of 0 only. A `finally` inside a `finally` is not covered. From -1, entering gives 0 and the deadline can fire | Claim it for every count from 0 up, and name what keeps the count from going below 0 |
| IntervalHullProofs `a_shared_number_overlaps`, `least_range`, `greatest_range`, `shift_range` (held) | They name `intervals.ospml#at`, which works a range out and checks no value against it | A proof over a whole expression that `at` gives a range holding its value |
| IntervalHullProofs `shift_reached` (held) | `ranged` checks low ≤ high, but `literal`, `anyInt` and `join` make ranges without it | Send them through `ranged` |

## Say something the code doesn't

| Theorem | What is wrong |
|---|---|
| TypeRulesProofs `own_variables_change_nothing` (refused) | True when `mapTypeVars` loses every replacement that isn't a variable: I made that change and Lean still proved it. The added first half is the second half for one particular type. AG replaced it with `mapped_mentions_iff`, which has both signatures |
| ProcessRulesProofs `exit_status_signal` (refused) | Now the whole if/else of the code with `toInt` around it |
| GpuFaultRulesProofs `host_decodes_every_word` (held) | Only the part about `kindOf` says something new. The parts about `faulted` and `refusal` repeat their code, and would earn those functions credit. Give `kindOf` a theorem of its own |
| 32 theorems in EmittedProcessRules, EmittedProcessStatus, EmittedListRules and EmittedFlatListRules (refused) | Each lists the conditions of the emitted code again, or one of them |
| WaitRulesProofs `sleep_ends_by_the_deadline` (refused by the second signer, and I agree) | The if/else of `sleepMs` written as min and max |
| DeadlineRulesProofs `skipping_clock_agrees_and_rejects_expired` (refused by the second signer, and I agree) | Its second half is `acceptsResult` of `isOver` simplified by hand. The first half is real: give it a theorem of its own |

## Nearly there

- EmittedListRules `share_revokes_all_writes`: honest, and it failed when I made sharing keep the old owner. It only lacks a line `If false: ...` in its comment saying what goes wrong for a user. Add that and I'll sign it.
- ListCursorMathProofs `hit_iff_held`: settled. `osprey_list_read_chunk` enforces what it assumes, and it now has both signatures.

## Proofs that Lean does not accept for the release build's code

On this machine, with clang 21.1.8, so they score nothing here: EmittedArcRuntime, EmittedOwnershipRuntime, EmittedArcLiveCounters, EmittedDeadlineRuntime (functions they speak of are not in the release build), EmittedDeadlineCalls and EmittedDeadlineReached (Lean reports a type mismatch at lines 159 and 160).
