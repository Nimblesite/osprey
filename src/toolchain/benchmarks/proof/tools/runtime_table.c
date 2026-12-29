// [IR-LEAN-DIFFERENTIAL] The Osprey C runtime beside the model of it that every
// theorem about emitted code runs on (LlvmSubset/Runtime.lean and what it uses).
// RuntimeTable.lean prints scripts: one step a line with the model's answer, then
// the blocks it says are live and how often each is held. This program takes the
// same steps on the runtime that ships, built with AddressSanitizer and
// UndefinedBehaviorSanitizer, and stops at the first line where the two differ.
//   OSPREY_SCRIBBLE_FREES=1 OSPREY_ARC_DEBUG=1 OSPREY_OWNERSHIP_DEBUG=1 runtime_table < scripts
#ifdef RUNTIME_TABLE_OWNERSHIP
#include "memory_ownership.c"
#else
#include "memory_arc.c"
#endif
#include "collection_runtime.h"
#include "profiler_runtime.h"
#include "string_runtime.h"
#include <inttypes.h>

int __asan_address_is_poisoned(const volatile void *address);
void __asan_set_death_callback(void (*callback)(void));

enum { BLOCKS = 1 << 16, TEXTS = 64, WORDS = 1 << 12, LINE = 1 << 17 };

typedef struct {
  long block;
  long count;
} Held;

static char *blocks[BLOCKS]; // the address the runtime gave block B of the model
// Where list B keeps its elements, less the offset the model gives the first. The model moves that offset on
// by a window each time the list is filled in place, so this is a number, which may wrap, and no pointer.
static uintptr_t slots[BLOCKS];
static char *texts[TEXTS];
static void *stacks[WORDS];
static size_t stack_count;
static long named_count; // one more than the highest block the script has named
static Held live[WORDS];
static size_t live_count;
// A constant block as the compiler lays it out in a module: it never dies.
static _Alignas(16) struct {
  OspArcHdr header;
  int64_t words[1];
} constant = {{0, -1, 8}, {1}};
static char *canary; // what memory nobody wrote points to: its count never moves
static size_t base;  // live objects when the script began
static char line[LINE], shown[256], script[128];
static size_t line_number;

static void where(void) {
  printf("DISAGREE %s, line %zu: %s\n", script, line_number, shown);
  fflush(stdout);
}

static void differ(const char *what, int64_t want, int64_t got) {
  where();
  printf("  %s: the model says %" PRId64 ", the runtime %" PRId64 "\n", what, want, got);
  exit(1);
}

static long number(const char **at) {
  char *end = NULL;
  long value = strtol(*at, &end, 10);
  *at = *end == ':' ? end + 1 : end;
  return value;
}

// A value as the generator writes it: i:number, t:text, c: the constant block,
// p:block:offset, or s:list:offset for an address among the elements of a list.
static int64_t word(const char *token) {
  const char *at = token + 2;
  if (token[0] == 'i') return strtoll(at, NULL, 10);
  if (token[0] == 'c') return (int64_t)constant.words;
  long named = number(&at);
  if (token[0] == 't') return (int64_t)texts[named];
  if (token[0] == 's') return (int64_t)(slots[named] + (uintptr_t)number(&at));
  if (!blocks[named]) differ("a block without an address", named, 0);
  return (int64_t)(blocks[named] + number(&at));
}

// A block the model calls new is one the runtime made: freed blocks stay with the
// sanitizer, so no new one gets the address of a block the script named before.
// A list filled in place keeps its address, and the model has to keep its name.
static void fresh(long named, char *address) {
  for (long other = 0; other < named_count; other++) {
    if (blocks[other] == address) differ("a new block, where the runtime kept block", named, other);
  }
  blocks[named] = address;
  if (named >= named_count) named_count = named + 1;
}

