#ifndef OSPREY_SYSTEM_PROCESS_POSIX_H
#define OSPREY_SYSTEM_PROCESS_POSIX_H

// Private implementation included once by system_runtime.c's POSIX branch.

// Closes a monitored descriptor once and marks it gone.
static void close_monitored(int *fd) {
  if (*fd >= 0)
    close(*fd);
  *fd = -1;
}

// One read from a pipe, forwarded as `event`; false when nothing was read. End
// of file or a hard error closes the pipe, so a child that closed its output
// (or whose output goes to a file) never makes the monitor spin.
static bool forward_process_output(ProcessResult *proc, int *fd, int64_t event) {
  if (*fd < 0)
    return false;
  char buffer[1024];
  ssize_t bytes = read(*fd, buffer, sizeof(buffer) - 1);
  if (bytes < 0 && errno == EINTR)
    return true;
  if (bytes == 0 || (bytes < 0 && errno != EAGAIN && errno != EWOULDBLOCK))
    close_monitored(fd);
  if (bytes <= 0)
    return false;
  buffer[bytes] = '\0';
  process_event(proc, event, buffer);
  return true;
}

// Implements [BUILTIN-PROCESS]: buffered bytes must precede the exit event.
static void drain_process_output(ProcessResult *proc) {
  while (forward_process_output(proc, &proc->stdout_pipe[0], PROCESS_STDOUT_DATA)) {
  }
  while (forward_process_output(proc, &proc->stderr_pipe[0], PROCESS_STDERR_DATA)) {
  }
}

static void prepare_process_monitor(ProcessResult *proc) {
  close_monitored(&proc->stdout_pipe[1]);
  close_monitored(&proc->stderr_pipe[1]);
  if (proc->stdout_pipe[0] >= 0)
    fcntl(proc->stdout_pipe[0], F_SETFL, O_NONBLOCK);
  if (proc->stderr_pipe[0] >= 0)
    fcntl(proc->stderr_pipe[0], F_SETFL, O_NONBLOCK);
}

// Adds a live descriptor to `set`; the highest descriptor seen so far.
static int watch_fd(int fd, fd_set *set, int max_fd) {
  if (fd < 0)
    return max_fd;
  FD_SET(fd, set);
  return fd > max_fd ? fd : max_fd;
}

// Waits up to 100 ms for output on the pipes still open, then forwards it.
static void poll_process_output(ProcessResult *proc) {
  fd_set ready;
  FD_ZERO(&ready);
  int max_fd = watch_fd(proc->stdout_pipe[0], &ready, -1);
  max_fd = watch_fd(proc->stderr_pipe[0], &ready, max_fd);
  struct timeval timeout = {.tv_sec = 0, .tv_usec = 100000};
  if (select(max_fd + 1, max_fd >= 0 ? &ready : NULL, NULL, NULL, &timeout) <= 0)
    return;
  if (proc->stdout_pipe[0] >= 0 && FD_ISSET(proc->stdout_pipe[0], &ready))
    forward_process_output(proc, &proc->stdout_pipe[0], PROCESS_STDOUT_DATA);
  if (proc->stderr_pipe[0] >= 0 && FD_ISSET(proc->stderr_pipe[0], &ready))
    forward_process_output(proc, &proc->stderr_pipe[0], PROCESS_STDERR_DATA);
}

static void report_process_exit(ProcessResult *proc) {
  drain_process_output(proc);
  char text[32];
  snprintf(text, sizeof(text), "%lld", (long long)proc->exit_code);
  process_event(proc, PROCESS_EXIT, text);
}

static int64_t process_status_code(const ProcessResult *proc, int status) {
  bool exited = WIFEXITED(status);
  bool signaled = WIFSIGNALED(status);
  return osp_process_exit_status(exited, exited ? WEXITSTATUS(status) : 0, signaled,
                                 signaled ? WTERMSIG(status) : 0, proc->exit_code);
}

// 1 when the shell has exited unreaped, -1 when it is no child of ours any
// more (the host reaped it), 0 while it runs or the look was interrupted.
static int process_leader_look(pid_t pid) {
  siginfo_t info;
  memset(&info, 0, sizeof(info));
  if (waitid(P_PID, pid, &info, WEXITED | WNOHANG | WNOWAIT) != 0)
    return errno == ECHILD ? -1 : 0;
  return info.si_pid == pid;
}

// The shell has exited but is not reaped yet. Caller holds proc->mutex, so the
// monitor cannot reap it between this look and the caller's decision.
static bool process_leader_exited(pid_t pid) { return process_leader_look(pid) == 1; }

