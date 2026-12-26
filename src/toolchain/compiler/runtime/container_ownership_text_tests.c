// The values and keys of the container ownership suite, and what the text
// operations answer: a string of its own, or none [BUILTIN-STRING-TRANSFORM]
// [GC-ARC-PERCEUS]. A caller frees every answer, so an operation that handed
// back its argument would have it freed twice.
#include "container_ownership_tests.h"

#include "string_runtime.h"

void arm_exact_counts(void) {
  CHECK(setenv("OSPREY_ARC_DEBUG", "1", 1) == 0 && setenv("OSPREY_SCRIBBLE_FREES", "1", 1) == 0);
  osp_mem_boot();
}

static char *owned(const char *text, size_t length) {
  char *out = osp_alloc_string(length + 1);
  CHECK(out != NULL);
  memcpy(out, text, length);
  out[length] = '\0';
  return out;
}

char *spelled(int64_t number) {
  char text[32];
  return owned(text, (size_t)snprintf(text, sizeof text, "value %lld", (long long)number));
}

int spells(const char *text, int64_t number) {
  char want[32];
  (void)snprintf(want, sizeof want, "value %lld", (long long)number);
  return rc_of(text) > 0 && strcmp(text, want) == 0;
}

// --- keys that share a hash ---------------------------------------------------
#define GROUPS 64
#define BLOCK 6
#define KEY_BYTES (3 + 2 * BLOCK)
#define SEEN ((size_t)1 << 18)

// FNV-1a, the hash of a string key, from the state `h` [TYPE-MAP].
static uint32_t fnv(uint32_t h, const char *bytes, size_t n) {
  for (size_t i = 0; i < n; i++) h = (h ^ (unsigned char)bytes[i]) * 0x01000193u;
  return h;
}

static void block_text(uint32_t number, char out[BLOCK]) {
  uint64_t bits = (number + UINT64_C(1)) * 0x9e3779b97f4a7c15ULL >> 20; // every character moves with the number
  for (int i = 0; i < BLOCK; i++, bits >>= 6) out[i] = (char)('0' + (bits & 63));
}

// Two blocks that take FNV-1a from `state` to one state, which is returned: by
// the birthday bound a pair turns up after some 2^16 of them.
static uint32_t colliding_blocks(uint32_t state, char a[BLOCK], char b[BLOCK]) {
  static uint32_t seen[SEEN]; // a block's number plus one, by its hash
  memset(seen, 0, sizeof seen);
  for (uint32_t number = 0;; number++) {
    block_text(number, b);
    uint32_t h = fnv(state, b, BLOCK);
    size_t at = h & (SEEN - 1);
    for (; seen[at] != 0; at = (at + 1) & (SEEN - 1)) {
      block_text(seen[at] - 1, a);
      if (fnv(state, a, BLOCK) == h) return h;
    }
    CHECK(number < SEEN - 1);
    seen[at] = number + 1;
  }
}

// Two colliding choices for each of two blocks make four strings of one hash
// (Joux, "Multicollisions in iterated hash functions", CRYPTO 2004).
char *colliding_string(int key) {
  static char blocks[GROUPS][2][2][BLOCK];
  static char known[GROUPS];
  int group = key / 4;
  CHECK(group < GROUPS);
  char text[KEY_BYTES] = {'k', (char)('0' + group), ':'};
  if (!known[group]) {
    uint32_t state = fnv(0x811c9dc5u, text, 3);
    for (int i = 0; i < 2; i++) state = colliding_blocks(state, blocks[group][i][0], blocks[group][i][1]);
    known[group] = 1;
  }
  memcpy(text + 3, blocks[group][0][key & 1], BLOCK);
  memcpy(text + 3 + BLOCK, blocks[group][1][(key >> 1) & 1], BLOCK);
  return owned(text, KEY_BYTES);
}

static uint64_t inverse(uint64_t odd) {
  uint64_t x = odd;
  for (int i = 0; i < 6; i++) x *= 2 - odd * x; // Newton's iteration doubles the right bits
  return x;
}

static uint64_t unshift(uint64_t mixed, int by) {
  uint64_t x = mixed;
  for (int i = 0; i < 64; i += by) x = mixed ^ (x >> by);
  return x;
}