// The runtime answered `got`. A block seen for the first time gets its address
// from the answer. A cursor names a list's elements anew each time.
static void answer(const char *token, int64_t got) {
  if (token[0] == 'p' || token[0] == 's') {
    const char *at = token + 2;
    long named = number(&at);
    if (!got) differ("a null pointer for block", named, 0);
    if (token[0] == 's') slots[named] = (uintptr_t)got - (uintptr_t)number(&at);
    else if (!blocks[named]) fresh(named, (char *)got - number(&at));
  }
  if (word(token) != got) differ("the answer", word(token), got);
}

#ifdef RUNTIME_TABLE_OWNERSHIP
// No script makes a GPU buffer, the one block this drops.
void osp_gpu_drop_header(void *body) { differ("a GPU buffer to drop", 0, (int64_t)body); }
#endif

static void fill(char *memory, int64_t size) {
  for (int64_t at = 0; at + 8 <= size; at += 8) memcpy(memory + at, &canary, 8);
}

static int64_t filled(char *memory, int64_t size) {
  if (memory) fill(memory, size);
  return (int64_t)memory;
}

#define LIST(k) ((OspreyList *)a[k])
#define TEXT(k) ((const char *)a[k])
#define ENTRY_POINTS(X)                                                                            \
  X(osp_alloc, filled(osp_alloc(a[0]), a[0]))                                                      \
  X(osp_alloc_tagged, tagged(a[0], a[1]))                                                          \
  X(osp_alloc_tagged_noinit, filled(osp_alloc_tagged_noinit(a[0], a[1]), a[0]))                    \
  X(osp_retain, (osp_retain((void *)a[0]), 0))                                                     \
  X(osp_release, (osp_release((void *)a[0]), 0))                                                   \
  X(osp_release_unique, (osp_release_unique((void *)a[0]), 0))                                     \
  X(osprey_list_append_of, osprey_list_append_of(LIST(0), a[1], (int)a[2]))                        \
  X(osprey_list_append_take, osprey_list_append_take(LIST(0), a[1], (int)a[2]))                    \
  X(osprey_list_append_take_owned,                                                                 \
    osprey_list_append_take_owned(LIST(0), a[1], (int)a[2], (OspreyList **)a[3]))                  \
  X(osprey_list_append_take_owned_cursor,                                                          \
    osprey_list_append_take_owned_cursor(LIST(0), a[1], (OspreyList **)a[2],                       \
                                         (OspreyListAppendCursor *)a[3]))                          \
  X(osprey_list_read_chunk,                                                                        \
    osprey_list_read_chunk(LIST(0), a[1], (int64_t *)a[2], (OspreyListCursor *)a[3]))              \
  X(osprey_list_length, osprey_list_length(LIST(0)))                                               \
  X(osprey_list_in_bounds, osprey_list_in_bounds(LIST(0), a[1]))                                   \
  X(osprey_list_get, osprey_list_get(LIST(0), a[1]))                                               \
  X(osprey_list_try_get, osprey_list_try_get(LIST(0), a[1], (int64_t *)a[2]))                      \
  X(osprey_list_empty, osprey_list_empty())                                                        \
  X(osprey_list_elem_managed, osprey_list_elem_managed(LIST(0)))                                   \
  X(osprey_list_builder_new_of, osprey_list_builder_new_of((int)a[0]))                             \
  X(osprey_list_builder_push_borrowed,                                                             \
    (osprey_list_builder_push_borrowed((OspreyListBuilder *)a[0], a[1]), 0))                       \
  X(osprey_list_builder_push_of,                                                                   \
    (osprey_list_builder_push_of((OspreyListBuilder *)a[0], a[1], (int)a[2]), 0))                  \
  X(osprey_list_builder_seal, osprey_list_builder_seal((OspreyListBuilder *)a[0]))                 \
  X(osp_prof_boot, (osp_prof_boot(), 0))                                                           \
  X(osp_mem_boot, (osp_mem_boot(), 0))                                                             \
  X(osp_strlen, osp_strlen(TEXT(0)))                                                               \
  X(osp_string_compare, osp_string_compare(TEXT(0), TEXT(1)))                                      \
  X(osp_string_concat, osp_string_concat(TEXT(0), TEXT(1)))                                        \
  X(osp_string_concat_parts, osp_string_concat_parts(a[0], (const char *const *)a[1]))             \
  X(sprintf_i64, sprintf((char *)a[0], TEXT(1), (long long)a[2]))                                  \
  OWNERSHIP_ENTRY_POINT(X)
