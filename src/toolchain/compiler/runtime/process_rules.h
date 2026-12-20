// The process table's pure decisions [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE].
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

#endif // OSPREY_PROCESS_RULES_H
