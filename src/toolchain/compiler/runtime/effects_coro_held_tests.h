// Held mailboxes and region guards (#470): a mailbox a dispatcher takes is held
// by its thread until retired, and a resuming region's end runs once through
// the finalizer stack. They share the effects runtime suite's helpers and
// counter. [EFFECTS-OPERATION-MAILBOX] [EFFECTS-FINALIZATION]
// [MULTI-COST-ABORT]
#ifndef OSPREY_EFFECTS_CORO_HELD_TESTS_H
#define OSPREY_EFFECTS_CORO_HELD_TESTS_H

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
static void t_mail_free_unlinks_an_older_mailbox(void) {
  CoroEnv first = started_one_perform();
  CoroEnv second = started_one_perform();
  void *older = take_mail(first.coro, OP_FIRST);
  void *newer = take_mail(second.coro, OP_FIRST);
  __osprey_coro_mail_free(older);
  __osprey_coro_mail_free(newer);
  CHECK(__osprey_coro_resume(first.coro, 0) == 99);
  CHECK(__osprey_coro_resume(second.coro, 0) == 99);
  __osprey_coro_free(first.coro);
  __osprey_coro_free(second.coro);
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

#endif
