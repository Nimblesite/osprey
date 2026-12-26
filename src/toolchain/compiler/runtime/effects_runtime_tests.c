// Assertion-driven tests for effects_runtime.c and effects_coro.c — the dynamic
// handler stack and the thread-based effect continuations behind
// `handle ... in` and `resume` ([EFFECTS-FIBER-PERFORM], [EFFECTS-RESUME],
// [EFFECTS-OPERATION-MAILBOX], docs/specs/language/0009-BooleanOperations.md). Linked with
// profiler_runtime.c/profiler_sampler.c (the coro thread registers itself) and
// with memory_arc.c — the one backend whose retain/release are real, so the
// mailbox's ownership of managed operands is observable — by the Makefile's
// _test_c_runtime. POSIX-only harness (fork/waitpid) for the multi-shot
// rejection, which by contract exits the process.
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include "effects_runtime.h"
#include "memory_hooks.h"
#include "test_death.h"

size_t osp_arc_live_objects(void);

void *__osprey_handler_lookup(int operation_id);
void *__osprey_handler_lookup_env(int operation_id);
void *__osprey_coro_new(void *env);
void __osprey_coro_start(void *coro, int64_t (*body)(void *), void *body_env,
                         HandlerSnapshot *snapshot);
int64_t __osprey_coro_suspend(void *coro, int64_t op_id, const int64_t *args,
                              const uint8_t *kinds, int64_t arg_count);
int64_t __osprey_coro_resume(void *coro, int64_t value);
int64_t __osprey_coro_done(void *coro);
void *__osprey_coro_take_args(void *coro);
int64_t __osprey_coro_mail_op(void *mail);
int64_t __osprey_coro_mail_arg(void *mail, int64_t index);
void __osprey_coro_mail_free(void *mail);
int64_t __osprey_coro_result(void *coro);
void __osprey_coro_abort(void *coro);
void __osprey_coro_free(void *coro);

static long g_checks = 0;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

#define MAX_DEPTH (1 << 20) // mirrors MAX_HANDLER_STACK_DEPTH

// Operation ids as codegen would intern them: one per (effect, operation).
enum {
  OP_STATE_GET,
  OP_STATE_PUT,
  OP_LOG_WRITE,
  OP_LOG_GET,
  OP_ARM_LOCAL,
  OP_MISSING,
  OP_A,
  OP_B,
  OP_C,
  OP_DEEP,
  OP_RE,
  OP_XFER,
  OP_LAST_VALID = OSP_MAX_OPERATION_IDS - 1,
  OP_OUT_OF_RANGE = OSP_MAX_OPERATION_IDS
};

static void fn_a(void) {}
static void fn_b(void) {}
static int env_a, env_b;

#include "effects_scope_tests.h"
#include "effects_finally_tests.h"

// Every handler test pushes at the CURRENT depth and expects it to land.
static void push_ok(int op, void (*fn)(void), void *env) {
  CHECK(__osprey_handler_push_scoped(op, (void *)fn, env, __osprey_handler_depth()) == 0);
}

// The top of `op`'s evidence is exactly (fn, env): the fnptr and its env
// always come back from the SAME entry.
static void check_top(int op, void (*fn)(void), void *env) {
  CHECK(__osprey_handler_lookup(op) == (void *)fn);
  CHECK(__osprey_handler_lookup_env(op) == env);
}

// Push/lookup/pop with exact depths; the INNERMOST matching handler wins and
// its fnptr and env always come from the SAME entry.
static void t_stack_shadowing(void) {
  CHECK(__osprey_handler_depth() == 0);
  CHECK(__osprey_handler_lookup(OP_STATE_GET) == NULL);
  push_ok(OP_STATE_GET, fn_a, &env_a);
  CHECK(__osprey_handler_depth() == 1);
  check_top(OP_STATE_GET, fn_a, &env_a);
  CHECK(__osprey_handler_lookup(OP_STATE_PUT) == NULL); // op must match too
  CHECK(__osprey_handler_lookup(OP_LOG_GET) == NULL);
  push_ok(OP_STATE_GET, fn_b, &env_b);
  check_top(OP_STATE_GET, fn_b, &env_b);
  CHECK(__osprey_handler_depth() == 2);
  CHECK(__osprey_handler_pop() == 0);
  check_top(OP_STATE_GET, fn_a, &env_a);
  CHECK(__osprey_handler_pop() == 0);
  CHECK(__osprey_handler_depth() == 0);
  CHECK(__osprey_handler_pop() == -1); // underflow is rejected, not UB
  CHECK(__osprey_handler_depth() == 0);
}