// An integer key's hash is the low half of splitmix64's finalizer, which can be
// run backwards: any low half with any high half is some key's.
int64_t colliding_int(int key) {
  uint32_t group = (uint32_t)key / 4;
  uint32_t hash = group < 16 ? group << 28 | 5u : group * 2654435761u; // 16 groups part only at the last level
  uint64_t k = (uint64_t)(key & 3) << 40 | hash;
  k = unshift(k, 31) * inverse(0x94d049bb133111ebULL);
  k = unshift(k, 27) * inverse(0xbf58476d1ce4e5b5ULL);
  return (int64_t)unshift(k, 30);
}

// --- text --------------------------------------------------------------------
#define TEXTS 9
#define NUMBERS 7

static char *g_texts[TEXTS]; // owned strings, and one literal at the end
static const int64_t NUMBER[NUMBERS] = {INT64_MIN, -1, 0, 1, 3, 40, INT64_MAX};
static long g_answers;

static int inside(const char *answer, const char *argument) {
  return answer >= argument && answer <= argument + osp_strlen(argument);
}

// `answer` is none, or a string with one owner that overlaps no argument; the
// arguments have the owner they had. The answer is freed, as a caller would.
static void own_or_none(char *answer) {
  for (int i = 0; i < TEXTS; i++) {
    if (answer != NULL) CHECK(!inside(answer, g_texts[i]) && !inside(g_texts[i], answer));
    if (i < TEXTS - 1) CHECK(rc_of(g_texts[i]) == 1);
  }
  if (answer == NULL) return;
  CHECK(rc_of(answer) == 1);
  g_answers++;
  size_t live = osp_arc_live_objects();
  osp_release(answer);
  CHECK(osp_arc_live_objects() == live - 1);
}

static void one_text(const char *s) {
  own_or_none(osp_string_to_upper(s));
  own_or_none(osp_string_to_lower(s));
  own_or_none(osp_string_trim(s));
  own_or_none(osp_string_trim_start(s));
  own_or_none(osp_string_trim_end(s));
  own_or_none(osp_string_reverse(s));
  own_or_none(osp_string_show(s, 0));
  own_or_none(osp_string_show(s, 1));
  own_or_none(osp_host_string_copy(s));
  own_or_none(osp_string_concat_parts(1, &s));
  own_or_none(osp_string_from_bytes(s, s ? osp_strlen(s) : 0));
  for (int i = 0; i < NUMBERS; i++) {
    own_or_none(osp_string_take(s, NUMBER[i]));
    own_or_none(osp_string_drop(s, NUMBER[i]));
    own_or_none(osp_string_repeat(s, NUMBER[i]));
    own_or_none(osp_string_from_codepoint(NUMBER[i]));
    for (int j = 0; j < NUMBERS; j++) own_or_none(osp_string_substring(s, NUMBER[i], NUMBER[j]));
  }
  if (s != NULL) own_or_none(osp_string_substring(s, 0, osp_strlen(s)));
}

static void two_texts(const char *s, const char *t) {
  const char *parts[] = {s, t, s};
  own_or_none(osp_string_concat(s, t));
  own_or_none(osp_string_concat_parts(3, parts));
  own_or_none(osp_string_pad_start(s, 40, t));
  own_or_none(osp_string_pad_end(s, 40, t));
  own_or_none(osp_string_pad_start(s, 0, t));
  own_or_none(osp_string_pad_end(s, 0, t));
}

static const char *text_at(int i) { return i < TEXTS ? g_texts[i] : NULL; }

// Every operation over every text, empty and absent ones included, with every
// pair and triple of them, and with counts from the ends of `int`.
void t_text_is_never_an_argument(void) {
  static const char *const SOURCES[TEXTS - 1] = {"", " ", "a", "ABC", "abc", "  both ends\t\n", "\xc3\xa9t\xc3\xa9", "aXbXc"};
  static char literal[] = "X";
  size_t live = osp_arc_live_objects();
  for (int i = 0; i < TEXTS - 1; i++) g_texts[i] = owned(SOURCES[i], strlen(SOURCES[i]));
  g_texts[TEXTS - 1] = literal;
  for (int i = 0; i <= TEXTS; i++) {
    one_text(text_at(i));
    for (int j = 0; j <= TEXTS; j++) {
      two_texts(text_at(i), text_at(j));
      for (int k = 0; k <= TEXTS; k++) own_or_none(osp_string_replace(text_at(i), text_at(j), text_at(k)));
    }
  }
  own_or_none(osp_float_to_string(1.5));
  own_or_none(osp_float32_to_string(1.5f));
  own_or_none(osp_float16_to_string(0x3E00));
  CHECK(g_answers > 1000);
  for (int i = 0; i < TEXTS - 1; i++) osp_release(g_texts[i]);
  CHECK(osp_arc_live_objects() == live);
}
