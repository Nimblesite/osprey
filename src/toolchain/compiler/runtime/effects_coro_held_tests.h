// Held mailboxes and region guards (#470): a mailbox a dispatcher takes is held
// by its thread until retired, and a resuming region's end runs once through
// the finalizer stack. They share the effects runtime suite's helpers and
// counter. [EFFECTS-OPERATION-MAILBOX] [EFFECTS-FINALIZATION]
// [MULTI-COST-ABORT]
#ifndef OSPREY_EFFECTS_CORO_HELD_TESTS_H
#define OSPREY_EFFECTS_CORO_HELD_TESTS_H

#include "abort_ctx.h"

void __osprey_coro_region_guard(void *coro, void *env);

// The region's end, run by the finalizer stack, frees its continuation and
// drops the env its arms share: nothing it owned survives.
static void t_region_guard_frees_its_continuation_and_env(void) {
  size_t before = osp_arc_live_objects();
  void *env = osp_alloc_tagged(16, OSP_MEM_RAW);
  void *coro = __osprey_coro_new(NULL);
  __osprey_coro_start(coro, body_immediate, NULL, NULL);
  CHECK(osp_arc_live_objects() == before + 1);
  __osprey_coro_region_guard(coro, env);
  __osprey_finalizer_finish();
  CHECK(osp_arc_live_objects() == before);
}

// Retiring a mailbox that is not this thread's newest unlinks it from the
// middle of the holdings; the newer one is still held and retires after it.
static int64_t expired_turn_budget(void) { return 0; }

static void t_mail_free_unlinks_an_older_mailbox(void) {
  CHECK(__osprey_handler_push_scoped(OP_STATE_GET, (void *)fn_a, NULL, 0) == 0);
  HandlerScope *scope = __osprey_handler_suspend_scope(OP_STATE_GET);
  CHECK(!osp_mem_is_multithreaded());
  CHECK(__osprey_handler_turn_enter(NULL) == 1);
  const void *owner = osp_effect_turn_current();
  CoroEnv first = started_one_perform();
  CHECK(osp_mem_is_multithreaded());
  CoroEnv second = started_one_perform();
  void *older = take_mail(first.coro, OP_FIRST);
  void *newer = take_mail(second.coro, OP_FIRST);
  CHECK(owner != NULL && osp_effect_turn_current() == owner);
  // Another logical turn waiting on the held turn gives up when its budget
  // is spent; the owner's own re-entry needs no wait, so it still runs (a
  // `finally` after its deadline expired) [ERR-DEADLINE].
  static const int outsider_turn = 0;
  const void *held = osp_effect_turn_swap(&outsider_turn);
  CHECK(__osprey_coro_mail_turn_enter(newer, expired_turn_budget) == 0);
  CHECK(osp_effect_turn_swap(held) == &outsider_turn);
  CHECK(__osprey_coro_mail_turn_enter(newer, expired_turn_budget) == 1);
  __osprey_coro_mail_free(older);
  __osprey_coro_mail_free(newer);
  CHECK(__osprey_coro_resume(first.coro, 0) == 99);
  CHECK(__osprey_coro_resume(second.coro, 0) == 99);
  __osprey_coro_free(first.coro);
  __osprey_coro_free(second.coro);
  __osprey_handler_restore_scope(scope);
  CHECK(osp_effect_turn_current() == NULL && __osprey_handler_pop() == 0);
}

static CoroEnv g_inner;

// An outer body that dispatches for an inner continuation: it takes the inner
// mailbox, then performs into its own region and is abandoned there before it
// can retire what it took.
static int64_t body_holds_inner_mail(void *raw) {
  CoroEnv *outer = raw;
  g_inner = (CoroEnv){.coro = __osprey_coro_new(NULL), .base = CORO_BASE};
  __osprey_coro_start(g_inner.coro, body_managed_operand, &g_inner, NULL);
  CHECK(__osprey_coro_mail_arg(take_mail(g_inner.coro, OP_FIRST), 0) ==
        (int64_t)(uintptr_t)g_managed_operand);
  (void)__osprey_coro_suspend(outer->coro, OP_SECOND, NULL, NULL, 0);
  return 0;
}

// Abandoning a body thread retires every mailbox it still holds, releasing the
// managed operands they own; without it the operand outlives everyone (#470).
static void t_abandoned_body_retires_held_mailboxes(void) {
  size_t before = osp_arc_live_objects();
  g_managed_operand = osp_alloc_tagged(16, OSP_MEM_RAW);
  CoroEnv outer = {.coro = __osprey_coro_new(NULL), .base = 0};
  __osprey_coro_start(outer.coro, body_holds_inner_mail, &outer, NULL);
  void *parked = take_mail(outer.coro, OP_SECOND);
  osp_release(g_managed_operand); // only the held mailbox's reference remains
  CHECK(osp_arc_live_objects() == before + 1);
  __osprey_coro_abort(outer.coro);
  CHECK(osp_arc_live_objects() == before);
  __osprey_coro_mail_free(parked);
  __osprey_coro_free(outer.coro);
  __osprey_coro_free(g_inner.coro);
}

