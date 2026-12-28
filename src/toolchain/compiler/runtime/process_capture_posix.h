// process_capture_posix.h — runArgv's POSIX half [BUILTIN-PROCESS-ARGV]:
// fork + execvp with no shell. Included once by process_capture.h.
#ifndef OSPREY_PROCESS_CAPTURE_POSIX_H
#define OSPREY_PROCESS_CAPTURE_POSIX_H

#include <poll.h>

// How long each capture_drain poll waits before it checks whether the program
// has exited (#786).
#define CAPTURE_POLL_MS 50

// Reads one ready pipe into its buffer; 0 once that pipe has hit end of file.
// A read that made no progress is end of file or a hard error: both end it.
static int capture_read_ready(int fd, CaptureBuffer *sink, char *chunk, size_t cap) {
  ssize_t got = read(fd, chunk, cap);
  if (got > 0)
    capture_append(sink, chunk, (size_t)got);
  return !(got == 0 || (got < 0 && errno != EINTR));
}

// Whether `pid` has exited, without reaping it: capture_reap does that once
// the pipes are done [BUILTIN-PROCESS-ARGV].
static bool capture_exited(pid_t pid) {
  siginfo_t info;
  memset(&info, 0, sizeof info);
  return waitid(P_PID, pid, &info, WEXITED | WNOHANG | WNOWAIT) == 0 && info.si_pid == pid;
}

// Chunks read from each pipe after the program exits: a pipe buffer holds at
// most 64 KiB of what it wrote, so this bound only stops a grandchild that
// keeps writing from holding the run open.
#define CAPTURE_TAIL_CHUNKS 64

// Whether one pipe has data or end of file waiting now, across EINTR.
static bool capture_ready_now(struct pollfd *ready) {
  int got;
  do {
    got = poll(ready, 1, 0);
  } while (got < 0 && errno == EINTR);
  return got > 0;
}

// Reads whatever is already waiting on the pipes without blocking, so the
// program's last output is never lost when its exit ends the drain: a ready
// pipe yields chunks while `osp_capture_tail_more` says the tail has more.
static void capture_drain_buffered(const int fds[2], CaptureBuffer *sinks[2]) {
  char chunk[8192];
  for (int i = 0; i < 2; i++) {
    struct pollfd ready = {fds[i], POLLIN, 0};
    for (int n = 0; fds[i] >= 0 &&
                    osp_capture_tail_more(n, CAPTURE_TAIL_CHUNKS, capture_ready_now(&ready)) &&
                    capture_read_ready(fds[i], sinks[i], chunk, sizeof chunk);
         n++) {
    }
  }
}

// Reads whichever of the two pipes is ready until both reach end of file or
// the program exits, whichever comes first (#786). Waiting for end of file
// alone hung runArgv on a grandchild that escaped into its own session and
// kept the pipes open long after the program was gone [BUILTIN-PROCESS-ARGV].
static void capture_drain(int out_fd, int err_fd, pid_t pid, CaptureBuffer *out, CaptureBuffer *err) {
  struct pollfd fds[2] = {{out_fd, POLLIN, 0}, {err_fd, POLLIN, 0}};
  int live[2] = {out_fd, err_fd};
  CaptureBuffer *sinks[2] = {out, err};
  char chunk[8192];
  while (live[0] >= 0 || live[1] >= 0) {
    int ready = poll(fds, 2, CAPTURE_POLL_MS);
    if (ready < 0) {
      if (errno == EINTR) continue;
      return;
    }
    for (int i = 0; i < 2; i++) {
      if (live[i] < 0) continue;
      if (fds[i].revents != 0 && !capture_read_ready(live[i], sinks[i], chunk, sizeof chunk))
        live[i] = fds[i].fd = -1;
    }
    if (capture_exited(pid)) {
      capture_drain_buffered(live, sinks);
      return;
    }
  }
}

static void capture_close_fd(int fd) {
  if (fd >= 0) {
    close(fd);
  }
}

static void capture_close(int a, int b, int c) {
  capture_close_fd(a);
  capture_close_fd(b);
  capture_close_fd(c);
}

