// Every failure path of the process runtime [BUILTIN-PROCESS-FAILURE]
// (docs/specs/runtime/0012-Built-InFunctions.md). Separate from the behavioural half
// only because the interposers below replace malloc, fork, pthread_create and
// pthread_mutex_init for the WHOLE binary, and may be defined in one object.
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

#include "effects_runtime.h"
#include "io_error.h"
#include "test_alloc.h"
#include "test_spawn_seam.h"
#include "test_system_shared.h"

extern int64_t spawn_process_with_handler(const char *command,
                                          void (*handler)(int64_t, int64_t,
                                                          char *));
extern int64_t await_process(int64_t process_id);
extern void cleanup_process(int64_t process_id);
extern int64_t osprey_run_argv(const char *program, void *args, const char *cwd);
extern int64_t osprey_run_status(int64_t handle);
extern int64_t osprey_run_free(int64_t handle);

// system_runtime.c caps concurrently tracked processes at MAX_PROCESSES. The
// probes below bound themselves well past that cap rather than guessing it.
#define MAX_PROCESSES_PROBE_LIMIT 4000

// The lowest descriptor the process could allocate right now. `dup` hands back
// exactly that, so returning it also proves the table is unchanged afterwards.
static int lowest_free_descriptor(void) {
  int probe_fd = dup(STDIN_FILENO);
  assert(probe_fd >= 0);
  assert(close(probe_fd) == 0);
  return probe_fd;
}

// The handle number the NEXT spawn will use. Handle numbers only ever
// increase, so one successful spawn reveals it -- and this is the only honest
// way to ask whether a FAILED spawn left a table slot occupied. Awaiting the
// failure CODE proves nothing: -5 is not a handle, and await_process rejects
// it on the range check without ever looking at the table.
static int64_t next_handle_number(void) {
  int64_t probe = spawn_process_with_handler("true", capture_handler);
  assert(probe > 0);
  assert(await_process(probe) == 0);
  cleanup_process(probe);
  return probe + 1;
}

// A spawn that parks instead of returning is not a slow test, it is a
// deadlocked one -- the runtime holds process_mutex across its teardown, so
// nothing else will ever run either. SIGALRM's default disposition ends the
// process, which turns an infinite hang into a reported death.
enum { SPAWN_STALL_BUDGET_SECONDS = 15, COMMAND_MAX = 256 };

// Somewhere writable for the marker files the adversaries below hand back.
static const char *scratch_directory(void) {
  const char *dir = getenv("TMPDIR");
  return (dir == NULL || dir[0] == '\0') ? "/tmp" : dir;
}

// Leave `spare` descriptors available for the duration of `probe`, capping
// RLIMIT_NOFILE so every allocation past them fails with EMFILE and nothing
// already open changes. This is the only portable way to reach the
// out-of-descriptors branches: no argument can provoke them, and they are the
// ones that run when a long-lived program finally exhausts its table.
void with_descriptor_budget(int spare, void (*probe)(void)) {
  int probe_fd = lowest_free_descriptor();

  struct rlimit saved;
  assert(getrlimit(RLIMIT_NOFILE, &saved) == 0);
  struct rlimit tight = saved;
  tight.rlim_cur = (rlim_t)(probe_fd + spare);
  assert(setrlimit(RLIMIT_NOFILE, &tight) == 0);

  probe();

  assert(setrlimit(RLIMIT_NOFILE, &saved) == 0);
}

// A failed spawn spends a handle number but never a slot, so failing far more
// often than the table has slots never exhausts it [BUILTIN-PROCESS-RECYCLE].
// Before slots were recycled, `next_process_id` reaching MAX_PROCESSES ended
// spawning for the rest of the process even with every slot free.
static void probe_spawn_failures_never_exhaust_the_table(void) {
  for (int attempt = 0; attempt < MAX_PROCESSES_PROBE_LIMIT; attempt++) {
    assert(spawn_process_with_handler("true", capture_handler) == -4 &&
           "pipe() denied is -4 on every attempt, never a spent handle space");
  }
  // Failure ordering: the argument check runs before the descriptor work.
  assert(spawn_process_with_handler(NULL, capture_handler) == -1 &&
         "a missing command is rejected before the capacity check");
  assert(spawn_process_with_handler("true", NULL) == -1 &&
         "and so is a missing callback");
}

