// awaitProcess [BUILTIN-PROCESS-STATUS]: part of system_runtime.c, which owns
// the process table and includes this once.
#ifndef OSPREY_PROCESS_AWAIT_H
#define OSPREY_PROCESS_AWAIT_H

// OSP_NO_STATUS and its reason for a wait that has no exit status to give.
static int64_t refuse_await(int64_t process_id, const char *reason) {
  char subject[32];
  snprintf(subject, sizeof(subject), "process %lld", (long long)process_id);
  osp_io_error_text("awaitProcess", subject, reason);
  return OSP_NO_STATUS;
}

// The exit status, which is negative after a signal, so a failure is
// OSP_NO_STATUS: a dead handle, a status that the host took by reaping the
// child, or a wait from the record's own callback, which runs on the monitor
// that the wait would join [BUILTIN-PROCESS-STATUS].
int64_t await_process(int64_t process_id) {
  osp_io_error_clear();
  process_lock();
  ProcessResult *proc = process_use(process_id);
  bool own = proc && on_own_monitor(proc);
  int64_t code = OSP_NO_STATUS;
  if (proc && !own) {
    join_monitor(proc);
    code = proc->exit_code;
  }
  process_unuse(proc);
  process_unlock();
  if (own)
    return refuse_await(process_id, "its own callback can't wait for it");
  if (!proc)
    return refuse_await(process_id, "no such handle: never issued or already released");
  return code != OSP_NO_STATUS ? code : refuse_await(process_id, "the host reaped it, so how it ended is lost");
}

#endif // OSPREY_PROCESS_AWAIT_H
