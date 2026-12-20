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
static void t_string_length_refuses_what_is_no_string(void) { check_non_string_refusals(0); }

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

// [BUILTIN-LIST-APPEND] [MEM-BACKENDS] Build a list of `n` elements through the
// `made`-tracked loop path; return the header changes across appends.
static int build_made_scalars(OspreyList *seed, int64_t extra, int64_t tag, OspreyList **out) {
  OspreyList *list = seed, *made = NULL;
  int copies = 0;
  for (int64_t i = 0; i < extra; i++) {
    OspreyList *next = osprey_list_append_take_owned(list, tag + i, 0, &made);
    copies += next != list;
    CHECK(made == next);
    list = next;
  }
  *out = list;
  return copies;
}

// Verify `list[start..start+count)` holds `tag + 0..count-1`.
static void check_tagged_run(OspreyList *list, int64_t start, int64_t count, int64_t tag) {
  for (int64_t i = 0; i < count; i++) {
    CHECK(osprey_list_get(list, start + i) == tag + i);
  }
}

// [BUILTIN-LIST-APPEND] [MEM-BACKENDS] Under GC, `append_take_owned` appends
// full 32-element chunks in place on an owned spine, reallocating the header
// only when the trie grows a level — never on every 32nd element (#617).
static void t_made_append_reuses_owned_spine_under_gc(void) {
  enum { N = 4096 };
  OspreyList *list = NULL;
  int copies = build_made_scalars(osprey_list_empty(), N, 0, &list);
  CHECK(osprey_list_length(list) == N);
  // Only level growths (1, 33, 65, 1057) allocate a new header; 128 chunk flips stay in place.
  CHECK(copies <= 5);
  check_tagged_run(list, 0, N, 0);
}

// Fork two independent `made`-tracked loops off `base` and verify neither
// corrupts `base` or the other branch across multiple chunk and level flips.
static void check_forked_made_loops(int64_t base_len) {
  enum { EXTRA = 200 };
  OspreyList *base = NULL, *a = NULL, *b = NULL;
  (void)build_made_scalars(osprey_list_empty(), base_len, 0, &base);
  int copies_a = build_made_scalars(base, EXTRA, 10000, &a);
  int copies_b = build_made_scalars(base, EXTRA, 20000, &b);
  CHECK(copies_a <= 4 && copies_b <= 4);
  CHECK(osprey_list_length(base) == base_len);
  CHECK(osprey_list_length(a) == base_len + EXTRA && osprey_list_length(b) == base_len + EXTRA);
  check_tagged_run(base, 0, base_len, 0);
  check_tagged_run(a, 0, base_len, 0);
  check_tagged_run(a, base_len, EXTRA, 10000);
  check_tagged_run(b, 0, base_len, 0);
  check_tagged_run(b, base_len, EXTRA, 20000);
}

// Verify drop/view/prepend/append_of sharers built from an owned-spine base
// stay intact when a new `made`-tracked loop grows off that same base (#617).
static void check_view_sharers_after_growth(void) {
  OspreyList *base = NULL, *grown = NULL;
  (void)build_made_scalars(osprey_list_empty(), 96, 0, &base);
  OspreyList *dropped = osprey_list_drop(base, 10);
  OspreyList *viewed = osprey_list_view(base, 20);
  OspreyList *prep = osprey_list_prepend_of(base, -1, 0);
  OspreyList *app = osprey_list_append_of(base, 999, 0);
  int copies = build_made_scalars(base, 128, 5000, &grown);
  CHECK(copies <= 3);
  CHECK(osprey_list_length(dropped) == 86 && osprey_list_length(viewed) == 76);
  CHECK(osprey_list_length(prep) == 97 && osprey_list_length(app) == 97);
  check_tagged_run(dropped, 0, 86, 10);
  check_tagged_run(viewed, 0, 76, 20);
  CHECK(osprey_list_get(prep, 0) == -1 && osprey_list_get(app, 96) == 999);
  check_tagged_run(prep, 1, 96, 0);
  check_tagged_run(app, 0, 96, 0);
  check_tagged_run(grown, 0, 96, 0);
  check_tagged_run(grown, 96, 128, 5000);
}