// Spawn without releasing until the table is full, bounded by the probe limit.
static int fill_process_table(int64_t *held) {
  int count = 0;
  while (count < MAX_PROCESSES_PROBE_LIMIT) {
    int64_t id = spawn_process_with_handler("true", capture_handler);
    if (id == -2)
      return count;
    assert(id > 0 && "a free slot always spawns");
    assert(await_process(id) == 0);
    held[count++] = id;
  }
  assert(0 && "the table never filled: MAX_PROCESSES is not enforced");
  return count;
}

// -2 means every slot holds a record that was never released; releasing one
// frees exactly one slot for a later, larger handle, and the released handle
// stays dead [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-FAILURE].
static void test_full_table_reports_capacity_then_recovers(void) {
  static int64_t held[MAX_PROCESSES_PROBE_LIMIT];
  int count = fill_process_table(held);
  assert(count > 1 && "a whole table of live records fits");
  assert(spawn_process_with_handler("true", capture_handler) == -2 &&
         "a full table stays full");
  int64_t released = held[0];
  cleanup_process(released);
  int64_t reused = spawn_process_with_handler("true", capture_handler);
  assert(reused > held[count - 1] && "handle numbers only increase");
  assert(await_process(reused) == 0 && await_process(released) == OSP_NO_STATUS);
  assert(spawn_process_with_handler("true", capture_handler) == -2 &&
         "one release frees exactly one slot");
  cleanup_process(reused);
  for (int index = 1; index < count; index++)
    cleanup_process(held[index]);
  int64_t after = spawn_process_with_handler("true", capture_handler);
  assert(after > reused && await_process(after) == 0);
  cleanup_process(after);
}

// Two descriptors is exactly enough for stdout's pipe and one short for
// stderr's.
#define ONE_PIPE_WORTH_OF_DESCRIPTORS 2

static void probe_spawn_gets_only_one_pipe(void) {
  assert(spawn_process_with_handler("true", capture_handler) == -4 &&
         "a spawn that cannot open both pipes reports -4");
  assert(spawn_process_with_handler("true", capture_handler) == -4 &&
         "and it stays -4: the first attempt returned what it took");
}

// A spawn that opens the first pipe and fails on the second must give BOTH
// descriptors back. Folding the two pipe() calls into one short-circuiting
// condition leaks the pair that succeeded, and a long-lived program that keeps
// spawning under descriptor pressure then runs its table down to nothing while
// every call politely reports -4. Implements [BUILTIN-PROCESS-FAILURE].
static void test_partial_pipe_failure_returns_its_descriptors(void) {
  int before = lowest_free_descriptor();
  with_descriptor_budget(ONE_PIPE_WORTH_OF_DESCRIPTORS,
                         probe_spawn_gets_only_one_pipe);
  int after = lowest_free_descriptor();
  assert(after == before &&
         "a failed spawn must return every descriptor it took");
}

// stdout's and stderr's pipes plus the pipe the child reports a failed exec
// on, which stays open until the child is guarded.
#define THREE_PIPES_WORTH_OF_DESCRIPTORS 6

// Both pipes and the exec report open, the child forked, and no descriptor
// left for the watchdog's socket: nothing would end that child with this process, so the spawn ends it
// and fails rather than leave an orphan-to-be [BUILTIN-PROCESS-ORPHANS].
static void probe_spawn_without_a_watchdog(void) {
  assert(spawn_process_with_handler("sleep 30", capture_handler) == -6 &&
         "a child the watchdog cannot guard is refused");
  const char *reason = osp_io_error();
  assert(reason && strstr(reason, "the child watchdog") && "the Error names the watchdog");
  int status = 0;
  assert(waitpid(-1, &status, WNOHANG) == -1 && errno == ECHILD &&
         "the unguarded child was ended and collected before returning");
}

// Runs before any spawn has started the watchdog (so no probe spawn here).
// Once descriptors return, the next spawn starts it and succeeds one handle
// number past the refusal, whose slot stayed empty.
static void test_unguarded_child_is_ended(void) {
  int before = lowest_free_descriptor();
  with_descriptor_budget(THREE_PIPES_WORTH_OF_DESCRIPTORS, probe_spawn_without_a_watchdog);
  assert(lowest_free_descriptor() == before && "the refusal returns every descriptor");
  int64_t guarded = spawn_process_with_handler("true", capture_handler);
  assert(guarded > 1 && await_process(guarded) == 0);
  assert(await_process(guarded - 1) == OSP_NO_STATUS && "the refused handle's slot stayed empty");
  cleanup_process(guarded);
}