// The reap happens under the record's mutex, as kill_process's signal does
// [BUILTIN-PROCESS-KILL]: while is_running holds under that mutex the shell is
// unreaped, so its pid, which is also its process group id, cannot have been
// reused by an unrelated process. Whatever the shell left running in its
// group ends before the reap, so the tree never outlives its shell
// [BUILTIN-PROCESS-ORPHANS]. Only a shell this look saw exit is reaped: one that exits after the look
// waits for the next poll, so its group is always ended first. Reaping it
// unseen let its leftovers outlive it (#787). ECHILD from the look means the
// host reaped it already, and waitpid reports that.
static void poll_process_exit(ProcessResult *proc) {
  int status;
  pthread_mutex_lock(&proc->mutex);
  int64_t action = osp_process_reap_action(process_leader_look(proc->pid));
  if (action == OSP_REAP_KILL_AND_WAIT)
    (void)kill(-proc->pid, SIGKILL);
  pid_t result = action != OSP_REAP_NONE ? waitpid(proc->pid, &status, WNOHANG) : 0;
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
  enter_process_effects(proc);
  prepare_process_monitor(proc);
  while (proc->is_running) {
    poll_process_output(proc);
    poll_process_exit(proc);
  }
  close_monitored(&proc->stdout_pipe[0]);
  close_monitored(&proc->stderr_pipe[0]);
  // The callbacks ran Osprey code here: without this, each process kept its
  // monitor thread's 16 KiB handler stack to exit. [BUILTIN-PROCESS]
  __osprey_handler_stack_cleanup();
  return NULL;
}

static void close_pipe_pair(int fds[2]) {
  close_monitored(&fds[0]);
  close_monitored(&fds[1]);
}

// A pipe with FD_CLOEXEC on both ends, so concurrent forks never inherit it;
// 0, or -1 with errno set and nothing left open.
static int pipe_cloexec(int pair[2]) {
#ifdef __linux__
  return pipe2(pair, O_CLOEXEC);
#else
  if (pipe(pair) != 0)
    return -1;
  fcntl(pair[0], F_SETFD, FD_CLOEXEC);
  fcntl(pair[1], F_SETFD, FD_CLOEXEC);
  return 0;
#endif
}

// The errno a child wrote down `fd` before failing to exec, retrying across
// EINTR; 0 once the exec closed the pipe.
static int read_child_errno(int fd) {
  int failure = 0;
  size_t got = 0;
  while (got < sizeof failure) {
    ssize_t n = read(fd, (char *)&failure + got, sizeof failure - got);
    if (n < 0 && errno == EINTR)
      continue;
    if (n <= 0)
      return 0;
    got += (size_t)n;
  }
  return failure;
}

static ProcessResult *create_process(int64_t id, ProcessCallback callback) {
  ProcessResult *proc = malloc(sizeof(ProcessResult));
  if (!proc)
    return NULL;
  proc->process_id = id;
  proc->exit_code = -999;
  proc->is_running = true;
  proc->plan = &SHELL_PLAN;
  proc->stdout_pipe[0] = proc->stdout_pipe[1] = -1;
  proc->stderr_pipe[0] = proc->stderr_pipe[1] = -1;
  if (pthread_mutex_init(&proc->mutex, NULL) != 0) {
    free(proc);
    return NULL;
  }
  if (!adopt_process_callback(proc, callback)) {
    pthread_mutex_destroy(&proc->mutex);
    free(proc);
    return NULL;
  }
  return proc;
}

// The name an Error carries for a failed spawn [BUILTIN-FILE-ERRMSG].
static const char *spawn_op(const ProcessResult *proc) {
  return proc->plan->argv ? "spawnArgv" : "spawnProcess";
}

// Pipes for the streams the plan leaves to the callback; a stream sent to a
// file or to /dev/null gets none [BUILTIN-PROCESS-SPAWN-ARGV]. A pipe that
// cannot be made is the spawn's Error, with its reason.
static int64_t prepare_process(ProcessResult *proc, const char *command) {
  proc->command = strdup(command);
  if (!proc->command)
    return -3;
  bool piped = proc->plan->stdio[1] >= 0 || pipe_cloexec(proc->stdout_pipe) == 0;
  if (piped && (proc->plan->stdio[2] >= 0 || pipe_cloexec(proc->stderr_pipe) == 0))
    return 0;
  osp_io_error_set(spawn_op(proc), command, errno);
  close_pipe_pair(proc->stdout_pipe);
  return -4;
}

// Moves `fd` onto `target` in the child; -1 leaves `target` as it is. The
// descriptors are close-on-exec, so only the copy on `target` survives exec.
static void child_take(int fd, int target) {
  if (fd >= 0 && fd != target)
    dup2(fd, target);
  else if (fd == target)
    fcntl(fd, F_SETFD, 0);
}

