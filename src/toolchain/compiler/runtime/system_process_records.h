// The process table and the teardown of a record that never reached its monitor
// thread, shared by the POSIX and Win32 halves of system_runtime.c. Each half
// defines its own `ProcessResult` and includes this right after it, so both
// release exactly the same fields and the paths that share it cannot drift.
#ifndef OSPREY_SYSTEM_PROCESS_RECORDS_H
#define OSPREY_SYSTEM_PROCESS_RECORDS_H

// The one lock of the process table [BUILTIN-PROCESS-LOCK]. Clang checks every
// path (-Werror=thread-safety): a function that reads or writes the table
// without holding `process_mutex` does not compile, so the proved steps run one
// at a time.
#if defined(__clang__)
#pragma clang diagnostic error "-Wthread-safety-analysis"
#define OSP_LOCK_TYPE __attribute__((capability("mutex")))
#define OSP_GUARDED_BY(lock) __attribute__((guarded_by(lock)))
#define OSP_HOLDS(lock) __attribute__((requires_capability(lock)))
#define OSP_TAKES(lock) __attribute__((acquire_capability(lock)))
#define OSP_DROPS(lock) __attribute__((release_capability(lock)))
#define OSP_LOCK_PRIMITIVE __attribute__((no_thread_safety_analysis))
#else
#define OSP_LOCK_TYPE
#define OSP_GUARDED_BY(lock)
#define OSP_HOLDS(lock)
#define OSP_TAKES(lock)
#define OSP_DROPS(lock)
#define OSP_LOCK_PRIMITIVE
#endif

typedef struct OSP_LOCK_TYPE {
  pthread_mutex_t raw;
} ProcessLock;
static ProcessLock process_mutex = {PTHREAD_MUTEX_INITIALIZER};
// The table of `process_table.lean`: the next number, the handle that is claimed
// and not yet placed, and the handle each slot holds. `processes[slot]` is the
// record of the handle in `process_handles[slot]`, and is read only through it.
static ProcessResult *processes[MAX_PROCESSES] OSP_GUARDED_BY(process_mutex);
static int64_t process_handles[MAX_PROCESSES] OSP_GUARDED_BY(process_mutex);
static int64_t next_process_id OSP_GUARDED_BY(process_mutex) = 1;
static int64_t pending_process_id OSP_GUARDED_BY(process_mutex) = 0;

static void process_lock(void) OSP_TAKES(process_mutex) OSP_LOCK_PRIMITIVE {
  pthread_mutex_lock(&process_mutex.raw);
}

static void process_unlock(void) OSP_DROPS(process_mutex) OSP_LOCK_PRIMITIVE {
  pthread_mutex_unlock(&process_mutex.raw);
}
// Broadcast whenever a monitor thread has been joined.
static pthread_cond_t monitor_joined = PTHREAD_COND_INITIALIZER;
enum { MONITOR_RUNNING, MONITOR_JOINING, MONITOR_JOINED };

// The table's steps come from `process_table.lean` [BUILTIN-PROCESS-RECYCLE] [MATH-CODE-C]:
// which cell to load, what to store in it and what to answer. `process_at`,
// `claim_process_id`, `place_process` and `release_handle` only load those
// cells, call the steps and store every answer; nothing else writes the table.
// `ProcessTableProofs.lean` proves that no order of claims, places and releases
// lets a released handle reach a record again.
_Static_assert(MAX_PROCESSES == OSP_TABLE_SLOTS, "the proved table size is the runtime's");

// Only for a handle of 1 or more: a lower number has no slot.
static size_t process_slot(int64_t process_id) {
  return (size_t)osp_process_slot(process_id);
}

// The live record of `process_id`, or NULL for a handle never issued or
// already released. Caller holds process_mutex.
static ProcessResult *process_at(int64_t process_id) OSP_HOLDS(process_mutex) {
  size_t slot = (size_t)osp_table_slot_of(process_id);
  return osp_process_handle_live(process_handles[slot], process_id) ? processes[slot] : NULL;
}

// The next handle whose slot is free, or -2 when every slot holds a record or
// no number is left. The handle waits for `place_process`; a failed spawn
// spends its number, never its slot. Caller holds process_mutex.
static int64_t claim_process_id(void) OSP_HOLDS(process_mutex) {
  for (int64_t tried = 0; tried < MAX_PROCESSES; tried++) {
    int64_t next = next_process_id;
    int64_t occupant = process_handles[(size_t)osp_claim_slot(next)];
    int64_t answer = osp_claim_answer(next, occupant);
    next_process_id = osp_claim_next(next);
    pending_process_id = osp_claim_pending(next, occupant);
    if (answer != 0)
      return answer;
  }
  return -2;
}

// Stores the claimed handle and `proc`, its record, in the handle's slot. False
// when nothing is claimed or the slot is taken. Caller holds process_mutex.
static bool place_process(ProcessResult *proc) OSP_HOLDS(process_mutex) {
  int64_t pending = pending_process_id;
  size_t slot = (size_t)osp_table_slot_of(pending);
  int64_t occupant = process_handles[slot];
  bool placed = osp_placed(pending, occupant);
  process_handles[slot] = osp_place_occupant(pending, occupant);
  pending_process_id = OSP_PLACE_PENDING;
  if (placed)
    processes[slot] = proc;
  return placed;
}