// Lookup is by operation id, not by stack position: an entry hides only the
// entries of ITS operation, and popping it uncovers exactly the one it hid,
// however the two operations interleave on the stack.
static void t_evidence_shadows_by_operation(void) {
  push_ok(OP_A, fn_a, &env_a);
  push_ok(OP_B, fn_b, &env_b);
  push_ok(OP_A, fn_b, NULL);
  check_top(OP_A, fn_b, NULL);
  CHECK(__osprey_handler_lookup(OP_B) == (void *)fn_b);
  CHECK(__osprey_handler_pop() == 0);
  check_top(OP_A, fn_a, &env_a);
  CHECK(__osprey_handler_lookup(OP_B) == (void *)fn_b);
  CHECK(__osprey_handler_pop() == 0 && __osprey_handler_pop() == 0);
  CHECK(__osprey_handler_lookup(OP_A) == NULL && __osprey_handler_lookup(OP_B) == NULL);
}

// The id space is bounded: the last id in range works like any other, and an
// id past the bound is rejected by push and misses on lookup instead of
// indexing off the end of the evidence table.
static void t_operation_id_bound(void) {
  push_ok(OP_LAST_VALID, fn_a, NULL);
  CHECK(__osprey_handler_lookup(OP_LAST_VALID) == (void *)fn_a);
  CHECK(__osprey_handler_push_scoped(OP_OUT_OF_RANGE, (void *)fn_a, NULL, __osprey_handler_depth()) == -1);
  CHECK(__osprey_handler_push_scoped(-1, (void *)fn_a, NULL, __osprey_handler_depth()) == -1);
  CHECK(__osprey_handler_depth() == 1);
  CHECK(__osprey_handler_lookup(OP_OUT_OF_RANGE) == NULL);
  CHECK(__osprey_handler_lookup_env(-1) == NULL);
  CHECK(__osprey_handler_pop() == 0);
}

// The stack grows to exactly MAX_DEPTH entries; the next push reports -1 and
// leaves the depth unchanged. A refused push still owns its pop: while it is
// outstanding every push is refused, its pop consumes the refusal without
// unlinking a live entry, and then every entry pops back off cleanly.
static void t_overflow_exact(void) {
  for (int i = 0; i < MAX_DEPTH; i++) {
    push_ok(OP_DEEP, fn_a, NULL);
  }
  CHECK(__osprey_handler_depth() == MAX_DEPTH);
  CHECK(__osprey_handler_push_scoped(OP_DEEP, (void *)fn_a, NULL, __osprey_handler_depth()) == -1);
  CHECK(__osprey_handler_depth() == MAX_DEPTH);
  CHECK(__osprey_handler_push_scoped(OP_DEEP, (void *)fn_a, NULL, __osprey_handler_depth()) == -1);
  CHECK(__osprey_handler_pop() == 0);
  CHECK(__osprey_handler_depth() == MAX_DEPTH);
  CHECK(__osprey_handler_pop() == 0);
  CHECK(__osprey_handler_depth() == MAX_DEPTH);
  for (int i = 0; i < MAX_DEPTH; i++) {
    CHECK(__osprey_handler_pop() == 0);
  }
  CHECK(__osprey_handler_depth() == 0);
}

