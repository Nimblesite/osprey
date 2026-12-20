// process_guard.h — every child ends with its Osprey parent, however the parent
// ends, SIGKILL included [BUILTIN-PROCESS-ORPHANS] (#770). POSIX only; Windows
// gets the same guarantee from each child's Job Object.
//
// The first guarded child starts a watchdog: a /bin/sh, adopted by init, in
// its own process group that ignores the terminal's signals and reads its stdin from a socket
// whose other end only this process holds (close-on-exec, so no child
// inherits it). Each spawned child leads its own process group and is
// registered by group id; it is unregistered once reaped. When this process
// ends for any reason the kernel closes the socket, the watchdog reads end of
// file and SIGKILLs every group still registered.
//
// Included once by system_runtime.c's POSIX half, before the spawn code.
#ifndef OSPREY_PROCESS_GUARD_H
#define OSPREY_PROCESS_GUARD_H

#ifdef OSP_SYMBOLIC
// The symbolic runtime never gets this far: fork is unmodelled and stops the
// path first [SYMEX-MOCK-UNSUPPORTED].
static bool guard_child(pid_t group) {
  (void)group;
  return true;
}
static void guard_release(pid_t group) { (void)group; }
static pid_t guard_fork(void) { return fork(); }
static bool guard_socket(int pair[2]) {
  (void)pair;
  return false;
}
static bool guard_await_go(int fd) {
  (void)fd;
  return true;
}
static void guard_release_go(int fd) { (void)fd; }
#else
#include <spawn.h>
#include <sys/socket.h>

// Live guarded groups: spawnProcess's 1000 slots plus concurrent runArgv runs.
#define GUARD_MAX 4096

// `+ <pgid>` registers, `- <pgid>` unregisters; end of input kills the rest.
// The launcher shell starts the watchdog in the background reading fd 3 (the
// socket) and exits at once, so the watchdog belongs to init, never to this
// process: no waitpid here ever sees it. At end of input it freezes each
// tree as process_tree_posix.h does, with `ps` snapshots: SIGSTOP to every
// group, then to each process in a registered group, or whose parent or group
// is in the set, until a snapshot adds nothing; then SIGKILL to them all, so
// a descendant in a new session ends too [BUILTIN-PROCESS-TREE]. The set
// starts empty, not with the group ids: a leader already reaped by init may
// have its pid reused by an unrelated process, which no group test matches.
// Wait for the dying parent `$1` to finish reparenting its guarded leaders
// before sending SIGSTOP: stopping a child while the parent is between closing
// its file descriptors (`exit_files`) and reparenting (`exit_notify`) causes
// POSIX to deliver SIGHUP+SIGCONT to the newly orphaned process group, which
// kills the shell before `ps` can discover escaped descendants (#787).
// Prepending members (`S=" $1$S"`) also kills leaves before parents.
static char guard_script[] =
    "P=$1; trap '' INT HUP TERM QUIT PIPE; "
    "( L=; while read op g; do case $op in "
    "+) L=\"$L $g\" ;; "
    "-) n=; for x in $L; do [ \"$x\" = \"$g\" ] || n=\"$n $x\"; done; L=$n ;; "
    "esac; done; "
    "[ -n \"$L\" ] || exit 0; PATH=/bin:/usr/bin; G=\" $L \"; S=\" \"; "
    "w=0; o=1; while [ $o = 1 ] && [ $w -lt 64 ]; do o=0; w=$((w+1)); "
    "set -- $(ps -A -o pid= -o ppid= -o pgid=); "
    "while [ $# -ge 3 ]; do m=; case \"$S\" in *\" $2 \"*|*\" $3 \"*) m=1 ;; esac; "
    "case \"$G\" in *\" $3 \"*) m=1; [ \"$2\" = \"$P\" ] && o=1 ;; esac; "
    "case \"$S\" in *\" $1 \"*) m= ;; esac; "
    "[ -z \"$m\" ] || S=\" $1$S\"; shift 3; done; done; "
    "for g in $L; do kill -s STOP -- \"-$g\" 2>/dev/null; done; "
    "for p in $S; do kill -s STOP \"$p\" 2>/dev/null; done; "
    "r=0; a=1; while [ $a = 1 ] && [ $r -lt 64 ]; do a=0; r=$((r+1)); "
    "set -- $(ps -A -o pid= -o ppid= -o pgid=); "
    "while [ $# -ge 3 ]; do m=; case \"$S\" in *\" $2 \"*|*\" $3 \"*) m=1 ;; esac; "
    "case \"$G\" in *\" $3 \"*) m=1 ;; esac; case \"$S\" in *\" $1 \"*) m= ;; esac; "
    "[ -z \"$m\" ] || { kill -s STOP \"$1\" 2>/dev/null; S=\" $1$S\"; a=1; }; "
    "shift 3; done; done; "
    "for p in $S; do kill -s KILL \"$p\" 2>/dev/null; done; "
    "for g in $L; do kill -s KILL -- \"-$g\" 2>/dev/null; done ) <&3 3<&- &";
