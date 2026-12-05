// [GC-ARC-PERCEUS] [MEM-BACKENDS] The consuming list inserts under the tracing
// collector: no owner is ever counted, so osp_mem_sole_owner answers 0 for
// every block and each insert is a plain copy — nobody releases the source,
// so it still reads back whole after the insert took it. The backend-neutral
// scenarios of list_take_tests.h run first; list_runtime.c is built behind
// osp_gc_shim.h here, as the GC archive builds it. The registry-span and
// swept-string reads of osp_mem_string_length are covered too
// [PORT-STRING-NUL-OWNERSHIP].
#include "list_take_tests.h"

size_t osp_gc_live_objects(void);

long g_checks = 0;

#define HIDE_MASK ((uintptr_t)0x5A5A5A5A5A5A5A5Aull)
// One longest list's worth of headers and chunks: what a single stale register
// could still root after a pass.
#define ONE_LONG_LIST (TAKE_SIZES[TAKE_SIZE_COUNT - 1] / OSPREY_LIST_BRANCH + 32)

// [MEM-BACKENDS] The collector counts no owners: nothing is ever known to be
// unshared, whatever block and layout word is asked about — a list header, a
// managed element, a block of another kind, the singleton or NULL — before
// and after a collection.
static void t_sole_owner_is_never_true(void) {
  OspreyList *list = taken_scalars(0, 5), *empty = osprey_list_empty();
  int *element = managed_int(1);
  void *raw = osp_alloc(16), *text = osp_alloc_tagged(8, OSP_MEM_STRING);
  static const int64_t layouts[] = {OSP_MEM_RAW, OSP_MEM_STRING, OSP_MEM_MASK_DIRECT,
                                      OSP_MEM_PTR_ARRAY};
  CHECK(raw != NULL && text != NULL);
  for (size_t i = 0; i < sizeof(layouts) / sizeof(layouts[0]); i++) {
    CHECK(osp_mem_sole_owner(list, layouts[i]) == 0);
    CHECK(osp_mem_sole_owner(element, layouts[i]) == 0);
    CHECK(osp_mem_sole_owner(raw, layouts[i]) == 0 && osp_mem_sole_owner(text, layouts[i]) == 0);
    CHECK(osp_mem_sole_owner(empty, layouts[i]) == 0 && osp_mem_sole_owner(NULL, layouts[i]) == 0);
  }
  osp_collect();
  CHECK(osp_mem_sole_owner(list, OSP_MEM_RAW) == 0 && osp_mem_sole_owner(empty, OSP_MEM_RAW) == 0);
}

// Taking `source` copies it; the source is still whole, and taking it again
// copies it again while the first copy stands.
static void check_copy_leaves_whole(OspreyList *source, int prepend, int side, int64_t n) {
  OspreyList *taken = marked(source, side);
  CHECK(taken != source);
  check_marked(taken, prepend, side, n, 0);
  check_scalars(source, prepend, n);
  OspreyList *again = marked(source, side);
  CHECK(again != source && again != taken);
  check_marked(again, prepend, side, n, 0);
  check_scalars(source, prepend, n);
  check_marked(taken, prepend, side, n, 0);
}

// [GC-ARC-PERCEUS] With no count to consult, taking is copying: the source
// is never written and nobody releases it, so after the insert it still reads
// back whole — at every size, on both sides — and taking it again yields the
// same copy again.
static void t_take_is_a_copy_that_leaves_the_source_whole(void) {
  for (int s = 0; s < TAKE_SIZE_COUNT; s++) {
    int64_t n = TAKE_SIZES[s];
    for (int prepend = 0; prepend < 2; prepend++) {
      OspreyList *source = taken_scalars(prepend, n);
      for (int side = 0; side < 2; side++) {
        check_copy_leaves_whole(source, prepend, side, n);
      }
    }
  }
}

// Overwrite the dead frames below the caller so stale pointer copies are gone.
__attribute__((noinline)) static void scrub_stack(void) {
  volatile unsigned char pad[1 << 16];
  for (size_t i = 0; i < sizeof(pad); i++) {
    pad[i] = 0;
  }
}

// Bury the dead lists under fresh cells, keeping only the last one reachable.
static inline void churn(void) {
  void *sink = NULL;
  for (int i = 0; i < 100000; i++) {
    sink = osp_alloc(48);
  }
  CHECK(sink != NULL);
}

__attribute__((noinline)) static void run_take_scenarios(void) {
  for (int i = 0; i < TAKE_SCENARIO_COUNT; i++) {
    g_take_scenarios[i]();
  }
}

// The live set once nothing the scenarios built is reachable.
static size_t settled_live_objects(void) {
  scrub_stack();
  churn();
  scrub_stack();
  osp_collect();
  osp_collect();
  return osp_gc_live_objects();
}

// [GC-ARC-PERCEUS] [MEM-BACKENDS] Every list the scenarios build is garbage
// once they return: with the dead frames scrubbed and the heap churned, the
// live set after a second pass exceeds the first by less than one long list —
// the hundreds of headers and chunks each pass allocates are reclaimed, not
// piled up.
static void t_dead_lists_are_reclaimed(void) {
  run_take_scenarios();
  size_t first = settled_live_objects();
  run_take_scenarios();
  size_t second = settled_live_objects();
  CHECK(second <= first + ONE_LONG_LIST);
}

// A string's address, masked so no root holds it once this frame is gone.
__attribute__((noinline)) static uintptr_t hidden_string(void) {
  char *doomed = osp_alloc_tagged(6, OSP_MEM_STRING);
  CHECK(doomed != NULL);
  memcpy(doomed, "gone!", 6);
  CHECK(osp_mem_string_length(doomed) == 5);
  return (uintptr_t)doomed ^ HIDE_MASK;
}