// Snapshot freezes the stack; restore replaces the CURRENT stack with the
// frozen one (entries pushed after the snapshot disappear).
static void t_snapshot_restore(void) {
  push_ok(OP_A, fn_a, &env_a);
  push_ok(OP_B, fn_b, &env_b);
  void *snap = __osprey_handler_snapshot();
  CHECK(snap != NULL);
  push_ok(OP_C, fn_a, NULL);
  CHECK(__osprey_handler_depth() == 3);
  __osprey_handler_restore(snap); // installs snap with its references
  CHECK(__osprey_handler_depth() == 2);
  CHECK(__osprey_handler_lookup(OP_C) == NULL);
  CHECK(__osprey_handler_lookup(OP_B) == (void *)fn_b);
  CHECK(__osprey_handler_lookup_env(OP_A) == &env_a);
  CHECK(__osprey_handler_pop() == 0 && __osprey_handler_pop() == 0);
  __osprey_handler_restore(NULL); // tolerated
}

// [MEM-FIBER-ISOLATION] A copied handler environment can outlive the
// activation that originally owned it.
static void t_snapshot_keeps_environment_alive(void) {
  size_t before = osp_arc_live_objects();
  for (int installed = 0; installed < 2; installed++) {
    void *env = osp_alloc_tagged(16, OSP_MEM_RAW);
    push_ok(OP_A, fn_a, env);
    push_ok(OP_B, fn_b, env);
    HandlerSnapshot *snapshot = __osprey_handler_snapshot();
    CHECK(__osprey_handler_pop() == 0 && __osprey_handler_pop() == 0);
    osp_release(env);
    CHECK(osp_arc_live_objects() == before + 1);
    if (installed) {
      __osprey_handler_restore(snapshot);
      CHECK(__osprey_handler_lookup_env(OP_B) == env);
      CHECK(__osprey_handler_pop() == 0 && __osprey_handler_pop() == 0);
      __osprey_handler_stack_cleanup();
    } else {
      __osprey_handler_snapshot_free(snapshot);
    }
    CHECK(osp_arc_live_objects() == before);
  }
}

// After cleanup the thread's stack re-initializes lazily and works again.
static void t_cleanup_reinit(void) {
  __osprey_handler_stack_cleanup();
  CHECK(__osprey_handler_depth() == 0);
  push_ok(OP_RE, fn_a, NULL);
  CHECK(__osprey_handler_lookup(OP_RE) == (void *)fn_a);
  CHECK(__osprey_handler_pop() == 0);
}

// --- continuations -----------------------------------------------------------

typedef struct {
  void *coro;
  int64_t base;
} CoroEnv;

#define OP_FIRST 11
#define OP_SECOND 22
#define RESUME_FIRST 5
#define RESUME_SECOND 7
#define CORO_BASE 100

// Twenty scalars — well past the sixteen a fixed-width mailbox could hold, and
// the exact shape that used to arrive as zeros with no diagnostic (#182).
#define WIDE_ARITY 20
#define SLOT_VALUE(i) ((int64_t)(10 * ((i) + 1)))

// Performs twice, then finishes with a value derived from both resumes — so
// the final result proves each resume value reached the body exactly once.
static int64_t body_two_performs(void *raw) {
  CoroEnv *e = raw;
  int64_t args[WIDE_ARITY];
  uint8_t kinds[WIDE_ARITY];
  for (int i = 0; i < WIDE_ARITY; i++) {
    args[i] = SLOT_VALUE(i);
    kinds[i] = OSP_OP_ARG_SCALAR;
  }
  int64_t r1 =
      __osprey_coro_suspend(e->coro, OP_FIRST, args, kinds, WIDE_ARITY);
  int64_t r2 = __osprey_coro_suspend(e->coro, OP_SECOND, NULL, NULL, 0);
  return e->base + r1 * r2;
}

// Taking a mailbox TRANSFERS it, so its operation id is pinned while ours.
static void *take_mail(void *coro, int64_t op) {
  void *mail = __osprey_coro_take_args(coro);
  CHECK(__osprey_coro_mail_op(mail) == op);
  return mail;
}

