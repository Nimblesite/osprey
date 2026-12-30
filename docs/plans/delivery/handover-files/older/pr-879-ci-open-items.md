# PR 879 CI thread: what is still open

Written 30 December 2026 from the thread "Get Osprey PR 879 through CI", which the owner is deleting.
That thread stopped on 26 December, 18:18 UTC. PR 879 has since merged (3bb4edc4). Items marked
"26 December" have not been checked since: check them against today's main and fix/release-blockers first.
the owner's order: anything here gets fixed. the owner's standing rule: no proof leaves CI unless the code is proved or hard-tested.

## Seen today, 30 December
1. CI run 52659664698 on fix/release-blockers (f8dc2e0d) failed. Failed jobs: Tests: Apple (Canaries);
   Check: every Osprey program compiles; Tests: osprey-native canary; Tests: app smoke canaries;
   CI (Windows) / Windows Canaries (casting & packages). Logs not read by this thread.
2. "Dependency vulnerability audit", run 52662926351 on main (339089c6), failed in job "Vulnerable Dependencies". Log not read.
3. Issues #935, #936, #939, #940, #941 and #942 are all still open on GitHub.
   - #935 (raw memory read), #939, #940 (deadlines), #941 (match on None): their threads reported fixes pushed to PR 879.
     Check them on a published release, then close.
   - #942 (bare Error or [] passes the check, then does not compile) and #936 (large functions compile slowly):
     logged on 26 December. This thread saw no report that either issue is completely fixed.

## Open on 26 December
4. Garbage collector, possible memory-safety gap (inferred from reading the code). gc_scan_roots
   (memory_gc_native_roots.h:124, still so on main today) and gc_safepoint_wait (memory_gc_safepoint.h)
   save registers with setjmp only. On x86-64, glibc scrambles rbp in a jmp_buf, so an object whose only
   pointer is in rbp is found only because the compiled collector functions happen to push rbp on the stack.
   A probe holding the only pointer in rbx, r12, r15 or rbp lost nothing in 200 runs (gcc 13, gcc 14, clang 18, clang 21).
   Suggested: save the registers explicitly in both places (for example __builtin_unwind_init beside setjmp), with such a probe as a test.
5. map_tests failed once on CI (6ddf9a58, chk_unchanged: a map's header bytes changed). Cause not found: 1,600 runs
   and builds that collect constantly all passed here. The snapshot is now held as bytes and a failure prints
   which byte differs. It passed on be90d811. If it fails again, treat it as a possible memory fault, not a flake.
6. Overwatch gate: red on seven undecided functions: bar, Mcp.run, refused, goldenErrors, describe_reason, attach,
   resolveDebugConsole. They waited for the owner's answer on a card in the thread "Purge fake proofs from Overwatch".
   This thread does not know how that ended. Check that the gate was not loosened to pass.
7. No real `osprey hunt` was run on a program that calls input(). KLEE was missing, so only the mock tests ran (fix 4b79ed85).
8. Deslop headroom: 3.45 % duplication against a 3.48 % limit; AGENTS.md asks for 0.1 points. About 1,200 of the lines were in Overwatch.
9. src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean had 589 lines, over the 500-line rule. Nothing in CI checked it.
10. A new corpus test needs lines in WASM_UNPORTABLE.txt, MOBILE_UNPORTABLE.txt and OWNERSHIP_ACCEPTED.txt where they apply.
    Missing lines cost several CI runs. A contract test that names them early would save that.

## Closed
- osprey-packages PR 272 is merged. The three old osprey branches and the PR 879 branch are gone from GitHub.
- All 33 missing proofs were answered with tests that fail on broken code; the check was green on 6ddf9a58.
- This thread never read the CI run on c39f6f5d; PR 879 merged later from cccda99a.
- Nothing is unpushed. The one local commit (fb09ad7e) is the same change as 753c8ad3, which went into PR 879.
  The files in /mnt/project-files/osprey/patches/ are the patches exchanged for PR 879 on 26 December.
