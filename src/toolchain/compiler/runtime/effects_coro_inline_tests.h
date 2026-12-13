// Abort-only regions on their caller's thread [EFFECTS-INLINE-ABORT]: the body runs on the
// thread that entered it, a perform leaves it by a jump, and what the body owned is released
// as an abandoned continuation thread releases it: owner slots at once, finalizers after the
// arm, list builders and held mailboxes back to the marks the region took. They share the
// effects runtime suite's helpers and counter. [MULTI-COST-ABORT] [EFFECTS-FINALIZATION]
#ifndef OSPREY_EFFECTS_CORO_INLINE_TESTS_H
#define OSPREY_EFFECTS_CORO_INLINE_TESTS_H

void __osprey_coro_start_inline(void *coro, int64_t (*body)(void *), void *body_env,
                                void *snapshot);

typedef struct {
  void *coro;
  pthread_t thread;
  int64_t finalized; // finalizers run, in order, as decimal digits
  void *inner;
} InlineEnv;

static InlineEnv g_inline;

static void inline_finalize_1(void *env) { (void)env; g_inline.finalized = g_inline.finalized * 10 + 1; }
static void inline_finalize_2(void *env) { (void)env; g_inline.finalized = g_inline.finalized * 10 + 2; }

static int64_t inline_returns(void *raw) {
  InlineEnv *env = raw;
  env->thread = pthread_self();
  __osprey_finalizer_push(inline_finalize_1, NULL);
  __osprey_finalizer_finish();
  return 41;
}

// A body that returns runs on the entering thread, keeps its finalizers to itself, and
// leaves the caller's handler depth as it found it.
static void t_inline_body_returns_on_its_callers_thread(void) {
  g_inline = (InlineEnv){.coro = __osprey_coro_new(NULL)};
  int depth = __osprey_handler_depth();
  __osprey_coro_start_inline(g_inline.coro, inline_returns, &g_inline, NULL);
  CHECK(pthread_equal(g_inline.thread, pthread_self()));
  CHECK(__osprey_coro_done(g_inline.coro) == 1);
  CHECK(__osprey_coro_result(g_inline.coro) == 41);
  CHECK(g_inline.finalized == 1);
  CHECK(__osprey_handler_depth() == depth);
  __osprey_coro_free(g_inline.coro);
  CHECK(g_inline.finalized == 1);
}

// Performs with one managed operand after starting a list builder and a finalizer; nothing
// after the perform runs.
static int64_t inline_performs(void *raw) {
  InlineEnv *env = raw;
  env->thread = pthread_self();
  __osprey_finalizer_push(inline_finalize_2, NULL);
  (void)osprey_list_builder_new_of(1);
  int64_t args[1] = {(int64_t)(uintptr_t)g_managed_operand};
  uint8_t kinds[1] = {OSP_OP_ARG_MANAGED};
  osp_retain(g_managed_operand);
  (void)__osprey_coro_suspend(env->coro, OP_FIRST, args, kinds, 1);
  env->finalized = -1; // unreachable: the perform ended the body
  return 0;
}

// A perform jumps back to the region with its mailbox; the body's finalizer waits for the
// region's end, after the arm, and its builder and operand are released exactly once.
static void t_inline_perform_jumps_and_defers_finalizers(void) {
  size_t before = osp_arc_live_objects();
  g_managed_operand = osp_alloc_tagged(16, OSP_MEM_RAW);
  void *callers_builder = osprey_list_builder_new_of(1);
  g_inline = (InlineEnv){.coro = __osprey_coro_new(NULL)};
  __osprey_coro_start_inline(g_inline.coro, inline_performs, &g_inline, NULL);
  CHECK(pthread_equal(g_inline.thread, pthread_self()));
  CHECK(__osprey_coro_done(g_inline.coro) == 0);
  CHECK(g_inline.finalized == 0); // the arm runs before the body's finalizers
  void *mail = take_mail(g_inline.coro, OP_FIRST);
  CHECK(__osprey_coro_mail_arg(mail, 0) == (int64_t)(uintptr_t)g_managed_operand);
  __osprey_coro_mail_free(mail);
  __osprey_coro_abort(g_inline.coro);
  CHECK(g_inline.finalized == 2);
  CHECK(__osprey_coro_done(g_inline.coro) == 1);
  __osprey_coro_free(g_inline.coro);
  CHECK(g_inline.finalized == 2);
  CHECK(osprey_list_builders_mark() == callers_builder); // the caller's builder survives
  osprey_list_builders_discard_to(NULL);
  osp_release(g_managed_operand);
  CHECK(osp_arc_live_objects() == before);
}