// [PORT-STRING-NUL-OWNERSHIP] No tracked STRING entry owns NULL, a literal, an
// address below the lowest or above the highest base ever tracked, or a block
// of another kind: each answers -1; a size no entry could hold is refused
// outright rather than returned untracked.
static void t_string_length_refuses_what_is_no_string(void) {
  static char data_segment[] = "data"; // below every tracked base
  int on_stack = 0;                        // above every tracked base
  CHECK(osp_mem_string_length(NULL) == -1 && osp_mem_string_length("") == -1);
  CHECK(osp_mem_string_length("borrowed") == -1 && osp_mem_string_length(data_segment) == -1);
  CHECK(osp_mem_string_length(&on_stack) == -1 && on_stack == 0);
  CHECK(osp_mem_string_length((const void *)(uintptr_t)1) == -1);
  CHECK(osp_mem_string_length((const void *)(uintptr_t)UINTPTR_MAX) == -1);
  void *raw = osp_alloc(24), *masked = osp_alloc_tagged(24, OSP_MEM_LAYOUT(OSP_MEM_WORD(0)));
  CHECK(raw != NULL && masked != NULL);
  CHECK(osp_mem_string_length(raw) == -1 && osp_mem_string_length(masked) == -1);
  CHECK(osp_alloc_tagged(0, OSP_MEM_STRING) == NULL);
  CHECK(osp_alloc_tagged(-1, OSP_MEM_STRING) == NULL);
  CHECK(osp_alloc_tagged((int64_t)UINT32_MAX + 1, OSP_MEM_STRING) == NULL);
}

// The strings the sweep keeps reachable: one per size class, filled.
typedef struct {
  char *text, *empty, *long_text;
} KeptStrings;
#define LONG_TEXT ((int64_t)((1 << 20) + 1))

static void allocate_kept(KeptStrings *kept) {
  kept->text = osp_alloc_tagged(10, OSP_MEM_STRING);
  kept->empty = osp_alloc_tagged(1, OSP_MEM_STRING);
  kept->long_text = osp_alloc_tagged(LONG_TEXT, OSP_MEM_STRING);
  CHECK(kept->text != NULL && kept->empty != NULL && kept->long_text != NULL);
  memcpy(kept->text, "head\0tail", 10);
  *kept->empty = 0;
  memset(kept->long_text, 'x', LONG_TEXT);
  kept->long_text[LONG_TEXT - 1] = 0;
}

// [PORT-STRING-NUL-OWNERSHIP] A live STRING answers its exact byte length —
// the empty string, a long one, a terminator in the middle — and an interior
// pointer is owned by nobody.
static void t_string_length_is_the_owned_length(void) {
  KeptStrings kept;
  allocate_kept(&kept);
  CHECK(osp_mem_string_length(kept.text) == 9); // the owned length, not strlen
  CHECK(osp_mem_string_length(kept.empty) == 0);
  CHECK(osp_mem_string_length(kept.long_text) == LONG_TEXT - 1);
  CHECK(osp_mem_string_length(kept.text + 1) == -1 && osp_mem_string_length(kept.text + 9) == -1);
}

// The reachable kept their entries through the sweep: exact lengths, contents intact.
static void check_survivors(const KeptStrings *kept) {
  CHECK(osp_mem_string_length(kept->text) == 9 && memcmp(kept->text, "head\0tail", 10) == 0);
  CHECK(osp_mem_string_length(kept->empty) == 0);
  CHECK(osp_mem_string_length(kept->long_text) == LONG_TEXT - 1);
  CHECK(kept->long_text[0] == 'x' && kept->long_text[LONG_TEXT - 2] == 'x');
}

// [PORT-STRING-NUL-OWNERSHIP] The entry follows the block: a re-stamped string
// follows its layout word, a pinned one is a root of every collection, a swept
// one is owned by nobody, and the reachable ones are unchanged by the sweep.
static void t_string_length_follows_the_entry(void) {
  KeptStrings kept;
  allocate_kept(&kept);
  char *forever = osp_alloc_tagged(6, OSP_MEM_STRING);
  void *raw = osp_alloc(24), *masked = osp_alloc_tagged(24, OSP_MEM_LAYOUT(OSP_MEM_WORD(0)));
  CHECK(forever != NULL && raw != NULL && masked != NULL);
  osp_mem_set_layout(kept.text, OSP_MEM_RAW);
  CHECK(osp_mem_string_length(kept.text) == -1);
  osp_mem_set_layout(kept.text, OSP_MEM_STRING);
  memcpy(forever, "never", 6);
  osp_mem_immortal(forever); // pinned: a root of every later collection
  uintptr_t hidden = hidden_string();
  CHECK(settled_live_objects() > 0);
  CHECK(osp_mem_string_length((const void *)(hidden ^ HIDE_MASK)) == -1); // swept
  CHECK(osp_mem_string_length(forever) == 5 && forever[4] == 'r');
  check_survivors(&kept);
  CHECK(osp_mem_string_length(raw) == -1 && osp_mem_string_length(masked) == -1);
}

int main(void) {
  osp_mem_boot();
  (void)osprey_list_empty();
  for (int i = 0; i < TAKE_SCENARIO_COUNT; i++) {
    g_take_scenarios[i]();
  }
  t_sole_owner_is_never_true();
  t_take_is_a_copy_that_leaves_the_source_whole();
  t_string_length_refuses_what_is_no_string();
  t_string_length_is_the_owned_length();
  t_string_length_follows_the_entry();
  t_dead_lists_are_reclaimed(); // LAST: its churn and collections close the suite
  printf("[ok] list_take_gc: %ld assertions\n", g_checks);
  return 0;
}