// The child: its own group, watchdog registration gate, its stdio, its
// directory, then exec. A failure writes its errno down `report` and exits.
static void execute_process_child(const ProcessResult *proc, int report) {
  // Lead a new process group, so kill_process can end every descendant.
  setpgid(0, 0);
  if (!guard_await_go(report))
    _exit(127);
  const ChildPlan *plan = proc->plan;
  child_take((int)plan->stdio[0], STDIN_FILENO);
  child_take(plan->stdio[1] >= 0 ? (int)plan->stdio[1] : proc->stdout_pipe[1], STDOUT_FILENO);
  child_take(plan->stdio[2] >= 0 ? (int)plan->stdio[2] : proc->stderr_pipe[1], STDERR_FILENO);
  if (plan->cwd && plan->cwd[0] != '\0' && chdir(plan->cwd) != 0) {
  } else if (plan->argv) {
    execvp(plan->argv[0], plan->argv);
  } else {
    execl("/bin/sh", "sh", "-c", proc->command, (char *)NULL);
  }
  int failure = errno;
  ssize_t wrote = write(report, &failure, sizeof failure);
  (void)wrote;
  _exit(127);
}

// The child could not change directory or exec: it wrote its errno and exits
// at once (having spawned nothing), so reaping it without SIGKILL lets it exit
// cleanly and record coverage.
static int64_t abandon_failed_exec(ProcessResult *proc, int failure) OSP_DROPS(process_mutex) {
  osp_io_error_set(spawn_op(proc), proc->command, failure);
  close_pipe_pair(proc->stdout_pipe);
  close_pipe_pair(proc->stderr_pipe);
  while (waitpid(proc->pid, NULL, 0) < 0 && errno == EINTR) {
  }
  guard_release(proc->pid);
  return abandon_process(proc, -7);
}

static int64_t abandon_unmonitored_process(ProcessResult *proc) OSP_DROPS(process_mutex) {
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
static int64_t abandon_unguarded_process(ProcessResult *proc) OSP_DROPS(process_mutex) {
  osp_io_error_set(spawn_op(proc), "the child watchdog", errno);
  close_pipe_pair(proc->stdout_pipe);
  close_pipe_pair(proc->stderr_pipe);
  kill(-proc->pid, SIGKILL);
  while (waitpid(proc->pid, NULL, 0) < 0 && errno == EINTR) {
  }
  return abandon_process(proc, -6);
}

// Forks the child; its pid, or -1 when the report socket or the fork failed.
// `*report` is bidirectional: the child waits on it until the parent registers
// its group with the watchdog and sends the go byte (#787), then writes any
// exec failure back down it (or closes it via FD_CLOEXEC on exec).
static pid_t fork_child(ProcessResult *proc, int *report) {
  int pair[2];
  *report = -1;
  if (!guard_socket(pair))
    return -1;
  pid_t pid = guard_fork();
  if (pid == 0) {
    close(pair[0]);
    execute_process_child(proc, pair[1]);
  }
  close(pair[1]);
  if (pid < 0) {
    close(pair[0]);
    return pid;
  }
  setpgid(pid, pid);
  *report = pair[0];
  return pid;
}

static int64_t launch_process(ProcessResult *proc) OSP_DROPS(process_mutex) {
  int report = -1;
  proc->pid = fork_child(proc, &report);
  if (proc->pid < 0) {
    osp_io_error_set(spawn_op(proc), proc->command, errno);
    close_pipe_pair(proc->stdout_pipe);
    close_pipe_pair(proc->stderr_pipe);
    return abandon_process(proc, -6);
  }
  bool tied = guard_child(proc->pid);
  if (tied)
    guard_release_go(report);
  int failure = tied ? read_child_errno(report) : 0;
  close(report);
  if (failure != 0)
    return abandon_failed_exec(proc, failure);
  if (!tied)
    return abandon_unguarded_process(proc);
  processes[process_slot(proc->process_id)] = proc;
  // Callbacks allocate concurrently with the caller: lock the shared heap first.
  osp_mem_notify_multithreaded();
  if (osp_thread_start(&proc->monitor_thread, process_monitor_thread, proc, false) != 0)
    return abandon_unmonitored_process(proc);
  process_unlock();
  return proc->process_id;
}

static int64_t spawn_allocated_process(int64_t id, const char *command,
                                      ProcessCallback callback, const ChildPlan *plan)
    OSP_DROPS(process_mutex) {
  ProcessResult *proc = create_process(id, callback);
  if (!proc) {
    process_unlock();
    return -3;
  }
  proc->plan = plan;
  int64_t error = prepare_process(proc, command);
  return error != 0 ? abandon_process(proc, error) : launch_process(proc);
}

// Implements [BUILTIN-PROCESS-FAILURE]: argument checks precede capacity checks;
// failed spawns release every resource and spend exactly one handle number.
static int64_t spawn_process(const char *command, ProcessCallback callback,
                             const ChildPlan *plan) {
  if (!command || !process_callback_present(callback))
    return -1;
  process_lock();
  int64_t id = claim_process_id();
  if (id < 0) {
    process_unlock();
    return id;
  }
  return spawn_allocated_process(id, command, callback, plan);
}

#endif