static void t_coro_ping_pong(void) {
  CoroEnv env = {.coro = __osprey_coro_new(NULL), .base = CORO_BASE};
  CHECK(env.coro != NULL);
  __osprey_coro_start(env.coro, body_two_performs, &env, NULL);
  CHECK(__osprey_coro_done(env.coro) == 0);

  void *mail = take_mail(env.coro, OP_FIRST);
  for (int i = 0; i < WIDE_ARITY; i++) {
    CHECK(__osprey_coro_mail_arg(mail, i) == SLOT_VALUE(i));
  }
  __osprey_coro_mail_free(mail);
  // Taking transfers the mailbox: a second dispatcher must not see it again.
  CHECK(__osprey_coro_take_args(env.coro) == NULL);

  CHECK(__osprey_coro_resume(env.coro, RESUME_FIRST) == 0); // re-suspended
  CHECK(__osprey_coro_done(env.coro) == 0);
  void *empty = take_mail(env.coro, OP_SECOND); // zero-arg perform
  __osprey_coro_mail_free(empty);

  int64_t want = CORO_BASE + RESUME_FIRST * RESUME_SECOND;
  CHECK(__osprey_coro_resume(env.coro, RESUME_SECOND) == want);
  CHECK(__osprey_coro_done(env.coro) == 1);
  CHECK(__osprey_coro_result(env.coro) == want);
  __osprey_coro_free(env.coro);
}

static void *g_managed_operand;

// Performs once, handing the mailbox a +1 on a managed operand exactly as a
// compiled `perform` does.
static int64_t body_managed_operand(void *raw) {
  CoroEnv *e = raw;
  int64_t args[1] = {(int64_t)(uintptr_t)g_managed_operand};
  uint8_t kinds[1] = {OSP_OP_ARG_MANAGED};
  osp_retain(g_managed_operand);
  return e->base + __osprey_coro_suspend(e->coro, OP_FIRST, args, kinds, 1);
}

// A managed slot is a reference the mailbox OWNS: retiring it drops exactly
// that reference — no more, no less. Dropping none is how every managed operand
// of a resumable operation used to survive to process exit (#185); dropping two
// would free an operand a handler arm still holds.
static void t_mailbox_owns_managed_slots(void) {
  size_t before = osp_arc_live_objects();
  g_managed_operand = osp_alloc_tagged(16, OSP_MEM_RAW);
  CHECK(osp_arc_live_objects() == before + 1);

  CoroEnv env = {.coro = __osprey_coro_new(NULL), .base = CORO_BASE};
  __osprey_coro_start(env.coro, body_managed_operand, &env, NULL);

  void *mail = __osprey_coro_take_args(env.coro);
  CHECK(__osprey_coro_mail_arg(mail, 0) ==
        (int64_t)(uintptr_t)g_managed_operand);
  __osprey_coro_mail_free(mail);
  // The mailbox's reference is gone and this test's is not: still live.
  CHECK(osp_arc_live_objects() == before + 1);

  CHECK(__osprey_coro_resume(env.coro, RESUME_FIRST) ==
        CORO_BASE + RESUME_FIRST);
  __osprey_coro_free(env.coro);

  // ...and this test held the last one, so releasing it reclaims the object.
  osp_release(g_managed_operand);
  CHECK(osp_arc_live_objects() == before);
}

// The snapshot passed to start is restored ON the continuation's thread: the
// body observes the parent's handlers. Cross-thread handler propagation is
// what makes `perform` inside a handled fiber resolve at all.
static int64_t body_sees_handlers(void *raw) {
  (void)raw;
  int see = __osprey_handler_lookup(OP_XFER) == (void *)fn_b;
  int depth_one = __osprey_handler_depth() == 1;
  __osprey_handler_stack_cleanup(); // this thread's copy dies with it
  return see && depth_one ? 1 : 0;
}

static void t_coro_snapshot_transfer(void) {
  push_ok(OP_XFER, fn_b, NULL);
  void *coro = __osprey_coro_new(NULL);
  __osprey_coro_start(coro, body_sees_handlers, NULL, __osprey_handler_snapshot());
  CHECK(__osprey_coro_done(coro) == 1);   // never performed: ran straight through
  CHECK(__osprey_coro_result(coro) == 1); // ...and saw the parent's handler
  __osprey_coro_free(coro);
  CHECK(__osprey_handler_pop() == 0); // parent stack untouched by the child
  CHECK(__osprey_handler_depth() == 0);
}

