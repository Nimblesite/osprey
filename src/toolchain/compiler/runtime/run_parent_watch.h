// A program started by `osprey --run` ends when its runner dies [RUN-PARENT-DEATH]
// (docs/specs/tooling/TestRunner.md). The runner waits for the
// program, so killing the runner alone used to leave the program running with
// nobody watching it, and test runners kill exactly that one process. The
// runner names itself in OSPREY_RUN_PARENT; each memory backend calls
// run_parent_watch from osp_mem_boot, the first thing a compiled main does.
#ifndef OSPREY_RUN_PARENT_WATCH_H
#define OSPREY_RUN_PARENT_WATCH_H

#if (defined(__APPLE__) || defined(__linux__)) && !defined(OSP_SYMBOLIC)
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
#if defined(__linux__)
#include <string.h>
#include <sys/prctl.h>
#else
#include <dispatch/dispatch.h>
#include <sys/sysctl.h>
#endif

#define OSP_RUN_ORPHANED_STATUS 1

// Broken-code quarantine [FAILURE-EXPLICIT]: nobody is left to read this
// program's result, so it stops without running anything further.
static void run_parent_died(void *unused) {
  (void)unused;
  _exit(OSP_RUN_ORPHANED_STATUS);
}

#define OSP_RUN_POLL_NSEC 50000000L

// The fallback watch when the system offers none: look every 50 ms, and end
// once this process is no longer the runner's child.
static void *run_parent_poll(void *named) {
  pid_t runner = (pid_t)(intptr_t)named;
  const struct timespec interval = {0, OSP_RUN_POLL_NSEC};
  while (getppid() == runner) {
    (void)nanosleep(&interval, NULL);
  }
  run_parent_died(NULL);
  return NULL;
}

// Start the poll on its own thread. A process that cannot start even that is
// left with no watch, so it says so rather than run on silently.
static inline void run_parent_poll_start(pid_t runner) {
  pthread_t poll;
  if (pthread_create(&poll, NULL, run_parent_poll, (void *)(intptr_t)runner) == 0) {
    (void)pthread_detach(poll);
  } else {
    (void)fputs("osprey: cannot watch the runner named in OSPREY_RUN_PARENT; this program will outlive it\n", stderr);
  }
}

// Ask the system to end this process when `runner` exits, and poll when the
// system refuses ([RUN-PARENT-DEATH]): a watch that silently arms nothing is
// the orphan this exists to prevent.
static inline void run_parent_arm(pid_t runner) {
#if defined(__linux__)
  if (prctl(PR_SET_PDEATHSIG, SIGKILL) != 0) {
    run_parent_poll_start(runner);
  }
#else
  dispatch_source_t watch = dispatch_source_create(DISPATCH_SOURCE_TYPE_PROC, (uintptr_t)runner, DISPATCH_PROC_EXIT,
                                                   dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
  if (watch) {
    dispatch_source_set_event_handler_f(watch, run_parent_died);
    dispatch_resume(watch);
  } else {
    run_parent_poll_start(runner);
  }
#endif
}

#if defined(__linux__)
// The state letter in /proc/<pid>/stat, after the parenthesised program name,
// or 0 when it cannot be read.
static inline char run_process_state(pid_t pid) {
  char path[32];
  char stat[512];
  (void)snprintf(path, sizeof path, "/proc/%ld/stat", (long)pid);
  FILE *file = fopen(path, "r");
  size_t got = file ? fread(stat, 1, sizeof stat - 1, file) : 0;
  if (file) {
    (void)fclose(file);
  }
  stat[got] = '\0';
  const char *name_end = strrchr(stat, ')');
  return name_end && name_end[1] == ' ' ? name_end[2] : 0;
}
#endif

// Whether `runner` still runs. A killed process nobody has reaped yet keeps its
// id and still accepts signals, so `kill(runner, 0)` alone calls it alive. One
// this user may not signal, or whose state cannot be read, counts as running.
static inline int run_runner_alive(pid_t runner) {
  if (kill(runner, 0) != 0 && errno == ESRCH) {
    return 0;
  }
#if defined(__linux__)
  char state = run_process_state(runner);
  return state != 'Z' && state != 'X';
#else
  struct kinfo_proc info;
  size_t size = sizeof info;
  int query[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, (int)runner};
  return sysctl(query, 4, &info, &size, NULL, 0) != 0 || (size != 0 && info.kp_proc.p_stat != SZOMB);
#endif
}

static inline void run_parent_watch(void) {
  const char *named = getenv("OSPREY_RUN_PARENT");
  long runner = named ? strtol(named, NULL, 10) : 0;
  if (runner <= 1) {
    return;
  }
  (void)unsetenv("OSPREY_RUN_PARENT"); // a process this program starts has another parent
  if (getppid() == (pid_t)runner) {
    run_parent_arm((pid_t)runner);
  } else if (run_runner_alive((pid_t)runner)) {
    return; // the named runner was inherited from further up and is not this program's parent
  }
  if (getppid() != (pid_t)runner) {
    run_parent_died(NULL); // the runner died before the watch was armed
  }
}
#else
static inline void run_parent_watch(void) {}
#endif

#endif
