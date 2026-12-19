#ifndef OSPREY_SYSTEM_PROCESS_POSIX_H
#define OSPREY_SYSTEM_PROCESS_POSIX_H

// Private implementation included once by system_runtime.c's POSIX branch.
static bool forward_process_output(ProcessResult *proc, int fd, int64_t event) {
  char buffer[1024];
  ssize_t bytes = read(fd, buffer, sizeof(buffer) - 1);
  if (bytes < 0 && errno == EINTR)
    return true;
  if (bytes <= 0)
    return false;
  buffer[bytes] = '\0';
  process_event(proc, event, buffer);
  return true;
}

// Implements [BUILTIN-PROCESS]: buffered bytes must precede the exit event.
static void drain_process_output(ProcessResult *proc) {
  while (forward_process_output(proc, proc->stdout_pipe[0], PROCESS_STDOUT_DATA)) {
  }
  while (forward_process_output(proc, proc->stderr_pipe[0], PROCESS_STDERR_DATA)) {
  }
}

static void prepare_process_monitor(ProcessResult *proc) {
  close(proc->stdout_pipe[1]);
  close(proc->stderr_pipe[1]);
  fcntl(proc->stdout_pipe[0], F_SETFL, O_NONBLOCK);
  fcntl(proc->stderr_pipe[0], F_SETFL, O_NONBLOCK);
}

static void forward_ready_output(ProcessResult *proc, const fd_set *ready) {
  if (FD_ISSET(proc->stdout_pipe[0], ready))
    forward_process_output(proc, proc->stdout_pipe[0], PROCESS_STDOUT_DATA);
  if (FD_ISSET(proc->stderr_pipe[0], ready))
    forward_process_output(proc, proc->stderr_pipe[0], PROCESS_STDERR_DATA);
}

static void poll_process_output(ProcessResult *proc) {
  fd_set ready;
  FD_ZERO(&ready);
  FD_SET(proc->stdout_pipe[0], &ready);
  FD_SET(proc->stderr_pipe[0], &ready);
  struct timeval timeout = {.tv_sec = 0, .tv_usec = 100000};
  int max_fd = proc->stdout_pipe[0] > proc->stderr_pipe[0]
                   ? proc->stdout_pipe[0]
                   : proc->stderr_pipe[0];
  if (select(max_fd + 1, &ready, NULL, NULL, &timeout) > 0)
    forward_ready_output(proc, &ready);
}

static void report_process_exit(ProcessResult *proc) {
  drain_process_output(proc);
  char text[32];
  snprintf(text, sizeof(text), "%lld", (long long)proc->exit_code);
  process_event(proc, PROCESS_EXIT, text);
}

static int64_t process_status_code(const ProcessResult *proc, int status) {
  if (WIFEXITED(status))
    return WEXITSTATUS(status);
  return WIFSIGNALED(status) ? -1 : proc->exit_code;
}

// The shell has exited but is not reaped yet. Caller holds proc->mutex, so the
// monitor cannot reap it between this look and the caller's decision.
static bool process_leader_exited(pid_t pid) {
  siginfo_t info;
  memset(&info, 0, sizeof(info));
  return waitid(P_PID, pid, &info, WEXITED | WNOHANG | WNOWAIT) == 0 && info.si_pid == pid;
}

// The reap happens under the record's mutex, as kill_process's signal does
// [BUILTIN-PROCESS-KILL]: while is_running holds under that mutex the shell is
// unreaped, so its pid, which is also its process group id, cannot have been
// reused by an unrelated process. Whatever the shell left running in its
// group ends before the reap, so the tree never outlives its shell
// [BUILTIN-PROCESS-ORPHANS].
static void poll_process_exit(ProcessResult *proc) {
  int status;
  pthread_mutex_lock(&proc->mutex);
  if (process_leader_exited(proc->pid))
    (void)kill(-proc->pid, SIGKILL);
  pid_t result = waitpid(proc->pid, &status, WNOHANG);
  // ECHILD: the host reaped the child, so its status is unavailable.
  bool done = result > 0 || (result < 0 && errno != EINTR);
  if (done) {
    proc->is_running = false;
    proc->exit_code = result > 0 ? process_status_code(proc, status) : -1;
    guard_release(proc->pid);
  }
  pthread_mutex_unlock(&proc->mutex);
  if (done)
    report_process_exit(proc);
}


// One SIGKILL to the group; true when it was refused.
static bool group_kill_refused(pid_t pid) {
  return kill(-pid, SIGKILL) != 0 && errno != ESRCH &&
         !(errno == EPERM && process_leader_exited(pid));
}

// Ends the whole tree of a running process, reporting whether that was
// refused: the tree is frozen and its members that left the shell's group are
// ended one by one [BUILTIN-PROCESS-TREE], then one signal to the group
// reaches every descendant that stayed in it. A group with nothing left to end
// is not a refusal: Linux reports it as ESRCH, macOS as EPERM when only the
// unreaped shell is left. macOS also says EPERM for a shell caught mid-exit,
// before waitid sees it, so a refusal is retried for up to 50 ms before it
// counts. Caller holds proc->mutex.
static bool signal_process_tree(ProcessResult *proc) {
  TreeSet tree = tree_freeze(proc->pid);
  tree_end_members(&tree);
  for (int tries = 0; tries < 50; tries++) {
    if (!group_kill_refused(proc->pid))
      return false;
    usleep(1000);
  }
  return true;
}

