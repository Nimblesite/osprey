// killProcess and releasing a running process on POSIX [BUILTIN-PROCESS-KILL]
// [BUILTIN-PROCESS-RELEASE]
// (docs/specs/runtime/0012-Built-InFunctions.md): one kill ends the shell and
// every descendant in its process group, then await reports -1 and the handle
// keeps its lifecycle under [BUILTIN-PROCESS-RECYCLE].
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include "io_error.h"
#include "test_system_shared.h"

extern int64_t spawn_process_with_handler(const char *command,
                                          void (*handler)(int64_t, int64_t, char *));
extern int64_t await_process(int64_t process_id);
extern void cleanup_process(int64_t process_id);
extern int64_t kill_process(int64_t process_id);

// A kill that does not end the tree leaves await parked for the full sleep;
// SIGALRM's default action turns that hang into a reported death.
enum { KILL_STALL_BUDGET_SECONDS = 20, KILL_WITHIN_MS = 5000, RACE_ROUNDS = 64 };

static int64_t elapsed_ms(const struct timespec *since) {
  struct timespec now;
  assert(clock_gettime(CLOCK_MONOTONIC, &now) == 0);
  return (now.tv_sec - since->tv_sec) * 1000 + (now.tv_nsec - since->tv_nsec) / 1000000;
}

static void sleep_ms(long ms) {
  struct timespec pause = {.tv_sec = ms / 1000, .tv_nsec = (ms % 1000) * 1000000};
  nanosleep(&pause, NULL);
}

// The pid the tracked shell printed, once its first line has arrived.
static pid_t await_printed_pid(void) {
  for (int waited = 0; waited < KILL_WITHIN_MS; waited += 5) {
    pthread_mutex_lock(&g_capture.mutex);
    pid_t pid = strchr(g_capture.out, '\n') ? (pid_t)atol(g_capture.out) : 0;
    pthread_mutex_unlock(&g_capture.mutex);
    if (pid > 0)
      return pid;
    sleep_ms(5);
  }
  assert(!"the shell never printed its sleeper's pid");
  return 0;
}

// The orphaned grandchild is reaped by init, not by us, so poll until it is
// gone rather than waiting on it.
static void assert_gone(pid_t pid) {
  for (int waited = 0; waited < KILL_WITHIN_MS; waited += 5) {
    if (kill(pid, 0) != 0 && errno == ESRCH)
      return;
    sleep_ms(5);
  }
  assert(!"a descendant outlived the end of its tree");
}

// The acceptance case: the shell starts `sleep 60` as a grandchild and waits.
// One kill ends both well inside the timeout, the exit event fires exactly
// once with -9 [BUILTIN-PROCESS-STATUS], and a second kill is still Success.
static void test_kill_ends_a_grandchild_inside_the_timeout(void) {
  capture_reset();
  alarm(KILL_STALL_BUDGET_SECONDS);
  int64_t id = spawn_process_with_handler("sleep 60 & echo $!; wait", capture_handler);
  assert(id > 0);
  pid_t sleeper = await_printed_pid();
  assert(kill(sleeper, 0) == 0 && "the grandchild is running before the kill");
  struct timespec started;
  assert(clock_gettime(CLOCK_MONOTONIC, &started) == 0);
  assert(kill_process(id) == 0);
  assert(await_process(id) == -9);
  assert(elapsed_ms(&started) < KILL_WITHIN_MS);
  assert_gone(sleeper);
  alarm(0);
  pthread_mutex_lock(&g_capture.mutex);
  assert(g_capture.exit_events == 1 && g_capture.exit_code == -9);
  pthread_mutex_unlock(&g_capture.mutex);
  assert(kill_process(id) == 0 && "killing twice is Success");
  assert(await_process(id) == -9 && "a second kill does not change the status");
  cleanup_process(id);
  assert(kill_process(id) == -1 && "a released handle is refused");
}

// [BUILTIN-PROCESS-STATUS] (#788): normal exit codes (including 139) stay
// non-negative and signal deaths report -N, so faults, external SIGKILL,
// killProcess (-9), normal exit codes and a dead handle never collide (#990).
static const struct {
  const char *cmd;
  int64_t expected;
} STATUS_CASES[] = {
    {"exit 0", 0},
    {"exit 1", 1},
    {"exit 139", 139},
    {"kill -1 $$", -SIGHUP},
    {"kill -11 $$", -SIGSEGV},
    {"kill -6 $$", -SIGABRT},
    {"kill -9 $$", -SIGKILL},
    {"kill -15 $$", -SIGTERM},
};

static void test_signal_and_exit_codes_never_collide(void) {
  for (size_t i = 0; i < sizeof STATUS_CASES / sizeof STATUS_CASES[0]; i++) {
    int64_t expected = STATUS_CASES[i].expected;
    capture_reset();
    int64_t id = spawn_process_with_handler(STATUS_CASES[i].cmd, capture_handler);
    assert(id > 0);
    assert(await_process(id) == expected);
    pthread_mutex_lock(&g_capture.mutex);
    assert(g_capture.exit_events == 1 && g_capture.exit_code == expected);
    pthread_mutex_unlock(&g_capture.mutex);
    cleanup_process(id);
    assert(await_process(id) == OSP_NO_STATUS && "a released handle has no status");
    assert(strstr(osp_io_error(), "no such handle") && "and the reason says so");
  }
}