// `osp_reuse` exists only where references are counted [MEM-REUSE-RULE].
#ifdef RUNTIME_TABLE_OWNERSHIP
#define OWNERSHIP_ENTRY_POINT(X) X(osp_ownership_free, (osp_ownership_free((void *)a[0]), 0))
#else
#define OWNERSHIP_ENTRY_POINT(X) X(osp_reuse, (int64_t)osp_reuse((void *)a[0], a[1], a[2]))
#endif

// Only a block that can have children is cleared, so only its words are zero.
static int64_t tagged(int64_t size, int64_t layout) {
  char *memory = osp_alloc_tagged(size, layout);
  return layout & 255 ? (int64_t)memory : filled(memory, size);
}

#define DEFINE(name, made)                                                                         \
  static int64_t call_##name(const int64_t *a) {                                                   \
    (void)a;                                                                                       \
    return (int64_t)(made);                                                                        \
  }
ENTRY_POINTS(DEFINE)

typedef struct {
  const char *name;
  int64_t (*call)(const int64_t *);
  size_t steps;
} EntryPoint;
#define ROW(name, made) {#name, call_##name, 0},
static EntryPoint entry_points[] = {ENTRY_POINTS(ROW)};
enum { ENTRY_POINT_COUNT = sizeof entry_points / sizeof *entry_points };

static void take_call(void) {
  char *name = strtok(NULL, " ");
  int64_t arguments[4] = {0};
  size_t given = 0;
  char *token = strtok(NULL, " ");
  for (; token && strcmp(token, "=") != 0; token = strtok(NULL, " ")) {
    if (given < 4) arguments[given++] = word(token);
  }
  for (size_t i = 0; i < ENTRY_POINT_COUNT; i++) {
    if (strcmp(entry_points[i].name, name) != 0) continue;
    int64_t got = entry_points[i].call(arguments);
    entry_points[i].steps++;
    answer(strtok(NULL, " "), got);
    return;
  }
  differ("an entry point this program does not know", 0, 0);
}

static void take_store(void) {
  size_t size = strtoul(strtok(NULL, " "), NULL, 10);
  int64_t value = word(strtok(NULL, " "));
  memcpy((void *)word(strtok(NULL, " ")), &value, size);
}

static void take_load(void) {
  int64_t got = 0;
  size_t size = strtoul(strtok(NULL, " "), NULL, 10);
  memcpy(&got, (void *)word(strtok(NULL, " ")), size);
  strtok(NULL, " ");
  answer(strtok(NULL, " "), got);
}

static void take_stack(void) {
  long named = strtol(strtok(NULL, " "), NULL, 10);
  long size = strtol(strtok(NULL, " "), NULL, 10);
  char *memory = malloc((size_t)size);
  if (!memory || stack_count == WORDS) differ("room for a stack slot", size, 0);
  fill(memory, size);
  stacks[stack_count++] = blocks[named] = memory;
  if (named >= named_count) named_count = named + 1;
}

// Two hexadecimal digits a byte, as `bytes` and `text` lines give a string.
static size_t bytes_of(const char *digits, char *into) {
  size_t count = 0;
  for (; digits && digits[0] && digits[1]; digits += 2) {
    const char pair[3] = {digits[0], digits[1], 0};
    into[count++] = (char)strtoul(pair, NULL, 16);
  }
  into[count] = 0;
  return count;
}

static void take_text(void) {
  long named = strtol(strtok(NULL, " "), NULL, 10);
  static char room[LINE];
  size_t count = bytes_of(strtok(NULL, " "), room);
  free(texts[named]);
  texts[named] = malloc(count + 1);
  if (!texts[named]) differ("room for a text", (int64_t)count, 0);
  memcpy(texts[named], room, count + 1);
}