static int64_t body_one_perform(void *raw) {
  CoroEnv *e = raw;
  (void)__osprey_coro_suspend(e->coro, OP_FIRST, NULL, NULL, 0);
  return 99;
}

// Starts a continuation whose body parks inside its one perform: not done,
// and it never finishes unless resumed, aborted or freed.
static CoroEnv started_one_perform(void) {
  CoroEnv env = {.coro = __osprey_coro_new(NULL), .base = 0};
  __osprey_coro_start(env.coro, body_one_perform, &env, NULL);
  CHECK(__osprey_coro_done(env.coro) == 0);
  return env;
}

// Aborting a suspended continuation terminates its thread without running the
// rest of the body; the coro lands done with a zero result.
static void t_coro_abort(void) {
  CoroEnv env = started_one_perform();
  __osprey_coro_abort(env.coro);
  CHECK(__osprey_coro_done(env.coro) == 1);
  CHECK(__osprey_coro_result(env.coro) == 0); // body never completed
  __osprey_coro_free(env.coro);
}

static void *g_queued_operand;
static volatile int g_queued_entered;
static pthread_mutex_t g_queued_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_queued_entered_cv = PTHREAD_COND_INITIALIZER;

// A sibling performer — a fiber under the same handler — arriving while another
// perform holds the channel. It takes its +1 for a mailbox, exactly as compiled
// code does, and then parks.
// The scalar slot is not decoration: releasing a bare integer as if it were a
// pointer is a wild free, so the release path must read the kinds, not the
// count. 7 is a value no allocator would ever return.
#define SCALAR_SLOT_WORD 7

static void *queued_performer(void *raw) {
  int64_t args[2] = {(int64_t)(uintptr_t)g_queued_operand, SCALAR_SLOT_WORD};
  uint8_t kinds[2] = {OSP_OP_ARG_MANAGED, OSP_OP_ARG_SCALAR};
  osp_retain(g_queued_operand);
  pthread_mutex_lock(&g_queued_lock);
  g_queued_entered = 1;
  pthread_cond_broadcast(&g_queued_entered_cv);
  pthread_mutex_unlock(&g_queued_lock);
  (void)__osprey_coro_suspend(raw, OP_SECOND, args, kinds, 2);
  return NULL; // unreachable: the abort kills this thread inside suspend
}

// Waits on the performer's own handshake (the broadcast above), not on a
// sleep that assumes how fast a created thread is scheduled. The deadline is
// a generous safety bound against a hang, never the mechanism.
enum { QUEUE_HANDSHAKE_TIMEOUT_S = 30 };

static void wait_until_queued_performer_parks(void) {
  struct timespec deadline;
  clock_gettime(CLOCK_REALTIME, &deadline);
  deadline.tv_sec += QUEUE_HANDSHAKE_TIMEOUT_S;
  pthread_mutex_lock(&g_queued_lock);
  while (!g_queued_entered) {
    CHECK(pthread_cond_timedwait(&g_queued_entered_cv, &g_queued_lock,
                                 &deadline) == 0);
  }
  pthread_mutex_unlock(&g_queued_lock);
}

// An aborting handler kills a queued performer before it can build a mailbox.
// The mailbox is what owns a managed operand and `mailbox_free` is what
// releases it — so on this path nothing downstream exists to do it, and the
// operand survived to process exit. The abort/resume tests above cover the
// active operation; only their COMBINATION reaches this.
// [EFFECTS-OPERATION-MAILBOX]
static void t_aborted_queued_perform_releases_its_operands(void) {
  size_t before = osp_arc_live_objects();
  g_queued_operand = osp_alloc_tagged(16, OSP_MEM_RAW);
  g_queued_entered = 0;

  CoroEnv env = started_one_perform(); // claims the channel

  pthread_t queued;
  CHECK(pthread_create(&queued, NULL, queued_performer, env.coro) == 0);
  wait_until_queued_performer_parks();

  __osprey_coro_abort(env.coro); // the arm returned without resuming
  CHECK(pthread_join(queued, NULL) == 0);
  __osprey_coro_free(env.coro);

  // Only this test's own reference is left, so releasing it reclaims the
  // object. A queued performer's abandoned +1 would keep it alive here.
  osp_release(g_queued_operand);
  CHECK(osp_arc_live_objects() == before);
}

