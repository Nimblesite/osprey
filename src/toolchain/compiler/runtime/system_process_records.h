// The process table and the teardown of a record that never reached its monitor
// thread, shared by the POSIX and Win32 halves of system_runtime.c. Each half
// defines its own `ProcessResult` and includes this right after it, so both
// release exactly the same fields and the paths that share it cannot drift.
#ifndef OSPREY_SYSTEM_PROCESS_RECORDS_H
#define OSPREY_SYSTEM_PROCESS_RECORDS_H

static ProcessResult *processes[MAX_PROCESSES];
static int64_t next_process_id = 1;
static pthread_mutex_t process_mutex = PTHREAD_MUTEX_INITIALIZER;
// Broadcast whenever a monitor thread has been joined.
static pthread_cond_t monitor_joined = PTHREAD_COND_INITIALIZER;
enum { MONITOR_RUNNING, MONITOR_JOINING, MONITOR_JOINED };

// The table's steps come from `process_table.lean` [BUILTIN-PROCESS-RECYCLE] [MATH-CODE-C]:
// this file only loads the table, calls a step and stores the answer.
// `ProcessTableProofs.lean` proves that no order of those steps lets a released
// handle reach a record again.
_Static_assert(MAX_PROCESSES == OSP_TABLE_SLOTS, "the proved table size is the runtime's");

// Only for a handle of 1 or more: a lower number has no slot.
static size_t process_slot(int64_t process_id) {
  return (size_t)osp_process_slot(process_id);
}

// The handle that the slot of `process_id` holds, or 0 for none.
static int64_t slot_occupant(int64_t process_id) {
  const ProcessResult *proc = processes[process_slot(process_id)];
  return proc ? proc->process_id : 0;
}

// The live record of `process_id`, or NULL for a handle never issued or
// already released. Caller holds process_mutex.
static ProcessResult *process_at(int64_t process_id) {
  if (process_id < 1)
    return NULL;
  return osp_process_handle_live(slot_occupant(process_id), process_id)
             ? processes[process_slot(process_id)]
             : NULL;
}

// The next handle whose slot is free, or -2 when every slot holds a record or
// no number is left. A failed spawn still spends its number, never its slot.
// Caller holds process_mutex.
static int64_t claim_process_id(void) {
  for (int64_t tried = 0; tried < MAX_PROCESSES; tried++) {
    if (osp_handles_spent(next_process_id))
      return -2;
    int64_t id = next_process_id;
    next_process_id = osp_handle_after(id);
    if (osp_slot_free(slot_occupant(id)))
      return id;
  }
  return -2;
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
static int64_t abandon_process(ProcessResult *proc, int64_t code) {
  forget_process_callback(proc->process_id);
  free_process(proc);
  pthread_mutex_unlock(&process_mutex);
  return code;
}

// The live record of `process_id`, held against freeing until process_unuse,
// or NULL. Caller holds process_mutex [BUILTIN-PROCESS-RELEASE].
static ProcessResult *process_use(int64_t process_id) {
  ProcessResult *proc = process_at(process_id);
  if (proc)
    proc->life.users++;
  return proc;
}

// Drops a use; the last one after release frees the record. Caller holds
// process_mutex.
static void process_unuse(ProcessResult *proc) {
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
static void join_monitor(ProcessResult *proc) {
  while (proc->life.monitor == MONITOR_JOINING)
    pthread_cond_wait(&monitor_joined, &process_mutex);
  if (proc->life.monitor == MONITOR_JOINED)
    return;
  proc->life.monitor = MONITOR_JOINING;
  pthread_mutex_unlock(&process_mutex);
  pthread_join(proc->monitor_thread, NULL);
  pthread_mutex_lock(&process_mutex);
  proc->life.monitor = MONITOR_JOINED;
  pthread_cond_broadcast(&monitor_joined);
}

// Frees the slot and the callback once the monitor is done; a second release
// racing this one finds the slot already taken out. Caller holds process_mutex.
static void release_slot(ProcessResult *proc) {
  if (proc->life.released)
    return;
  processes[process_slot(proc->process_id)] = NULL;
  forget_process_callback(proc->process_id);
  proc->life.released = true;
}

#endif // OSPREY_SYSTEM_PROCESS_RECORDS_H