// The -6 arm is the only teardown that has already opened BOTH pipes, so it
// has the most to give back. `test_fork.h` denies fork in THIS process, which
// is the only way the descriptor inventory below means anything: a forked
// child's table is a different table and stays intact however much that child
// leaks. Implements [BUILTIN-PROCESS-FAILURE].
static void test_fork_failure_releases_everything_it_took(void) {
  int before = lowest_free_descriptor();
  int64_t attempted = next_handle_number();

  osp_fork_deny();
  assert(spawn_process_with_handler("true", capture_handler) == -6 &&
         "a spawn whose fork fails reports -6");
  assert(spawn_process_with_handler("true", capture_handler) == -6 &&
         "and keeps reporting it rather than latching a broken state");
  assert(lowest_free_descriptor() == before &&
         "both pipes come back in the same process that opened them");
  osp_fork_allow();

  // Removing the injected failure must leave a runtime that still works: the
  // refusals cost handle numbers and nothing else.
  int64_t recovered = spawn_process_with_handler("true", capture_handler);
  assert(recovered == attempted + 2 &&
         "a spawn after the failure is removed succeeds, two handles on");
  assert(await_process(recovered) == 0);
  cleanup_process(recovered);
  assert(lowest_free_descriptor() == before &&
         "and the recovered spawn returns its descriptors too");
  assert(await_process(recovered) == OSP_NO_STATUS &&
         "the table slot it used is free again, not permanently occupied");
  assert(await_process(attempted) == OSP_NO_STATUS &&
         "and neither refusal left a record behind in the slot it skipped");
}

// A record the runtime cannot allocate, and a command string it cannot copy,
// are the same failure: -3, nothing kept, and no half-built record left in the
// table. The copy is the one that used to go unchecked, leaving `command` NULL
// on a record the monitor thread and every diagnostic then read.
// Implements [BUILTIN-PROCESS-FAILURE].
static void test_record_allocation_failures_are_reported(void) {
  long live_before = osp_alloc_live();

  osp_alloc_fail_next(); // the record itself
  assert(spawn_process_with_handler("true", capture_handler) == -3 &&
         "a record that cannot be allocated reports -3");
  assert(osp_alloc_live() == live_before && "and keeps nothing");

  osp_alloc_fail_after(1); // the record, then the command copy
  assert(spawn_process_with_handler("true", capture_handler) == -3 &&
         "a command that cannot be copied reports -3 as well");
  osp_alloc_fail_off();
  assert(osp_alloc_live() == live_before &&
         "and frees the record it had already taken");

  int64_t recovered = spawn_process_with_handler("true", capture_handler);
  assert(recovered > 0 && "the runtime still spawns once memory comes back");
  assert(await_process(recovered) == 0);
  cleanup_process(recovered);
}

enum { PROBE_OPERATION = 7 };
static void *g_answering; // the handler the last callback found

static void looking_handler(int64_t process_id, int64_t event_type, char *data) {
  (void)process_id;
  (void)event_type;
  (void)data;
  g_answering = __osprey_handler_lookup_in(PROBE_OPERATION, 0);
}

// The callback finds the handlers that were installed at the spawn, after they
// are gone from the thread that spawned. A spawn with no memory for them is
// refused, never run without them. Implements [BUILTIN-PROCESS-EFFECTS].
static void test_callback_keeps_the_spawners_handlers(void) {
  static int answer;
  assert(__osprey_handler_push_scoped(PROBE_OPERATION, &answer, NULL, 0) == 0);
  long live_before = osp_alloc_live();

  osp_alloc_fail_after(1); // the record, then the handlers
  assert(spawn_process_with_handler("true", looking_handler) == -3 &&
         "handlers that cannot be copied refuse the spawn");
  osp_alloc_fail_off();
  assert(osp_alloc_live() == live_before && "and the refusal keeps nothing");

  int64_t spawned = spawn_process_with_handler("sleep 0.1", looking_handler);
  assert(__osprey_handler_pop() == 0);
  assert(spawned > 0 && await_process(spawned) == 0);
  assert(g_answering == &answer && "the callback finds the handler of its spawn");
  assert(__osprey_handler_lookup_in(PROBE_OPERATION, 0) == NULL &&
         "and this thread has none left");
  cleanup_process(spawned);

  spawned = spawn_process_with_handler("true", looking_handler);
  assert(spawned > 0 && await_process(spawned) == 0);
  assert(g_answering == NULL && "a spawn under no handler gives the callback none");
  cleanup_process(spawned);
}