// [BUILTIN-LIST-APPEND] [MEM-OWNERSHIP-STATIC-SHARING] Aliasing a list built
// with an owned spine — via a forked loop, drop view, lent view, prepend, or
// append_of — must clear spine ownership so later in-place chunks never corrupt
// any sharer (#617).
static void t_owned_spine_spares_all_sharers(void) {
  static const int64_t sizes[] = {1, 31, 32, 33, 64, 65, 96, 992, 1024, 1025, 1056};
  for (size_t i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++) {
    check_forked_made_loops(sizes[i]);
  }
  check_view_sharers_after_growth();
}

// Verify aliasing `l` mid-loop (while `*made == l` still holds) clears
// `owned_spine` so the very next chunk flip path-copies instead of mutating
// any shared internal spine (#617).
static void t_mid_loop_sharing_clears_owned_spine(void) {
  OspreyList *made = NULL;
  OspreyList *list = osprey_list_empty();
  for (int64_t i = 0; i < 64; i++) {
    list = osprey_list_append_take_owned(list, i, 0, &made);
  }
  CHECK(made == list);
  OspreyList *alias = osprey_list_drop(list, 0);
  OspreyList *dropped = osprey_list_drop(list, 10);
  OspreyList *viewed = osprey_list_view(list, 5);
  OspreyList *app = osprey_list_append_of(list, 777, 0);
  OspreyList *prep = osprey_list_prepend_of(list, -9, 0);
  OspreyList *before = list;
  list = osprey_list_append_take_owned(list, 64, 0, &made);
  CHECK(list != before);
  for (int64_t i = 65; i < 160; i++) {
    list = osprey_list_append_take_owned(list, i, 0, &made);
  }
  CHECK(osprey_list_length(alias) == 64 && osprey_list_length(dropped) == 54);
  CHECK(osprey_list_length(viewed) == 59 && osprey_list_length(app) == 65);
  CHECK(osprey_list_length(prep) == 65 && osprey_list_get(app, 64) == 777);
  CHECK(osprey_list_get(prep, 0) == -9);
  check_tagged_run(alias, 0, 64, 0);
  check_tagged_run(dropped, 0, 54, 10);
  check_tagged_run(viewed, 0, 59, 5);
  check_tagged_run(app, 0, 64, 0);
  check_tagged_run(prep, 1, 64, 0);
  check_tagged_run(list, 0, 160, 0);
}

__attribute__((noinline)) static OspreyList *make_detached_view_gc(void) {
  OspreyList *base = NULL;
  (void)build_made_scalars(osprey_list_empty(), 100, 700, &base);
  return osprey_list_view(base, 25);
}

// [GC-TRACE-CONSERVATIVE] Under GC, osprey_list_view must trace its root/tail
// nodes even after the parent list header goes out of scope.
static void t_view_traces_nodes_under_gc(void) {
  OspreyList *view = make_detached_view_gc();
  scrub_stack();
  churn();
  scrub_stack();
  osp_collect();
  osp_collect();
  CHECK(osprey_list_length(view) == 75);
  check_tagged_run(view, 0, 75, 725);
}

int main(void) {
  osp_mem_boot();
  (void)osprey_list_empty();
  for (int i = 0; i < TAKE_SCENARIO_COUNT; i++) {
    g_take_scenarios[i]();
  }
  t_sole_owner_is_never_true();
  t_take_is_a_copy_that_leaves_the_source_whole();
  t_made_append_reuses_owned_spine_under_gc();
  t_owned_spine_spares_all_sharers();
  t_mid_loop_sharing_clears_owned_spine();
  t_view_traces_nodes_under_gc();
  t_string_length_refuses_what_is_no_string();
  t_string_length_is_the_owned_length();
  t_string_length_follows_the_entry();
  t_dead_lists_are_reclaimed(); // LAST: its churn and collections close the suite
  printf("[ok] list_take_gc: %ld assertions\n", g_checks);
  return 0;
}