typedef struct {
  void *coro;
  OspAbortCtx *ctx;    // the driver's
  OspAbortCtx *inside; // the body's own
  uint64_t new_target;
  int64_t new_payload;
  int clear_during_finally;
  int ran_finally;
} AbandonAbortEnv;

static void finally_touches_ctx(void *raw) {
  AbandonAbortEnv *e = (AbandonAbortEnv *)raw;
  e->ran_finally = 1;
  // During cleanup, any pending outer abort must be hidden so local `try`
  // or helpers see a clean context (`target == 0`).
  CHECK(e->inside != e->ctx && e->inside->target == OSP_ABORT_NONE);
  if (e->clear_during_finally) {
    // Mimic a local `try` inside `finally` clearing `target` on recovery.
    e->inside->target = OSP_ABORT_NONE;
    e->inside->op = 0;
    e->inside->payload = 0;
    e->inside->drop_fn = NULL;
  }
  if (e->new_target != OSP_ABORT_NONE) {
    e->inside->target = e->new_target;
    e->inside->op = 3;
    e->inside->payload = e->new_payload;
    e->inside->drop_fn = NULL;
  }
}

static int64_t body_with_finally_and_suspend(void *raw) {
  AbandonAbortEnv *e = (AbandonAbortEnv *)raw;
  e->inside = __osprey_coro_abort_ctx();
  __osprey_finalizer_push(finally_touches_ctx, e);
  (void)__osprey_coro_suspend(e->coro, OP_FIRST, NULL, NULL, 0);
  return 0;
}

// Starts the finalizer body over `env` and parks it at its suspend, with `ctx`
// as the coroutine's abort record.
static void abandon_start(AbandonAbortEnv *env, OspAbortCtx *ctx) {
  env->coro = __osprey_coro_new(NULL);
  env->ctx = ctx;
  __osprey_coro_set_abort_ctx(env->coro, ctx);
  __osprey_coro_start(env->coro, body_with_finally_and_suspend, env, NULL);
}

// Puts an abort to handler 7 in flight, carrying the managed `payload`.
static void abandon_in_flight(OspAbortCtx *ctx, int64_t op, void *payload) {
  ctx->target = 7;
  ctx->op = op;
  ctx->payload = (int64_t)(uintptr_t)payload;
  ctx->drop_fn = osp_release;
}

// [EFFECTS-FINALLY-TOTAL] An outer abort in flight when `abandon_body` runs
// stays preserved after cleanup (even if cleanup uses `try`), a new abort
// raised during `abandon_body` reaches the host thread (never swallowed by
// `pthread_exit`), and any superseded managed payload is released once.
static void t_abandon_body_preserves_and_forwards_aborts(void) {
  size_t before = osp_arc_live_objects();

  // Case 1: Outer abort in flight + cleanup runs local `try` -> outer abort preserved.
  void *outer_payload = osp_alloc_tagged(16, OSP_MEM_RAW);
  OspAbortCtx ctx1 = {0};
  AbandonAbortEnv e1 = {
      .clear_during_finally = 1,
  };
  abandon_start(&e1, &ctx1);
  abandon_in_flight(&ctx1, 2, outer_payload);
  __osprey_coro_abort(e1.coro);
  CHECK(e1.ran_finally == 1);
  CHECK(ctx1.target == 7 && ctx1.op == 2);
  CHECK(ctx1.payload == (int64_t)(uintptr_t)outer_payload);
  CHECK(ctx1.drop_fn == osp_release);
  ctx1.drop_fn((void *)(uintptr_t)ctx1.payload);
  __osprey_coro_free(e1.coro);
  CHECK(osp_arc_live_objects() == before);

  // Case 2: Outer abort in flight + cleanup raises a new abort -> outer payload
  // released, new abort forwarded to host thread.
  void *superseded = osp_alloc_tagged(16, OSP_MEM_RAW);
  OspAbortCtx ctx2 = {0};
  AbandonAbortEnv e2 = {
      .new_target = 11,
      .new_payload = 555,
  };
  abandon_start(&e2, &ctx2);
  abandon_in_flight(&ctx2, 1, superseded);
  __osprey_coro_abort(e2.coro);
  CHECK(e2.ran_finally == 1);
  CHECK(ctx2.target == 11 && ctx2.op == 3 && ctx2.payload == 555);
  __osprey_coro_free(e2.coro);
  CHECK(osp_arc_live_objects() == before);

  // Case 3: Normal abandoning arm (`ctx.target == 0`) + cleanup raises an abort
  // -> abort is delivered to host thread instead of swallowed by pthread_exit.
  OspAbortCtx ctx3 = {0};
  AbandonAbortEnv e3 = {
      .new_target = 13,
      .new_payload = 987,
  };
  abandon_start(&e3, &ctx3);
  __osprey_coro_abort(e3.coro);
  CHECK(e3.ran_finally == 1);
  CHECK(ctx3.target == 13 && ctx3.op == 3 && ctx3.payload == 987);
  __osprey_coro_free(e3.coro);
  CHECK(osp_arc_live_objects() == before);
}