// The record's own mutex failing to initialise is the one teardown that must
// NOT destroy it: destroying a mutex that was never initialised is undefined,
// and the record is freed on its own. Implements [BUILTIN-PROCESS-FAILURE].
static void test_mutex_initialisation_failure_is_reported(void) {
  long live_before = osp_alloc_live();
  int64_t attempted = next_handle_number();

  osp_mutex_init_deny();
  assert(spawn_process_with_handler("true", capture_handler) == -3 &&
         "a record whose mutex cannot be initialised reports -3");
  osp_mutex_init_allow();

  assert(osp_alloc_live() == live_before && "and the record is freed");
  assert(await_process(attempted) == OSP_NO_STATUS &&
         "the slot it would have used is empty");
  assert(next_handle_number() == attempted + 2 &&
         "exactly one handle number was consumed by the refusal");
}

// The -5 arm is the only teardown holding a real child process: without a
// monitor nothing will ever reap it, so ending it there is part of the
// contract, not tidiness. Implements [BUILTIN-PROCESS-FAILURE].
static void test_thread_failure_reaps_the_child_it_started(void) {
  int before = lowest_free_descriptor();
  int64_t attempted = next_handle_number();

  // The adversary: a child that IGNORES SIGTERM and then says so. A teardown
  // that asks politely and waits without a bound parks here forever, still
  // holding process_mutex, and takes every later spawn in this program with
  // it. The seam waits for the marker before refusing the thread, so the
  // teardown's signal is guaranteed to arrive AFTER the trap is installed --
  // otherwise it lands on a child still in the pre-exec code, where the
  // default disposition kills it and the adversary proves nothing. The alarm
  // turns the hang this is hunting into a death the harness reports.
  char marker[COMMAND_MAX];
  char adversary[COMMAND_MAX];
  int n = snprintf(marker, sizeof(marker), "%s/osprey-term-ignorer-%ld",
                   scratch_directory(), (long)getpid());
  assert(n > 0 && (size_t)n < sizeof(marker));
  (void)unlink(marker);
  n = snprintf(adversary, sizeof(adversary),
               "trap '' TERM; : > %s; sleep 30", marker);
  assert(n > 0 && (size_t)n < sizeof(adversary));

  alarm(SPAWN_STALL_BUDGET_SECONDS);
  osp_thread_deny_when_ready(marker);
  int64_t refused = spawn_process_with_handler(adversary, capture_handler);
  osp_thread_allow();
  assert(alarm(0) > 0 && "the refusal must return well inside its budget");
  assert(refused == -5 && "a spawn whose monitor cannot start reports -5");
  assert(access(marker, F_OK) == 0 &&
         "the adversary really did reach its trap before it was ended");
  assert(unlink(marker) == 0);

  assert(lowest_free_descriptor() == before &&
         "both pipes come back from the -5 path too");
  assert(await_process(attempted) == OSP_NO_STATUS &&
         "the slot it would have used is empty, not a freed record");
  // Nothing left to reap. A child kept alive here would outlive the program it
  // was spawned for, still holding the pipes it was given.
  int status = 0;
  assert(waitpid(-1, &status, WNOHANG) == -1 && errno == ECHILD &&
         "the unmonitorable child was killed and collected before returning");

  int64_t recovered = spawn_process_with_handler("true", capture_handler);
  assert(recovered == attempted + 1 &&
         "the runtime spawns again, one handle number past the refusal");
  assert(await_process(recovered) == 0);
  cleanup_process(recovered);
  assert(lowest_free_descriptor() == before);
}

static int unknown_exit_events;

static void capture_unknown_exit(int64_t process_id, int64_t event_type, char *data) {
  assert(process_id > 0);
  if (event_type == 3) {
    assert(strcmp(data, "unknown") == 0 && "an unavailable child status is no number");
    unknown_exit_events++;
  }
}