void __osprey_coro_region_guard(void *coro, void *env);

static int64_t inline_inner_performs_outward(void *raw) {
  (void)raw;
  __osprey_finalizer_push(inline_finalize_1, NULL);
  (void)__osprey_coro_suspend(g_inline.coro, OP_SECOND, NULL, NULL, 0);
  return 0;
}

static int64_t inline_outer_nests(void *raw) {
  InlineEnv *env = raw;
  env->inner = __osprey_coro_new(NULL);
  __osprey_coro_region_guard(env->inner, NULL);
  __osprey_finalizer_push(inline_finalize_2, NULL);
  __osprey_coro_start_inline(env->inner, inline_inner_performs_outward, NULL, NULL);
  env->finalized = -1; // unreachable: the inner body's perform ended this body too
  return 0;
}

// A perform into an outer inline region leaves both bodies. The outer body's finalizers run
// at its end, innermost first: its own, then the inner region's guard, which frees the inner
// continuation and runs the inner body's.
static void t_inline_perform_leaves_nested_bodies(void) {
  g_inline = (InlineEnv){.coro = __osprey_coro_new(NULL)};
  __osprey_coro_start_inline(g_inline.coro, inline_outer_nests, &g_inline, NULL);
  CHECK(__osprey_coro_done(g_inline.coro) == 0);
  CHECK(g_inline.finalized == 0);
  __osprey_coro_mail_free(take_mail(g_inline.coro, OP_SECOND));
  __osprey_coro_abort(g_inline.coro);
  CHECK(g_inline.finalized == 21);
  __osprey_coro_free(g_inline.coro);
  CHECK(g_inline.finalized == 21);
}

static int64_t threaded_performs_into_inline(void *raw) {
  (void)raw;
  (void)__osprey_coro_suspend(g_inline.coro, OP_FIRST, NULL, NULL, 0);
  return 0;
}

static int64_t inline_starts_a_threaded_region(void *raw) {
  InlineEnv *env = raw;
  env->inner = __osprey_coro_new(NULL);
  __osprey_coro_region_guard(env->inner, NULL);
  __osprey_coro_start(env->inner, threaded_performs_into_inline, NULL, NULL);
  env->finalized = -1; // unreachable: the posted perform ended this body
  return 0;
}

// A resuming region nested in an inline body runs its body on its own thread. A perform
// there into the inline region is posted, that thread ends, and the owner thread, woken by
// the abandonment, jumps to the region with the posted mailbox.
static void t_inline_region_takes_a_perform_from_a_nested_thread(void) {
  g_inline = (InlineEnv){.coro = __osprey_coro_new(NULL)};
  __osprey_coro_start_inline(g_inline.coro, inline_starts_a_threaded_region, &g_inline, NULL);
  CHECK(__osprey_coro_done(g_inline.coro) == 0);
  __osprey_coro_mail_free(take_mail(g_inline.coro, OP_FIRST));
  __osprey_coro_abort(g_inline.coro);
  CHECK(g_inline.finalized == 0);
  __osprey_coro_free(g_inline.coro);
}

static void t_inline_regions(void) {
  t_inline_body_returns_on_its_callers_thread();
  t_inline_perform_jumps_and_defers_finalizers();
  t_inline_perform_leaves_nested_bodies();
  t_inline_region_takes_a_perform_from_a_nested_thread();
}

#endif