// A process that already finished keeps its own exit status: kill has nothing
// to end, so it is Success and changes nothing.
static void test_kill_after_natural_exit_keeps_the_status(void) {
  capture_reset();
  int64_t id = spawn_process_with_handler("exit 3", capture_handler);
  assert(id > 0 && await_process(id) == 3);
  assert(kill_process(id) == 0);
  assert(kill_process(id) == 0);
  assert(await_process(id) == 3);
  pthread_mutex_lock(&g_capture.mutex);
  assert(g_capture.exit_events == 1 && g_capture.exit_code == 3);
  pthread_mutex_unlock(&g_capture.mutex);
  cleanup_process(id);
}

// Handles never issued, out of range or already released are refused, and the
// refusal touches no live process.
static void test_kill_refuses_unknown_handles(void) {
  assert(kill_process(0) == -1);
  assert(kill_process(-3) == -1);
  assert(kill_process(999) == -1);
  assert(kill_process(999999) == -1);
  int64_t live = spawn_process_with_handler("sleep 60", capture_handler);
  assert(live > 0);
  assert(kill_process(live + 1) == -1 && kill_process(live - 1000) == -1);
  assert(kill_process(live) == 0 && await_process(live) == -9);
  cleanup_process(live);
}

// A kill issued the instant spawn returns, before the child has run at all,
// still lands: the parent created the process group before handing out the
// handle. Racing natural exits, kill is always Success, and await reports
// either the natural 0 or the killed -9, never anything else.
static void test_kill_races_spawn_and_exit(void) {
  alarm(KILL_STALL_BUDGET_SECONDS);
  int64_t early = spawn_process_with_handler("sleep 60", capture_handler);
  assert(early > 0 && kill_process(early) == 0 && await_process(early) == -9);
  cleanup_process(early);
  for (int round = 0; round < RACE_ROUNDS; round++) {
    int64_t id = spawn_process_with_handler("true", capture_handler);
    assert(id > 0);
    if (round % 2)
      sleep_ms(round % 7);
    assert(kill_process(id) == 0);
    int64_t status = await_process(id);
    assert(status == 0 || status == -9);
    assert(kill_process(id) == 0 && await_process(id) == status);
    cleanup_process(id);
    assert(kill_process(id) == -1);
  }
  alarm(0);
}

// Releasing a running process ends its whole tree, waits for its monitor and
// only then frees the record: no event arrives after the release, nothing the
// shell started survives it, and the handle is dead [BUILTIN-PROCESS-RELEASE].
static void test_release_while_running_ends_the_tree(void) {
  capture_reset();
  alarm(KILL_STALL_BUDGET_SECONDS);
  int64_t id = spawn_process_with_handler("sleep 60 & echo $!; wait; echo late", capture_handler);
  assert(id > 0);
  pid_t sleeper = await_printed_pid();
  struct timespec started;
  assert(clock_gettime(CLOCK_MONOTONIC, &started) == 0);
  cleanup_process(id);
  assert(elapsed_ms(&started) < KILL_WITHIN_MS);
  assert_gone(sleeper);
  alarm(0);
  pthread_mutex_lock(&g_capture.mutex);
  int events = g_capture.exit_events;
  assert(events == 1 && g_capture.exit_code == -9 && !strstr(g_capture.out, "late"));
  pthread_mutex_unlock(&g_capture.mutex);
  sleep_ms(200);
  assert(g_capture.exit_events == events && "no event after the release");
  assert(kill_process(id) == -1 && await_process(id) == OSP_NO_STATUS);
  cleanup_process(id);
}

// A shell that leaves a sleeper running and exits takes it down: a spawned
// tree never outlives its shell [BUILTIN-PROCESS-ORPHANS].
static void test_shell_exit_ends_its_leftovers(void) {
  capture_reset();
  int64_t id = spawn_process_with_handler("sleep 60 >/dev/null 2>&1 & echo $!", capture_handler);
  assert(id > 0);
  pid_t sleeper = await_printed_pid();
  assert(await_process(id) == 0);
  assert_gone(sleeper);
  cleanup_process(id);
}

static void *await_in_thread(void *arg) {
  int64_t *slot = arg;
  slot[1] = await_process(slot[0]);
  return NULL;
}

// Many threads awaiting one process, then awaiting it again, each get its
// status: the monitor is joined exactly once. A release racing the awaits
// either lets them finish first or makes them refuse the dead handle.
static void test_awaits_join_the_monitor_once(void) {
  enum { AWAITERS = 6 };
  for (int round = 0; round < 2; round++) {
    int64_t id = spawn_process_with_handler("sleep 0.1; exit 7", capture_handler);
    assert(id > 0);
    pthread_t threads[AWAITERS];
    int64_t slots[AWAITERS][2];
    for (int t = 0; t < AWAITERS; t++) {
      slots[t][0] = id;
      assert(pthread_create(&threads[t], NULL, await_in_thread, slots[t]) == 0);
    }
    if (round == 1)
      cleanup_process(id);
    for (int t = 0; t < AWAITERS; t++) {
      assert(pthread_join(threads[t], NULL) == 0);
      assert(slots[t][1] == 7 || (round == 1 && (slots[t][1] == -9 || slots[t][1] == -1)));
    }
    assert(await_process(id) == (round == 0 ? 7 : OSP_NO_STATUS));
    cleanup_process(id);
    cleanup_process(id);
  }
}

void run_process_kill_tests(void) {
  test_release_while_running_ends_the_tree();
  test_awaits_join_the_monitor_once();
  test_shell_exit_ends_its_leftovers();
  test_kill_ends_a_grandchild_inside_the_timeout();
  test_signal_and_exit_codes_never_collide();
  test_kill_after_natural_exit_keeps_the_status();
  test_kill_refuses_unknown_handles();
  test_kill_races_spawn_and_exit();
}
