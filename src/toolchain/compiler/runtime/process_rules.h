// The process table's and spawnArgv's pure decisions [BUILTIN-PROCESS-KILL]
// [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-ARGV].
// Defined in system_runtime.c and proved on their compiled LLVM IR by
// scripts/proof/process-rules-ir-lean.sh [IR-LEAN-PROCESS-RULES], so the
// runtime calls exactly the code the theorems are about.
#ifndef OSPREY_PROCESS_RULES_H
#define OSPREY_PROCESS_RULES_H

#include <stdbool.h>
#include <stdint.h>

// Never inlined: the runtime calls the very function body the theorems are
// about, as one compiled unit, rather than an optimized copy in each caller.
#define OSP_PROVED __attribute__((noinline))

// A handle is live only while its slot holds a record with its own number: a
// released handle stays dead even after a later handle reuses its slot.
OSP_PROVED bool osp_process_handle_live(int64_t occupant, int64_t handle);

// killProcess's result: -1 for a dead handle, -2 when the platform refused to
// end a running tree, otherwise 0 (ended now, or nothing left to end).
OSP_PROVED int64_t osp_process_kill_outcome(bool live, bool running, bool refused);

// A record is freed exactly once: by whoever drops the last use after
// cleanupProcess took it out of the table, never while a use remains.
OSP_PROVED bool osp_process_record_freed(int64_t users_left, bool released);

// The child watchdog [BUILTIN-PROCESS-ORPHANS] is replaced only when there is
// none or its peer is gone: replacing a live one closes its socket, and a
// watchdog that reads end of file ends every child.
OSP_PROVED bool osp_guard_replace(bool connected, bool peer_gone);

// Another group fits in the watchdog's table of `capacity` groups.
OSP_PROVED bool osp_guard_has_room(int64_t count, int64_t capacity);

// The exit code of a waited process [BUILTIN-PROCESS-STATUS]: a normal exit
// reports its code (0..255), death by signal N reports -N (and a killProcess
// kill reports -9 on every platform), otherwise `fallback`.
OSP_PROVED int64_t osp_process_exit_status(bool exited, int64_t exit_code, bool signaled,
                                           int64_t term_signal, int64_t fallback);

// runStatus's result [BUILTIN-PROCESS-STATUS]: -1 for a dead handle, -2 when
// a signal ended the run (so 128+N never collides with normal exit codes),
// otherwise the normal exit code.
OSP_PROVED int64_t osp_capture_status_outcome(bool live, int64_t exit_code, int64_t term_signal);

// runSignal's result [BUILTIN-PROCESS-STATUS]: -1 for a dead handle,
// otherwise the terminating signal number (0 for a normal exit).
OSP_PROVED int64_t osp_capture_signal_outcome(bool live, int64_t term_signal);

// What one spawnArgv stdio entry opens [BUILTIN-PROCESS-SPAWN-ARGV].
enum {
  OSP_STDIO_KEEP = 0,       // the stream stays a pipe to the callback
  OSP_STDIO_NUL = 1,        // the null device
  OSP_STDIO_READ_FILE = 2,  // a file to read from
  OSP_STDIO_WRITE_FILE = 3, // a file to write to, created new
  OSP_STDIO_BAD = -1        // no mode this stream takes
};

// spawnArgv's stdio rule for one entry: a stream outside 0..2 is BAD, "null" is
// the null device on every stream, stdin takes only `<path`, stdout and stderr
// take "pipe" or `>path`, anything else is BAD. `reads` and `writes` say the
// mode leads with `<` or `>`, `has_path` that a path follows the lead.
OSP_PROVED int64_t osp_stdio_mode_kind(int64_t stream, bool is_pipe, bool is_null, bool reads,
                                       bool writes, bool has_path);

// runArgv's tail drain [BUILTIN-PROCESS-ARGV] takes another chunk after the
// program exited only while the pipe is ready and fewer than `cap` were taken.
OSP_PROVED bool osp_capture_tail_more(int64_t taken, int64_t cap, bool ready);

// process_tree_posix.h's tree freeze [BUILTIN-PROCESS-TREE] (#787): add a
// process only if its group or parent is in the set, it is not self, and it is
// not already recorded.
OSP_PROVED bool osp_tree_should_add(bool group_in_set, bool parent_in_set, bool is_self,
                                    bool already_in_set);

// Tree freeze takes another snapshot only while the previous round added a
// member and `round` is strictly below `max_rounds` [BUILTIN-PROCESS-TREE].
OSP_PROVED bool osp_tree_freeze_more(bool grew, int64_t round, int64_t max_rounds);

// What poll_process_exit does after waitid(WNOWAIT) [BUILTIN-PROCESS-ORPHANS] (#787).
enum {
  OSP_REAP_NONE = 0,          // still running or EINTR: neither kill nor reap
  OSP_REAP_WAIT_ONLY = 1,     // host already reaped (ECHILD): reap only, never kill reused pid
  OSP_REAP_KILL_AND_WAIT = 2  // leader exited unreaped: kill its group first, then reap
};

// Reap only a leader that waitid(WNOWAIT) saw exit (killing its group first),
// or wait without killing when the host already reaped it (look < 0).
OSP_PROVED int64_t osp_process_reap_action(int64_t look);

#endif // OSPREY_PROCESS_RULES_H