// Ends the handle `process_id`, placed or still claimed. Its record stays in
// `processes`, where no handle reaches it. Caller holds process_mutex.
static void release_handle(int64_t process_id) OSP_HOLDS(process_mutex) {
  size_t slot = (size_t)osp_table_slot_of(process_id);
  process_handles[slot] = osp_release_occupant(process_handles[slot], process_id);
  pending_process_id = osp_release_pending(pending_process_id, process_id);
}

// An Osprey function value passed as the callback [BUILTIN-PROCESS-CLOSURE].
// Its cell starts with the code pointer, which takes the cell itself first, as
// http_listen_closure's handlers do. Calling the cell as a plain C function
// jumped into data. Managed closures must be direct data roots (malloc'd
// records are outside the tracing heap), so the cell lives here, indexed by
// handle, and ARC holds one reference until the record is released.
typedef void (*ProcessClosureHandler)(void *closure, int64_t process_id,
                                      int64_t event_type, char *data);
static void *process_closures[MAX_PROCESSES];

// Exactly one of the two is set: a raw C function or an Osprey closure cell.
typedef struct {
  ProcessEventHandler handler;
  void *closure;
} ProcessCallback;

static bool process_callback_present(ProcessCallback callback) {
  return callback.handler || callback.closure;
}

// The callback runs on the monitor thread, which has no handlers of its own, so
// the record takes the spawner's, as a fiber does [BUILTIN-PROCESS-EFFECTS].
// False when they cannot be copied. Caller holds process_mutex: the handle is
// not visible to any thread yet.
static bool adopt_process_callback(ProcessResult *proc, ProcessCallback callback) {
  if (__osprey_handler_try_snapshot(&proc->effects) != 0)
    return false;
  proc->life = (ProcessLifecycle){0, MONITOR_RUNNING, false};
  proc->handler = callback.handler;
  if (callback.closure) {
    osp_retain(callback.closure);
  }
  process_closures[process_slot(proc->process_id)] = callback.closure;
  return true;
}

// First thing on the monitor thread, before any callback.
static void enter_process_effects(ProcessResult *proc) {
  __osprey_handler_restore(proc->effects);
  proc->effects = NULL;
}

// Caller holds process_mutex and the monitor thread has finished or never ran.
static void forget_process_callback(int64_t process_id) {
  void *closure = process_closures[process_slot(process_id)];
  process_closures[process_slot(process_id)] = NULL;
  if (closure) {
    osp_release(closure);
  }
}

// Every event, on either platform, reaches Osprey through this one call.
static void process_event(const ProcessResult *proc, int64_t event, char *data) {
  void *closure = process_closures[process_slot(proc->process_id)];
  if (closure) {
    ProcessClosureHandler code;
    memcpy(&code, closure, sizeof(code));
    code(closure, proc->process_id, event, data);
  } else if (proc->handler) {
    proc->handler(proc->process_id, event, data);
  }
}

static void free_process(ProcessResult *proc) {
  free(proc->command);
  __osprey_handler_snapshot_free(proc->effects);
  pthread_mutex_destroy(&proc->mutex);
  free(proc);
}

// Caller holds process_mutex and no other thread can see `proc`, so this is its
// only owner. Returns `code` so every half-built teardown is one statement.
static int64_t abandon_process(ProcessResult *proc, int64_t code) OSP_DROPS(process_mutex) {
  release_handle(proc->process_id);
  forget_process_callback(proc->process_id);
  free_process(proc);
  process_unlock();
  return code;
}

// The live record of `process_id`, held against freeing until process_unuse,
// or NULL. Caller holds process_mutex [BUILTIN-PROCESS-RELEASE].
static ProcessResult *process_use(int64_t process_id) OSP_HOLDS(process_mutex) {
  ProcessResult *proc = process_at(process_id);
  if (proc)
    proc->life.users++;
  return proc;
}

// Drops a use; the last one after release frees the record. Caller holds
// process_mutex.
static void process_unuse(ProcessResult *proc) OSP_HOLDS(process_mutex) {
  if (!proc)
    return;
  proc->life.users--;
  if (osp_process_record_freed(proc->life.users, proc->life.released)) {
    close_process_handles(proc);
    free_process(proc);
  }
}

// Callbacks run on the monitor thread, which cannot join itself. A joined
// monitor's id may belong to a newer thread, so only an unjoined one counts.
static bool on_own_monitor(const ProcessResult *proc) {
  return proc->life.monitor != MONITOR_JOINED &&
         pthread_equal(pthread_self(), proc->monitor_thread) != 0;
}

// Waits for the monitor to finish, joining it exactly once however many
// threads wait. Caller holds process_mutex and a use of `proc`; the mutex is
// dropped while joining, so callbacks may spawn, kill and await meanwhile.
static void join_monitor(ProcessResult *proc) OSP_HOLDS(process_mutex) {
  while (proc->life.monitor == MONITOR_JOINING)
    pthread_cond_wait(&monitor_joined, &process_mutex.raw);
  if (proc->life.monitor == MONITOR_JOINED)
    return;
  proc->life.monitor = MONITOR_JOINING;
  process_unlock();
  pthread_join(proc->monitor_thread, NULL);
  process_lock();
  proc->life.monitor = MONITOR_JOINED;
  pthread_cond_broadcast(&monitor_joined);
}

// Frees the slot and the callback once the monitor is done; a second release
// racing this one finds the slot already taken out. Caller holds process_mutex.
static void release_slot(ProcessResult *proc) OSP_HOLDS(process_mutex) {
  if (proc->life.released)
    return;
  release_handle(proc->process_id);
  forget_process_callback(proc->process_id);
  proc->life.released = true;
}

#endif // OSPREY_SYSTEM_PROCESS_RECORDS_H