static void test_auto_reaped_child_reports_unknown_exit(void) {
  struct sigaction ignored = {.sa_handler = SIG_IGN}, previous;
  assert(sigemptyset(&ignored.sa_mask) == 0);
  assert(sigaction(SIGCHLD, &ignored, &previous) == 0);
  unknown_exit_events = 0;
  alarm(SPAWN_STALL_BUDGET_SECONDS);
  int64_t process_id = spawn_process_with_handler("true", capture_unknown_exit);
  assert(process_id > 0);
  assert(await_process(process_id) == OSP_NO_STATUS && "an auto-reaped child must not hang");
  assert(strstr(osp_io_error(), "how it ended is lost") && "nor pass for one that a signal ended");
  alarm(0);
  cleanup_process(process_id);
  assert(unknown_exit_events == 1 && "unknown status emits exactly one exit event");
  assert(sigaction(SIGCHLD, &previous, NULL) == 0);
}

// `runArgv` cannot learn how a child ended that the host has reaped already, so it says so. A handle for it would have to
// answer -1 for the status, which is what a dead handle answers.
static void test_auto_reaped_run_is_refused(void) {
  struct sigaction ignored = {.sa_handler = SIG_IGN}, previous;
  assert(sigemptyset(&ignored.sa_mask) == 0);
  assert(sigaction(SIGCHLD, &ignored, &previous) == 0);
  int before = lowest_free_descriptor();
  alarm(SPAWN_STALL_BUDGET_SECONDS);
  assert(osprey_run_argv("true", NULL, "") == -1 && "a run whose exit status is lost has no handle");
  assert(strstr(osp_io_error(), strerror(ECHILD)) != NULL && "the reason names the lost child");
  assert(osprey_run_argv("/no/such/program", NULL, "") == -1 && "a program that is not there stays that reason");
  assert(strstr(osp_io_error(), strerror(ENOENT)) != NULL);
  alarm(0);
  assert(lowest_free_descriptor() == before && "a refused run gives its descriptors back");
  assert(sigaction(SIGCHLD, &previous, NULL) == 0);
  int64_t handle = osprey_run_argv("true", NULL, "");
  assert(handle >= 0 && osprey_run_status(handle) == 0 && osprey_run_free(handle) == 0);
}

// When stdio (0, 1, 2) is closed, runArgv's pipes release fds 1 and 3 before
// the watchdog starts, so socketpair hands back pair[1] == 3 with FD_CLOEXEC.
// On macOS, posix_spawn_file_actions_adddup2(3, 3) leaves FD_CLOEXEC set and
// the watchdog fails with EBADF unless guard_spawn moves fd 3 first.
static void test_watchdog_starts_with_stdio_closed(void) {
  pid_t child = fork();
  assert(child >= 0);
  if (child == 0) {
    close(STDIN_FILENO);
    close(STDOUT_FILENO);
    close(STDERR_FILENO);
    close(3);
    int64_t h = osprey_run_argv("true", NULL, "");
    int ok = h >= 0 && osprey_run_status(h) == 0 && osprey_run_free(h) == 0;
    _exit(ok ? 0 : 1);
  }
  int status = 0;
  while (waitpid(child, &status, 0) < 0 && errno == EINTR) {
  }
  assert(WIFEXITED(status) && WEXITSTATUS(status) == 0 &&
         "runArgv must succeed when stdio is closed and the watchdog socket lands on fd 3");
}

void run_spawn_failure_tests(void) {
  test_watchdog_starts_with_stdio_closed();
  test_unguarded_child_is_ended();
  test_auto_reaped_child_reports_unknown_exit();
  test_auto_reaped_run_is_refused();
  test_record_allocation_failures_are_reported();
  test_callback_keeps_the_spawners_handlers();
  test_mutex_initialisation_failure_is_reported();
  test_thread_failure_reaps_the_child_it_started();
  test_partial_pipe_failure_returns_its_descriptors();
  test_fork_failure_releases_everything_it_took();
}

void run_descriptor_exhaustion_tests(void) {
  with_descriptor_budget(0, probe_spawn_failures_never_exhaust_the_table);
  test_full_table_reports_capacity_then_recovers();
}