static char guard_shell[] = "sh";
// The watchdog runs shell builtins and `ps` by full PATH, so it needs no environment.
static char *guard_env[] = {NULL};
static char guard_dash_c[] = "-c";

static pthread_mutex_t guard_mutex = PTHREAD_MUTEX_INITIALIZER;
static int guard_fd = -1;
static pid_t guarded[GUARD_MAX];
static size_t guarded_count = 0;

// A socket pair no child inherits; this end never raises SIGPIPE.
static bool guard_socket(int pair[2]) {
#ifdef SOCK_CLOEXEC
  int type = SOCK_STREAM | SOCK_CLOEXEC;
#else
  int type = SOCK_STREAM;
#endif
  if (socketpair(AF_UNIX, type, 0, pair) != 0)
    return false;
  fcntl(pair[0], F_SETFD, FD_CLOEXEC);
  fcntl(pair[1], F_SETFD, FD_CLOEXEC);
#ifdef SO_NOSIGPIPE
  int one = 1;
  setsockopt(pair[0], SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof(one));
#endif
  return true;
}

// Moves `input` onto fd 3 with FD_CLOEXEC cleared; macOS adddup2(3, 3) keeps
// FD_CLOEXEC, so fd 3 bounces through fd 0 (replaced by /dev/null right after).
static void guard_dup_input(posix_spawn_file_actions_t *actions, int input) {
  if (input == 3) {
    posix_spawn_file_actions_adddup2(actions, 3, STDIN_FILENO);
    posix_spawn_file_actions_adddup2(actions, STDIN_FILENO, 3);
  } else {
    posix_spawn_file_actions_adddup2(actions, input, 3);
  }
}

// The watchdog's launcher, handed `input` as fd 3, in a process group of its
// own; 0 or the posix_spawn error.
static int guard_spawn(int input, pid_t *pid) {
  posix_spawn_file_actions_t actions;
  posix_spawnattr_t attributes;
  posix_spawn_file_actions_init(&actions);
  guard_dup_input(&actions, input);
  posix_spawn_file_actions_addopen(&actions, STDIN_FILENO, "/dev/null", O_RDONLY, 0);
  posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, "/dev/null", O_WRONLY, 0);
  posix_spawn_file_actions_adddup2(&actions, STDOUT_FILENO, STDERR_FILENO);
  posix_spawnattr_init(&attributes);
  posix_spawnattr_setflags(&attributes, POSIX_SPAWN_SETPGROUP);
  posix_spawnattr_setpgroup(&attributes, 0);
  char parent[32];
  snprintf(parent, sizeof(parent), "%ld", (long)getpid());
  char *argv[] = {guard_shell, guard_dash_c, guard_script, guard_shell, parent, NULL};
  int failed = posix_spawn(pid, "/bin/sh", &actions, &attributes, argv, guard_env);
  posix_spawn_file_actions_destroy(&actions);
  posix_spawnattr_destroy(&attributes);
  return failed;
}

// Starts the watchdog on a fresh socket; false with errno set. Caller holds
// guard_mutex.
static bool guard_start(void) {
  int pair[2];
  if (!guard_socket(pair))
    return false;
  pid_t pid = 0;
  int failed = guard_spawn(pair[1], &pid);
  close(pair[1]);
  while (failed == 0 && waitpid(pid, NULL, 0) < 0 && errno == EINTR) {
  }
  if (failed != 0) {
    close(pair[0]);
    errno = failed;
    return false;
  }
  guard_fd = pair[0];
  return true;
}