static void check_bytes(void) {
  const char *held = (const char *)word(strtok(NULL, " "));
  static char wanted[LINE];
  size_t count = bytes_of(strtok(NULL, " "), wanted);
  if (strlen(held) != count) differ("the length of a string", (int64_t)count, (int64_t)strlen(held));
  if (memcmp(held, wanted, count) != 0) differ("the bytes of a string", 0, memcmp(held, wanted, count));
}

static int32_t count_of(const char *block) {
  OspArcHdr *header = arc_lookup_body((uintptr_t)block);
  return header ? header->rc : 0;
}

static size_t find(const Held *held, size_t count, const char *address) {
  size_t at = 0;
  while (at < count && blocks[held[at].block] != address) at++;
  return at;
}

// Every block of the last step that is gone by now was given back to libc.
static void check_dead(const Held *now, size_t now_count) {
  for (size_t i = 0; i < live_count; i++) {
    const char *address = blocks[live[i].block];
    if (find(now, now_count, address) < now_count) continue; // the same block, still live
    if (!__asan_address_is_poisoned(address)) differ("the count of a freed block", 0, count_of(address));
  }
}

static void check_live(void) {
  static Held now[WORDS];
  size_t count = 0;
  for (char *token = strtok(NULL, " "); token; token = strtok(NULL, " ")) {
    const char *at = token;
    long named = number(&at), held = number(&at);
    if (count == WORDS) differ("room for live blocks", WORDS, 0);
    if (!blocks[named]) differ("a block without an address", named, 0);
    if (find(now, count, blocks[named]) < count) differ("a block of its own", named, 0);
    if (count_of(blocks[named]) != held) differ("a reference count", held, count_of(blocks[named]));
    now[count++] = (Held){named, held};
  }
  check_dead(now, count);
  memcpy(live, now, count * sizeof *now);
  live_count = count;
  if (count_of(canary) != 1) differ("a read of memory nobody wrote", 1, count_of(canary));
}

static void begin(void) {
  strncpy(script, strtok(NULL, "\n"), sizeof script - 1);
  memset(blocks, 0, sizeof blocks);
  named_count = 0;
  memset(slots, 0, sizeof slots);
  live_count = 0;
  base = osp_arc_live_objects();
}

// The script gave everything back, so the runtime holds what it held before.
static void end(void) {
  const char *left = strtok(NULL, " ");
  if (left[0] == '0' && osp_arc_live_objects() != base) {
    differ("blocks left over", 0, (int64_t)(osp_arc_live_objects() - base));
  }
  while (stack_count) free(stacks[--stack_count]);
}

static const struct {
  const char *name;
  void (*take)(void);
} kinds[] = {{"call", take_call},   {"live", check_live}, {"store", take_store}, {"load", take_load},
             {"stack", take_stack}, {"text", take_text},  {"bytes", check_bytes}, {"begin", begin},
             {"end", end}};

static void take_line(void) {
  strncpy(shown, line, sizeof shown - 1);
  const char *kind = strtok(line, " ");
  for (size_t i = 0; i < sizeof kinds / sizeof *kinds; i++) {
    if (kind && strcmp(kinds[i].name, kind) == 0) {
      kinds[i].take();
      return;
    }
  }
  differ("a line this program does not know", 0, 0);
}

int main(void) {
  __asan_set_death_callback(where);
  canary = osp_alloc_tagged(8, 0);
  (void)osprey_list_empty();
  while (fgets(line, sizeof line, stdin)) {
    line_number++;
    line[strcspn(line, "\n")] = 0;
    if (line[0] == '#') puts(line + 2);
    else take_line();
  }
  for (size_t i = 0; i < ENTRY_POINT_COUNT; i++) {
    printf("ran %s %zu\n", entry_points[i].name, entry_points[i].steps);
  }
  return 0;
}
