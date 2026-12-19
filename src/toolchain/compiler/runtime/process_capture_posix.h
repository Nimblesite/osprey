// process_capture_posix.h — runArgv's POSIX half [BUILTIN-PROCESS-ARGV]:
// fork + execvp with no shell. Included once by process_capture.h.
#ifndef OSPREY_PROCESS_CAPTURE_POSIX_H
#define OSPREY_PROCESS_CAPTURE_POSIX_H

#include <poll.h>

// Reads whichever of the two pipes is ready until both reach end of file.
static void capture_drain(int out_fd, int err_fd, CaptureBuffer *out, CaptureBuffer *err) {
  struct pollfd fds[2] = {{out_fd, POLLIN, 0}, {err_fd, POLLIN, 0}};
  CaptureBuffer *sinks[2] = {out, err};
  char chunk[8192];
  while (fds[0].fd >= 0 || fds[1].fd >= 0) {
    int ready = poll(fds, 2, -1);
    if (ready < 0) {
      if (errno == EINTR) continue;
      return;
    }
    for (int i = 0; i < 2; i++) {
      if (fds[i].fd >= 0 && fds[i].revents != 0) {
        ssize_t got = read(fds[i].fd, chunk, sizeof chunk);
        if (got > 0) {
          capture_append(sinks[i], chunk, (size_t)got);
        } else if (got == 0 || errno != EINTR) {
          fds[i].fd = -1;
        }
      }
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
  int null_in = open("/dev/null", O_RDONLY);
  if (null_in >= 0) {
    dup2(null_in, STDIN_FILENO);
    if (null_in > STDERR_FILENO) close(null_in);
  }
  dup2(out[1], STDOUT_FILENO);
  dup2(err[1], STDERR_FILENO);
  capture_close(out[0], out[1], err[0]);
  capture_close(err[1], report[0], -1);
  if (cwd[0] == '\0' || chdir(cwd) == 0) {
    execvp(argv[0], argv);
  }
  int failure = errno;
  ssize_t wrote = write(report[1], &failure, sizeof failure);
  (void)wrote;
  _exit(127);
}

// Creates a pipe with FD_CLOEXEC on both ends so concurrent forks never inherit it.
static int capture_pipe_cloexec(int pair[2]) {
  if (pipe(pair) != 0) return -1;
  if (fcntl(pair[0], F_SETFD, FD_CLOEXEC) != 0 || fcntl(pair[1], F_SETFD, FD_CLOEXEC) != 0) {
    return -1;
  }
  return 0;
}

// Reads the child's exec/chdir errno from `fd`, retrying across EINTR.
static int capture_read_errno(int fd) {
  int failure = 0;
  size_t got = 0;
  while (got < sizeof failure) {
    ssize_t n = read(fd, (char *)&failure + got, sizeof failure - got);
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) return 0;
    got += (size_t)n;
  }
  return failure;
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
static int capture_reap(pid_t pid, bool tied) {
  siginfo_t info;
  while (waitid(P_PID, pid, &info, WEXITED | WNOWAIT) < 0 && errno == EINTR) {
  }
  kill(-pid, SIGKILL);
  int raw = 0;
  while (waitpid(pid, &raw, 0) < 0 && errno == EINTR) {
  }
  if (tied)
    guard_release(pid);
  return raw;
}

static int capture_pipes3(int o[2], int e[2], int r[2]) {
  if (capture_pipe_cloexec(o) == 0 && capture_pipe_cloexec(e) == 0 && capture_pipe_cloexec(r) == 0)
    return 0;
  int saved = errno;
  capture_close(o[0], o[1], e[0]);
  capture_close(e[1], r[0], r[1]);
  return saved;
}

// Forks and runs argv; 0 with the child's status, or the errno that stopped
// it (no pipes, no fork, no watchdog, exec or chdir refused).
static int capture_run(char *const argv[], const char *cwd, CaptureBuffer *out, CaptureBuffer *err,
                       int64_t *status) {
  int o[2] = {-1, -1}, e[2] = {-1, -1}, r[2] = {-1, -1};
  int failure = capture_pipes3(o, e, r);
  pid_t pid = failure ? -1 : guard_fork();
  if (pid == 0)
    capture_child(argv, cwd, o, e, r);
  if (failure)
    return failure;
  capture_close(o[1], e[1], r[1]);
  int unguarded = pid > 0 ? capture_guard(pid) : 0;
  failure = pid < 0 ? errno : capture_read_errno(r[0]);
  failure = failure ? failure : unguarded;
  if (pid > 0 && failure == 0)
    capture_drain(o[0], e[0], out, err);
  capture_close(o[0], e[0], r[0]);
  int raw = pid > 0 ? capture_reap(pid, !unguarded) : 0;
  *status = WIFEXITED(raw) ? WEXITSTATUS(raw) : 128 + WTERMSIG(raw);
  return failure;
}

#endif // OSPREY_PROCESS_CAPTURE_POSIX_H