// One `+`/`-` line to the watchdog. Caller holds guard_mutex.
static bool guard_send(char op, pid_t group) {
  char line[32];
  int length = snprintf(line, sizeof(line), "%c %ld\n", op, (long)group);
#ifdef MSG_NOSIGNAL
  int flags = MSG_NOSIGNAL;
#else
  int flags = 0;
#endif
  ssize_t sent;
  do {
    sent = send(guard_fd, line, (size_t)length, flags);
  } while (sent < 0 && errno == EINTR);
  return sent == length;
}

// A watchdog that is gone (killed from outside) is replaced and told every
// group again. Caller holds guard_mutex.
static bool guard_restart(void) {
  if (guard_fd >= 0)
    close(guard_fd);
  guard_fd = -1;
  if (!guard_start())
    return false;
  for (size_t i = 0; i < guarded_count; i++) {
    if (!guard_send('+', guarded[i]))
      return false;
  }
  return true;
}

// Ties process group `group` to this process's life. False when the
// watchdog cannot be reached or the table is full; the caller must then end
// the child, because nothing would end it with this process.
static bool guard_child(pid_t group) {
  pthread_mutex_lock(&guard_mutex);
  bool tied = osp_guard_has_room((int64_t)guarded_count, GUARD_MAX);
  errno = tied ? 0 : EAGAIN;
  if (tied) {
    guarded[guarded_count++] = group;
    // Replace the watchdog only once it is known to be gone: closing a live
    // one's socket would make it end every child.
    bool connected = guard_fd >= 0;
    tied = (connected && guard_send('+', group)) ||
           (osp_guard_replace(connected, errno == EPIPE || errno == ECONNRESET) && guard_restart());
    if (!tied)
      guarded_count--;
  }
  pthread_mutex_unlock(&guard_mutex);
  return tied;
}

// The child was reaped: its group id may now be reused, so the watchdog must
// forget it. A failed send needs nothing more: a restart resends the table.
static void guard_release(pid_t group) {
  pthread_mutex_lock(&guard_mutex);
  for (size_t i = 0; i < guarded_count; i++) {
    if (guarded[i] == group) {
      guarded[i] = guarded[--guarded_count];
      if (guard_fd >= 0)
        (void)guard_send('-', group);
      break;
    }
  }
  pthread_mutex_unlock(&guard_mutex);
}

// Serializes fork() against guard_socket() so that on platforms without
// SOCK_CLOEXEC (macOS) no concurrent child inherits pair[0] before
// fcntl(FD_CLOEXEC) runs, and closes any open watchdog socket in the child
// right after fork() so it never holds the watchdog open before exec().
static pid_t guard_fork(void) {
  pthread_mutex_lock(&guard_mutex);
  pid_t pid = fork();
  if (pid == 0 && guard_fd >= 0) {
    close(guard_fd);
    guard_fd = -1;
  } else if (pid != 0) {
    pthread_mutex_unlock(&guard_mutex);
  }
  return pid;
}

// Waits on the bidirectional exec-report socket for the parent's go-ahead byte
// after the child's group is registered with the watchdog; false means the
// parent died or refused to guard us, so the child exits before exec (#787).
static bool guard_await_go(int fd) {
  char byte = 0;
  ssize_t got;
  do {
    got = read(fd, &byte, 1);
  } while (got < 0 && errno == EINTR);
  return got == 1;
}

// Sends the go-ahead byte on the bidirectional exec-report socket once the
// child's group is registered with the watchdog; never raises SIGPIPE.
static void guard_release_go(int fd) {
  char byte = 'g';
#ifdef MSG_NOSIGNAL
  int flags = MSG_NOSIGNAL;
#else
  int flags = 0;
#endif
  while (send(fd, &byte, 1, flags) < 0 && errno == EINTR) {
  }
}

#endif // OSP_SYMBOLIC
#endif // OSPREY_PROCESS_GUARD_H