// The child: stdout and stderr onto the pipes, stdin from /dev/null, into
// `cwd`, then exec. Closes inherited pipe ends before exec; a failure writes
// its errno down `report[1]` and exits.
static void capture_child(char *const argv[], const char *cwd, const int out[2], const int err[2],
                          const int report[2]) {
  // Lead a group the watchdog can end with this process [BUILTIN-PROCESS-ORPHANS].
  setpgid(0, 0);
  capture_close_fd(report[0]);
  if (!guard_await_go(report[1]))
    _exit(127);
  int null_in = open("/dev/null", O_RDONLY);
  if (null_in >= 0) {
    dup2(null_in, STDIN_FILENO);
    if (null_in > STDERR_FILENO) close(null_in);
  }
  dup2(out[1], STDOUT_FILENO);
  dup2(err[1], STDERR_FILENO);
  capture_close(out[0], out[1], err[0]);
  capture_close_fd(err[1]);
  if (cwd[0] == '\0' || chdir(cwd) == 0) {
    execvp(argv[0], argv);
  }
  int failure = errno;
  ssize_t wrote = write(report[1], &failure, sizeof failure);
  (void)wrote;
  _exit(127);
}

// Ties the child's group to this process; 0, or the errno that leaves it
// untied, in which case the group is already ended [BUILTIN-PROCESS-ORPHANS].
static int capture_guard(pid_t pid) {
  setpgid(pid, pid);
  if (guard_child(pid))
    return 0;
  int unguarded = errno ? errno : EAGAIN;
  kill(-pid, SIGKILL);
  return unguarded;
}

// Waits for the program, ends whatever it left running in its group, then
// reaps it: the run's tree never outlives the run, and the unreaped leader
// keeps the group id from being reused until the kill has landed.
static bool capture_reap(pid_t pid, bool tied, int *raw_out) {
  siginfo_t info;
  while (waitid(P_PID, pid, &info, WEXITED | WNOWAIT) < 0 && errno == EINTR) {
  }
  kill(-pid, SIGKILL);
  int raw = 0;
  pid_t reaped;
  do {
    reaped = waitpid(pid, &raw, 0);
  } while (reaped < 0 && errno == EINTR);
  if (tied)
    guard_release(pid);
  *raw_out = raw;
  return reaped == pid;
}

static int capture_pipes3(int o[2], int e[2], int r[2]) {
  if (pipe_cloexec(o) == 0 && pipe_cloexec(e) == 0 && guard_socket(r))
    return 0;
  int saved = errno;
  capture_close(o[0], o[1], e[0]);
  capture_close(e[1], r[0], r[1]);
  return saved;
}

// Forks and runs argv; 0 with the child's exit code and signal kept apart
// [BUILTIN-PROCESS-STATUS], or the errno that stopped it (no pipes, no fork,
// no watchdog, exec or chdir refused). ECHILD when the host has reaped the
// child already, as it does where SIGCHLD is ignored: how it ended is lost.
static int capture_run(char *const argv[], const char *cwd, CaptureBuffer *out, CaptureBuffer *err,
                       int64_t *status, int64_t *signal) {
  int o[2] = {-1, -1}, e[2] = {-1, -1}, r[2] = {-1, -1};
  int failure = capture_pipes3(o, e, r);
  pid_t pid = failure ? -1 : guard_fork();
  if (pid == 0)
    capture_child(argv, cwd, o, e, r);
  if (failure)
    return failure;
  capture_close(o[1], e[1], r[1]);
  int unguarded = pid > 0 ? capture_guard(pid) : 0;
  if (pid > 0 && unguarded == 0)
    guard_release_go(r[0]);
  failure = pid < 0 ? errno : (unguarded == 0 ? read_child_errno(r[0]) : 0);
  failure = failure ? failure : unguarded;
  if (pid > 0 && failure == 0)
    capture_drain(o[0], e[0], pid, out, err);
  capture_close(o[0], e[0], r[0]);
  int raw = 0;
  bool reaped = pid > 0 && capture_reap(pid, !unguarded, &raw);
  bool exited = reaped && WIFEXITED(raw);
  bool signaled = reaped && WIFSIGNALED(raw);
  *status = exited ? WEXITSTATUS(raw) : -1;
  *signal = signaled ? WTERMSIG(raw) : 0;
  return failure == 0 && !exited && !signaled ? ECHILD : failure;
}

#endif // OSPREY_PROCESS_CAPTURE_POSIX_H