// [SERIAL-TURN] (#812): tail-resume deferral is allowed only when retiring the
// held mailbox leaves turn ownership and `logical_turn` unchanged (no mailbox
// turn and no borrowed foreign logical owner).
static void t_tail_resume_respects_serial_turn(void) {
  CHECK(__osprey_coro_mark_tail_resume(NULL) == 0);
  CHECK(__osprey_coro_take_tail_resume(NULL) == 0);

  // Case 1: stateless mailbox (no turn, not borrowed) -> defers and clears once.
  CoroEnv stateless = started_one_perform();
  void *m0 = take_mail(stateless.coro, OP_FIRST);
  CHECK(__osprey_coro_mark_tail_resume(stateless.coro) == 1);
  __osprey_coro_mail_free(m0);
  CHECK(__osprey_coro_take_tail_resume(stateless.coro) == 1);
  CHECK(__osprey_coro_take_tail_resume(stateless.coro) == 0);
  CHECK(__osprey_coro_resume(stateless.coro, 0) == 99);
  __osprey_coro_free(stateless.coro);

  // Case 2: stateful mailbox (`turn.owner != NULL`) -> refuses deferral so the
  // turn stays held across deep resumption and outsiders remain blocked.
  CoroEnv stateful = started_one_perform();
  void *m1 = take_mail(stateful.coro, OP_FIRST);
  CHECK(__osprey_coro_mail_turn_enter(m1, NULL) == 1);
  const void *owner = osp_effect_turn_current();
  CHECK(owner != NULL && __osprey_coro_mark_tail_resume(stateful.coro) == 0);
  CHECK(__osprey_coro_take_tail_resume(stateful.coro) == 0);
  static const int outsider = 0;
  const void *saved = osp_effect_turn_swap(&outsider);
  CoroEnv probe = started_one_perform();
  void *mp = take_mail(probe.coro, OP_FIRST);
  CHECK(__osprey_coro_mail_turn_enter(mp, expired_turn_budget) == 0);
  __osprey_coro_mail_free(mp);
  CHECK(osp_effect_turn_swap(saved) == &outsider);
  CHECK(__osprey_coro_resume(stateful.coro, 0) == 99);
  __osprey_coro_mail_free(m1);
  CHECK(osp_effect_turn_current() == NULL);
  CHECK(__osprey_coro_resume(probe.coro, 0) == 99);
  __osprey_coro_free(stateful.coro);
  __osprey_coro_free(probe.coro);

  // Case 3: borrowed foreign logical owner (`previous_owner != logical_owner`)
  // -> refuses deferral so `mail_free` does not drop the borrowed owner first.
  const void *prev = osp_effect_turn_swap(&outsider);
  CoroEnv borrowed = started_one_perform();
  CHECK(osp_effect_turn_swap(prev) == &outsider);
  void *m2 = take_mail(borrowed.coro, OP_FIRST);
  CHECK(osp_effect_turn_current() == &outsider);
  CHECK(__osprey_coro_mark_tail_resume(borrowed.coro) == 0);
  CHECK(__osprey_coro_resume(borrowed.coro, 0) == 99);
  __osprey_coro_mail_free(m2);
  CHECK(osp_effect_turn_current() == NULL);
  __osprey_coro_free(borrowed.coro);

  // Case 4: stateless inner mailbox inheriting the host's own enclosing turn
  // (`previous_owner == logical_owner`, `turn.owner == NULL`) -> defers cleanly
  // while keeping the enclosing turn held after `mail_free`.
  CHECK(__osprey_handler_push_scoped(OP_STATE_GET, (void *)fn_a, NULL, 0) == 0);
  HandlerScope *scope = __osprey_handler_suspend_scope(OP_STATE_GET);
  CHECK(__osprey_handler_turn_enter(NULL) == 1);
  const void *outer_owner = osp_effect_turn_current();
  CoroEnv nested = started_one_perform();
  void *m3 = take_mail(nested.coro, OP_FIRST);
  CHECK(__osprey_coro_mark_tail_resume(nested.coro) == 1);
  __osprey_coro_mail_free(m3);
  CHECK(osp_effect_turn_current() == outer_owner);
  CHECK(__osprey_coro_take_tail_resume(nested.coro) == 1);
  CHECK(__osprey_coro_resume(nested.coro, 0) == 99);
  __osprey_coro_free(nested.coro);
  __osprey_handler_restore_scope(scope);
  CHECK(osp_effect_turn_current() == NULL);
  CHECK(__osprey_handler_pop() == 0);
}

#endif