static void *process_monitor_thread(void *arg) {
  ProcessResult *proc = (ProcessResult *)arg;
  prepare_process_monitor(proc);
  while (proc->is_running) {
    poll_process_output(proc);
    poll_process_exit(proc);
  }
  close(proc->stdout_pipe[0]);
  close(proc->stderr_pipe[0]);
  // The callbacks ran Osprey code here: without this, each process kept its
  // monitor thread's 16 KiB handler stack to exit. [BUILTIN-PROCESS]
  __osprey_handler_stack_cleanup();
  return NULL;
}

static void close_pipe_pair(const int fds[2]) {
  close(fds[0]);
  close(fds[1]);
}

static ProcessResult *create_process(int64_t id, ProcessCallback callback) {
  ProcessResult *proc = malloc(sizeof(ProcessResult));
  if (!proc)
    return NULL;
  proc->process_id = id;
  proc->exit_code = -999;
  proc->is_running = true;
  if (pthread_mutex_init(&proc->mutex, NULL) != 0) {
    free(proc);
    return NULL;
  }
  adopt_process_callback(proc, callback);
  return proc;
}

static int64_t prepare_process(ProcessResult *proc, const char *command) {
  proc->command = strdup(command);
  if (!proc->command)
    return -3;
  if (pipe(proc->stdout_pipe) != 0)
    return -4;
  if (pipe(proc->stderr_pipe) != 0) {
    close_pipe_pair(proc->stdout_pipe);
    return -4;
  }
  return 0;
}

static void execute_process_child(const ProcessResult *proc) {
  // Lead a new process group, so kill_process can end every descendant.
  setpgid(0, 0);
  close(proc->stdout_pipe[0]);
  close(proc->stderr_pipe[0]);
  dup2(proc->stdout_pipe[1], STDOUT_FILENO);
  dup2(proc->stderr_pipe[1], STDERR_FILENO);
  close(proc->stdout_pipe[1]);
  close(proc->stderr_pipe[1]);
  execl("/bin/sh", "sh", "-c", proc->command, (char *)NULL);
  _exit(127);
}

static int64_t abandon_unmonitored_process(ProcessResult *proc) {
  close_pipe_pair(proc->stdout_pipe);
  close_pipe_pair(proc->stderr_pipe);
  // An unmonitored child that ignores TERM must not park process_mutex forever.
  // Its whole group goes, so nothing it started outlives the failed spawn.
  kill(-proc->pid, SIGKILL);
  while (waitpid(proc->pid, NULL, 0) < 0 && errno == EINTR) {
  }
  guard_release(proc->pid);
  processes[process_slot(proc->process_id)] = NULL;
  return abandon_process(proc, -5);
}

// A child nothing would end with this process is ended now: the spawn fails
// rather than leave an orphan-to-be [BUILTIN-PROCESS-ORPHANS].
static int64_t abandon_unguarded_process(ProcessResult *proc) {
  osp_io_error_set("spawnProcess", "the child watchdog", errno);
  close_pipe_pair(proc->stdout_pipe);
  close_pipe_pair(proc->stderr_pipe);
  kill(-proc->pid, SIGKILL);
  while (waitpid(proc->pid, NULL, 0) < 0 && errno == EINTR) {
  }
  return abandon_process(proc, -6);
}

static int64_t launch_process(ProcessResult *proc) {
  proc->pid = guard_fork();
  if (proc->pid == 0)
    execute_process_child(proc);
  if (proc->pid < 0) {
    close_pipe_pair(proc->stdout_pipe);
    close_pipe_pair(proc->stderr_pipe);
    return abandon_process(proc, -6);
  }
  // The parent sets the group too, so it exists before the handle is returned
  // even when the child has not run yet. EACCES means the child already exec'd,
  // which it does only after setting the group itself.
  setpgid(proc->pid, proc->pid);
  if (!guard_child(proc->pid))
    return abandon_unguarded_process(proc);
  processes[process_slot(proc->process_id)] = proc;
  // Callbacks allocate concurrently with the caller: lock the shared heap first.
  osp_mem_notify_multithreaded();
  if (osp_thread_start(&proc->monitor_thread, process_monitor_thread, proc, false) != 0)
    return abandon_unmonitored_process(proc);
  pthread_mutex_unlock(&process_mutex);
  return proc->process_id;
}

static int64_t spawn_allocated_process(int64_t id, const char *command,
                                      ProcessCallback callback) {
  ProcessResult *proc = create_process(id, callback);
  if (!proc) {
    pthread_mutex_unlock(&process_mutex);
    return -3;
  }
  int64_t error = prepare_process(proc, command);
  return error != 0 ? abandon_process(proc, error) : launch_process(proc);
}

// Implements [BUILTIN-PROCESS-FAILURE]: argument checks precede capacity checks;
// failed spawns release every resource and spend exactly one handle number.
static int64_t spawn_process(const char *command, ProcessCallback callback) {
  if (!command || !process_callback_present(callback))
    return -1;
  pthread_mutex_lock(&process_mutex);
  int64_t id = claim_process_id();
  if (id < 0) {
    pthread_mutex_unlock(&process_mutex);
    return id;
  }
  return spawn_allocated_process(id, command, callback);
}

#endif