// Freeing a still-suspended continuation aborts it internally — no hang, no
// leak of the parked thread.
static void t_coro_free_while_suspended(void) {
  CoroEnv env = started_one_perform();
  __osprey_coro_free(env.coro);
  CHECK(1); // reaching here means the free did not deadlock
}

// Every continuation entry point tolerates NULL.
static void t_coro_null_safety(void) {
  CHECK(__osprey_coro_suspend(NULL, 1, NULL, NULL, 0) == 0);
  CHECK(__osprey_coro_resume(NULL, 1) == 0);
  CHECK(__osprey_coro_done(NULL) == 1);
  CHECK(__osprey_coro_take_args(NULL) == NULL);
  // __osprey_coro_mail_op / _mail_arg deliberately have no NULL tolerance:
  // inventing an operation id or an argument is the silent corruption the
  // mailbox exists to end, so both abort. [EFFECTS-OPERATION-MAILBOX]
  __osprey_coro_mail_free(NULL);
  CHECK(__osprey_coro_result(NULL) == 0);
  __osprey_coro_abort(NULL);
  __osprey_coro_free(NULL);
}

static int64_t body_immediate(void *raw) {
  (void)raw;
  return 3;
}

// Multi-shot resume is REJECTED LOUDLY [EFFECTS-RESUME]: resuming a FINISHED
// continuation must exit(1), never return the stale first result as if the
// body had run again. Forked so the contractual process exit is observable.
static void t_multishot_resume_exits(void) {
  pid_t pid = fork();
  CHECK(pid >= 0);
  if (pid == 0) {
    void *coro = __osprey_coro_new(NULL);
    __osprey_coro_start(coro, body_immediate, NULL, NULL); // completes at once
    (void)__osprey_coro_resume(coro, 0); // resume-after-done: must exit(1)
    _exit(0);                            // unreachable if the guard holds
  }
  int status = 0;
  CHECK(waitpid(pid, &status, 0) == pid);
  CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 1);
}

// Each fatal guard below is a `fprintf(stderr, "FATAL: ..."); abort();` arm in
// effects_coro.c. Every one of them exists because the alternative — a return
// value invented for a state that cannot be described — is silent corruption:
// an operation id nobody performed, an argument nobody sent, a continuation
// with no body. Asserting they abort is the only way to keep them from being
// "simplified" into a default. [EFFECTS-OPERATION-MAILBOX], [EFFECTS-RESUME]

#include "effects_death_tests.h"
#include "effects_coro_held_tests.h"
#include "effects_turn_tests.h"

int main(void) {
  // The ARC live-object counters are armed by OSPREY_ARC_DEBUG at boot and read
  // 0 otherwise, so arm before any allocation — an unarmed run would make the
  // mailbox-ownership assertions vacuously true. [GC-ARC-PERCEUS]
  (void)setenv("OSPREY_ARC_DEBUG", "1", 1);
  osp_mem_boot();
  t_mail_free_unlinks_an_older_mailbox();
  t_stack_shadowing();
  t_handler_scope();
  t_finally_mask_and_instances();
  t_evidence_shadows_by_operation();
  t_operation_id_bound();
  t_overflow_exact();
  t_snapshot_restore();
  t_snapshot_keeps_environment_alive();
  t_cleanup_reinit();
  t_coro_ping_pong();
  t_mailbox_owns_managed_slots();
  t_coro_snapshot_transfer();
  t_coro_abort();
  t_aborted_queued_perform_releases_its_operands();
  t_coro_free_while_suspended();
  t_coro_null_safety();
  t_region_guard_frees_its_continuation_and_env();
  t_abandoned_body_retires_held_mailboxes();
  t_abandon_body_preserves_and_forwards_aborts();
  t_tail_resume_respects_serial_turn();
  t_one_arm_runs_at_a_time();
  t_multishot_resume_exits();
  t_fatal_guards_abort();
  t_death_watchdog_kills_a_body_that_stalls();
  printf("[ok] effects_runtime: %ld assertions\n", g_checks);
  return 0;
}
