# process_rules.lean claims: not started as code (no patch, no proof file)

The concurrency thread no longer holds `ProcessSafetyProofs.lean`. ProcessRulesProofs.lean and process_rules.lean are untouched.

Still to write (claims with `If false:` and `Given` lines, not mirrors):
- Exit status: two different endings (exit 0..255, signal 1..127) are never reported as the same number.
- runStatus / runSignal: a non-negative runStatus is the program's own code; a positive runSignal is the signal that ended it; the two never disagree.
- Reap: the group is killed only when the leader was seen to exit unreaped (`process_system_posix.h#poll_process_exit` tests `== KILL_AND_WAIT` and `!= NONE`, so state it in those terms).
- Watchdog table: adding only when there is room never exceeds capacity, over any sequence.
- Freeze and tail drain: the loops stop at the first quiet round or at the limit, never later.
- stdio: a file is created only for `>path` on stdout/stderr and read only for `<path` on stdin; what is asked is not refused. `process_spawn_argv.h#stdio_open` tests the kinds in order BAD, KEEP, NUL, READ_FILE, else write.
- Tree add: never ourselves, never a stranger, no tied process left out (`process_tree_posix.h#tree_grow`).

Found while reading: a shell the host already reaped reports -1 (`poll_process_exit`), the same as death by signal 1.
Renumbering reapKillAndWait or stdioWriteFile to an unused number changes no behaviour, so no honest claim catches it.
