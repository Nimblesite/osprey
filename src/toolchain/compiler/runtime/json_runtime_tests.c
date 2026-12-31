// Assertion-driven tests for json_runtime.c — the recursive-descent parser and
// path accessors behind [BUILTIN-JSON] (docs/specs/runtime/0012-Built-InFunctions.md). Standalone link (the
// unit is self-contained C11 + pthread).
//
// The contract under test: json_parse returns a 1-based handle or an EXACT
// negative error (-1 NULL, -2 malformed, -3 trailing garbage, -4 table full);
// json_get yields a scalar's text or NULL (arrays/objects are not scalars);
// json_length counts arrays/objects or yields -1; json_free succeeds exactly
// once. Escape decoding — including \uXXXX and surrogate pairs — must produce
// exact UTF-8 bytes.
#include <assert.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "json_tests_shared.h"
#include "io_error_tests.h"
#include "json_internal.h"
#include "memory_hooks.h"
#include "string_runtime.h"
#include "test_alloc.h"

long g_checks = 0;
#define MAX_DOCS 1024 // mirrors MAX_JSON_DOCS
#define BIG_ARRAY_LEN 1000

// json_get result must equal `want`, exactly, and is caller-freed.
void expect_get(int64_t h, const char *path, const char *want) {
  char *got = json_get(h, (char *)(uintptr_t)path);
  if (want == NULL) {
    CHECK(got == NULL);
    return;
  }
  CHECK(got != NULL);
  CHECK(strcmp(got, want) == 0);
  free(got);
}

int64_t parse_ok(const char *src) {
  int64_t h = json_parse((char *)(uintptr_t)src);
  CHECK(h >= 1);
  return h;
}

// Scalars round-trip as their exact source text (numbers keep their raw
// spelling); true/false/null print canonically.
static void t_scalars(void) {
  int64_t h = parse_ok("42");
  expect_get(h, "", "42");
  expect_get(h, NULL, "42"); // NULL path means the root
  CHECK(OSP_REFUSED(json_length(h, ""), -1, "jsonLength", "the value is not an object or an array")); // scalars have no length
  CHECK(json_free(h) == 0);
  const char *nums[][2] = {{"-3.5e2", "-3.5e2"}, {"1E+5", "1E+5"},
                           {"-0.5", "-0.5"},     {"0", "0"}};
  for (unsigned i = 0; i < sizeof(nums) / sizeof(nums[0]); i++) {
    int64_t n = parse_ok(nums[i][0]);
    expect_get(n, "", nums[i][1]);
    CHECK(json_free(n) == 0);
  }
  int64_t t = parse_ok("true");
  int64_t f = parse_ok("false");
  int64_t z = parse_ok("null");
  expect_get(t, "", "true");
  expect_get(f, "", "false");
  expect_get(z, "", "null");
  CHECK(json_free(t) == 0 && json_free(f) == 0 && json_free(z) == 0);
}

// Escape decoding produces EXACT bytes: simple escapes, \uXXXX, multi-byte
// UTF-8, and a surrogate pair assembling one astral code point.
static void t_string_escapes(void) {
  int64_t h = parse_ok("{\"s\":\"a\\\"b\\\\c\\/d\\n\\t\\r\\b\\f\"}");
  expect_get(h, "s", "a\"b\\c/d\n\t\r\b\f");
  CHECK(json_free(h) == 0);
  int64_t u = parse_ok("\"\\u0041\\u00e9\\u20AC\"");
  expect_get(u, "", "A\xC3\xA9\xE2\x82\xAC"); // A, é (2B), € (3B)
  CHECK(json_free(u) == 0);
  int64_t p = parse_ok("\"\\uD83D\\uDE00\"");
  expect_get(p, "", "\xF0\x9F\x98\x80"); // 😀 via surrogate pair, 4 bytes
  CHECK(json_free(p) == 0);
  int64_t key = parse_ok("{\"\\u0041\":7}"); // escapes decode in KEYS too
  expect_get(key, "A", "7");
  CHECK(json_free(key) == 0);
}

// Path navigation: dotted keys, indexed arrays, arbitrary nesting, exact
// lengths, and NULL for everything that is absent or not a scalar.
static void t_paths_and_lengths(void) {
  int64_t h = parse_ok(" { \"a\" : { \"b\" : [ 10 , 20 , { \"c\" : \"hi\" } ] },"
                       " \"empty\" : [] , \"eobj\" : {} } ");
  expect_get(h, "a.b[2].c", "hi");
  expect_get(h, ".a.b[0]", "10"); // leading dots are tolerated
  expect_get(h, "a.b[1]", "20");
  CHECK(json_length(h, "a.b") == 3);
  CHECK(json_length(h, "") == 3);        // root object: three keys
  CHECK(json_length(h, "empty") == 0);   // empty array
  CHECK(json_length(h, "eobj") == 0);    // empty object
  CHECK(OSP_REFUSED(json_length(h, "a.b[0]"), -1, "jsonLength", "the value is not an object or an array")); // scalar
  CHECK(OSP_REFUSED(json_length(h, "missing"), -1, "jsonLength", "no such key in the document"));
  expect_get(h, "a", NULL);        // object is not a scalar
  CHECK(strcmp(osp_io_error(), "jsonGet: a: the value is an object or an array") == 0);
  expect_get(h, "a.b", NULL);      // array is not a scalar
  expect_get(h, "a.b[3]", NULL);   // index out of bounds
  expect_get(h, "a.b[-1]", NULL);  // malformed index
  expect_get(h, "a.b[x]", NULL);   // non-numeric index
  expect_get(h, "a.b[0", NULL);    // unclosed bracket
  expect_get(h, "a.missing", NULL);
  CHECK(strcmp(osp_io_error(), "jsonGet: a.missing: no such key in the document") == 0);
  expect_get(h, "a.b[0].c", NULL); // indexing into a scalar
  CHECK(json_free(h) == 0);
  int64_t deep = parse_ok("[[[[[[42]]]]]]");
  expect_get(deep, "[0][0][0][0][0][0]", "42");
  CHECK(json_free(deep) == 0);
  // A repeated member name is a rejection, not a first-wins lookup
  // [BUILTIN-JSON-LIMITS]; json_codec_tests.c pins the cases.
  CHECK(json_parse("{\"k\":1,\"k\":2}") == ERR_MALFORMED);
}

// Every malformed input maps to its EXACT error code, and no error perturbs
// later parses.
static void t_parse_errors(void) {
  CHECK(json_parse(NULL) == ERR_NULL);
  const char *bad[] = {"",       "   ",      "{",        "[1,",  "tru",
                       "fals",   "nul",      "\"open",   "{\"a\" 1}",
                       "{\"a\":}", "[1 2]",  "{1:2}",    "@",
                       // a member that is neither followed by ',' nor closed
                       "{\"a\":1 \"b\":2}", "{\"a\":1 2}", "{\"a\":1]"};
  for (unsigned i = 0; i < sizeof(bad) / sizeof(bad[0]); i++) {
    CHECK(json_parse((char *)(uintptr_t)bad[i]) == ERR_MALFORMED);
  }
  CHECK(json_parse((char *)(uintptr_t) "1 2") == ERR_TRAILING);
  CHECK(json_parse((char *)(uintptr_t) "{} []") == ERR_TRAILING);
  int64_t h = parse_ok("[3]"); // the table is intact after every rejection
  CHECK(json_length(h, "") == 1);
  CHECK(json_free(h) == 0);
}

// [BUILTIN-JSON] [BUILTIN-JSON-STRING] [BUILTIN-JSON-NUMBER] Whole-document
// rejection covers truncated tokens, containers, escapes, controls and numbers.
static void t_spec_rejections(void) {
  static const char *const bad[40] = {
    "[", "]", "{", "}", "t", "tr", "tru", "f",
    "fa", "fal", "fals", "n", "nu", "nul", "[}", "{]",
    "[1,]", "[,1]", "[1,,2]", "{,}", "{\"a\":1,}", "{\"a\":}", "{\"a\",1}", "{\"a\"::1}",
    "\"\\x\"", "\"\\v\"", "\"\\u123\"", "\"\\u12x4\"", "\"\\ud800\"", "\"\\udc00\"", "\"a\nb\"", "\"a\tb\"",
    "[01]", "[-]", "[+1]", "[.5]", "[1.]", "[1e]", "[1e+]", "[--1]"
  };
  for (size_t i = 0; i < 40; i++) CHECK(json_parse((char *)(uintptr_t)bad[i]) == ERR_MALFORMED);
}

// Handles are 1-based, sequential from the lowest free slot, and freed slots
// are reused; every invalid/double free reports -1 and frees exactly once.
static void t_handle_lifecycle(void) {
  int64_t a = json_parse((char *)(uintptr_t) "1");
  int64_t b = json_parse((char *)(uintptr_t) "2");
  CHECK(a == 1 && b == 2); // lowest free slots, in order
  expect_get(a, "", "1");
  expect_get(b, "", "2");
  CHECK(json_free(a) == 0);
  CHECK(json_free(a) == -1); // double free
  CHECK(json_get(a, (char *)(uintptr_t) "") == NULL); // freed: no scalar
  CHECK(strstr(osp_io_error(), "invalid document handle") != NULL);
  CHECK(OSP_REFUSED(json_length(a, (char *)(uintptr_t) ""), -1, "jsonLength", "invalid document handle"));
  int64_t c = json_parse((char *)(uintptr_t) "3");
  CHECK(c == 1); // freed slot 1 is reused first
  CHECK(json_free(0) == -1 && json_free(-5) == -1);
  CHECK(json_free(MAX_DOCS) == -1 && json_free(99999) == -1);
  CHECK(json_free(b) == 0 && json_free(c) == 0);
}

// The document table holds exactly MAX_DOCS-1 documents; the next parse
// reports table-full, and freeing restores capacity.
static void t_table_capacity_exact(void) {
  int64_t handles[MAX_DOCS];
  for (int64_t i = 1; i < MAX_DOCS; i++) {
    handles[i] = json_parse((char *)(uintptr_t) "0");
    CHECK(handles[i] == i);
  }
  CHECK(json_parse((char *)(uintptr_t) "0") == ERR_TABLE_FULL);
  for (int64_t i = 1; i < MAX_DOCS; i++) {
    CHECK(json_free(handles[i]) == 0);
  }
  int64_t again = parse_ok("7"); // capacity fully restored
  CHECK(again == 1);
  CHECK(json_free(again) == 0);
}

// A large flat array counts and indexes exactly.
static void t_big_array(void) {
  char *src = malloc((size_t)BIG_ARRAY_LEN * 8 + 16);
  CHECK(src != NULL);
  size_t off = 0;
  src[off++] = '[';
  for (int i = 0; i < BIG_ARRAY_LEN; i++) {
    off += (size_t)sprintf(src + off, i ? ",%d" : "%d", i);
  }
  src[off++] = ']';
  src[off] = '\0';
  int64_t h = parse_ok(src);
  CHECK(json_length(h, "") == BIG_ARRAY_LEN);
  expect_get(h, "[0]", "0");
  expect_get(h, "[999]", "999");
  expect_get(h, "[500]", "500");
  CHECK(json_free(h) == 0);
  free(src);
}

// Deep enough to run PAST the last allocation either operation makes, which is
// what `survived` below asserts. A sweep that never gets past the allocator
// proves the arms it reached and silently says nothing about the rest.
#define ALLOC_SWEEP_DEPTH 300

// Every construct the parser allocates for, in one document: nested objects
// and arrays, each scalar kind, an escape run, and a surrogate pair.
#define ALLOC_SWEEP_DOC                                                        \
  "{\"a\":[1,2.5,-3e4,true,false,null,\"\\u00e9\\ud83d\\ude00\\t\\\\\"],"      \
  "\"b\":{\"c\":{\"d\":[{\"e\":\"f\"}]}},\"g\":\"h\","                        \
  "\"long\":\"past the sixteen byte initial string buffer, twice over\"}"

// Failing the Nth allocation of a parse must produce the DOCUMENTED rejection
// — never a handle onto a half-built document, never a crash. Every
// `if (!p) { free(...); ok = false; return NULL; }` arm in this parser is a
// real contract, and no input can reach one: they exist for the day the
// allocator says no. [BUILTIN-JSON]
static void t_parse_survives_every_allocation_failure(void) {
  // The parser's very first allocation failing is the same rejection as
  // malformed input, not a different one: no input distinguishes them, so
  // neither may the caller.
  osp_alloc_fail_next();
  CHECK(json_parse((char *)(uintptr_t) "{\"k\":\"v\"}") == ERR_MALFORMED);
  osp_alloc_fail_off();
  long refused = 0;
  long survived = 0;
  const long live_before = osp_alloc_live();
  for (long nth = 0; nth < ALLOC_SWEEP_DEPTH; nth++) {
    osp_alloc_fail_after(nth);
    int64_t handle = json_parse((char *)(uintptr_t)ALLOC_SWEEP_DOC);
    osp_alloc_fail_off();
    if (handle >= 1) {
      survived++;
      // A parse that survived is WHOLE: the same document as an unfailed one.
      expect_get(handle, "b.c.d[0].e", "f");
      expect_get(handle, "a[3]", "true");
      CHECK(json_length(handle, "a") == 7);
      CHECK(json_free(handle) == 0);
      continue;
    }
    refused++;
    CHECK(handle == ERR_MALFORMED); // not -1, -3 or -4: the parse ran and failed
  }
  CHECK(refused > 0); // the sweep really did reach the allocator
  CHECK(survived > 0); // ...and ran past the last allocation the parse makes
  // An abandoned parse must free everything it built. Leaking the half-tree
  // instead is the other way to fail this contract, and it is invisible to a
  // return value.
  CHECK(osp_alloc_live() == live_before);
}

static int64_t g_swept_doc;
static long g_refused_at;

static void refuse_at(void) { osp_alloc_fail_after(g_refused_at); }

static void get_swept(void) {
  char *got = json_get(g_swept_doc, (char *)(uintptr_t) "a[0]");
  _exit(got != NULL && strcmp(got, "1") == 0 ? 0 : 1);
}

// The same sweep over the accessors. A get that cannot allocate its result ends
// the run by name: NULL would say the key is missing [MEM-REFUSED-STOP]. One
// that answers at all must be byte-exact, because a truncated scalar is
// indistinguishable from a shorter one in the document.
static void t_accessors_survive_every_allocation_failure(void) {
  int64_t handle = parse_ok(ALLOC_SWEEP_DOC);
  g_swept_doc = handle;
  long refused = 0;
  long survived = 0;
  const long live_before = osp_alloc_live();
  for (long nth = 0; nth < ALLOC_SWEEP_DEPTH; nth++) {
    g_refused_at = nth;
    if (osp_child_refusal_names(refuse_at, get_swept,
                                "osprey: allocation refused: jsonGet request_bytes=2")) {
      refused++;
      continue;
    }
    osp_alloc_fail_after(nth);
    char *got = json_get(handle, (char *)(uintptr_t) "a[0]");
    osp_alloc_fail_off();
    CHECK(got != NULL);
    survived++;
    CHECK(strcmp(got, "1") == 0);
    free(got);
    // Counting never allocates, so it must answer through a failed allocation.
    osp_alloc_fail_after(nth);
    int64_t length = json_length(handle, (char *)(uintptr_t) "a");
    osp_alloc_fail_off();
    CHECK(length == 7);
  }
  CHECK(refused > 0);
  CHECK(survived > 0);
  CHECK(osp_alloc_live() == live_before);
  CHECK(json_free(handle) == 0);
  CHECK(osp_alloc_live() < live_before); // ...and the document really is gone
}

// [PORT-STRING-NUL-KEYS] Isolate arena identity before the native String ABI admits NUL.
// Parsing establishes lengths, then mutation supplies NUL without removing its guard.
static void t_nul_arena_keys_keep_identity(void) {
  int64_t status = 0;
  JDoc *doc = json_parse_doc("{\"aXb\":1,\"aYc\":2,\"aZb\":3,\"a\":4}", "test", true, &status);
  CHECK(doc != NULL);
  for (size_t i = 1; i <= 3; i++) doc->text.data[doc->nodes[i].key + 1] = '\0';
  size_t pending[] = {1, 2, 3, 4};
  size_t used = 4;
  CHECK(json_last_wins(doc, pending, &used, 0));
  CHECK(used == 3); // a\0b, a\0c and a are distinct; repeated a\0b keeps its last value.
  CHECK(pending[0] == 3 && pending[1] == 2 && pending[2] == 4);
  json_doc_free(doc);
}

// GC must retain length through table growth and a sweep; ARC must release all roots.

// Read-only string inspection must be safe while the owner invokes a finalizer.

char *owned_bytes(const char *bytes, size_t n) {
  char *text = osp_alloc_tagged((int64_t)(n + 1), OSP_MEM_STRING);
  CHECK(text != NULL); memcpy(text, bytes, n + 1); return text;
}
void check_text(char *text, const char *want, size_t n) {
  CHECK(text != NULL); CHECK(osp_strlen(text) == (int64_t)n);
  CHECK(memcmp(text, want, n + 1) == 0); osp_release(text);
}
// [PORT-STRING-NUL-JSON] The Python codec must carry complete decoded spans.
static void t_python_json_nul_round_trip(void) {
  char wire[] = "{\"a\\u0000b\":\"first\",\"a\":\"head\",\"a\\u0000c\":\"\\u0000tail\","
                "\"a\\u0000b\":\"head\\u0000\\u0000é😀\"}";
  CHECK(json_decode_open(wire) == ERR_MALFORMED && json_parse(wire) == ERR_MALFORMED);
  int64_t h = json_decode_python_open(wire);
  CHECK(h > 0);
  CHECK(json_node_first(h, 0) == 1 && json_node_end(h, 0) == 4);
  check_text(json_node_key(h, 1), "a\0b", 3);
  check_text(json_node_key(h, 2), "a", 1);
  check_text(json_node_key(h, 3), "a\0c", 3);
  char *text = json_node_text(h, 1);
  check_text(json_node_text(h, 2), "head", 4);
  check_text(json_node_text(h, 3), "\0tail", 5);
  CHECK(json_decode_close(h) == 0);
  int64_t w = json_writer_open();
  CHECK(w > 0 && json_write_string(w, text) == 0);
  char *encoded = json_writer_close(w);
  CHECK(encoded && strcmp(encoded, "\"head\\u0000\\u0000é😀\"") == 0);
  h = json_decode_python_open(encoded);
  CHECK(h > 0 && json_decode_close(h) == 0);
  free(encoded);
  check_text(text, "head\0\0é😀", 12);
}

static void t_json_rejects_raw_nul(void) {
  char *suffix = owned_bytes("{}\0true", 7);
  char *inside = owned_bytes("\"a\0b\"", 5);
  CHECK(json_decode_python_open(suffix) == ERR_MALFORMED);
  CHECK(json_decode_open(suffix) == ERR_MALFORMED);
  CHECK(json_parse(suffix) == ERR_MALFORMED);
  CHECK(json_decode_python_open(inside) == ERR_MALFORMED);
  CHECK(strcmp(osp_io_error(), "jsonDecode: byte 2: unescaped NUL in string") == 0);
  char *wide = owned_bytes("\0{}", 3);
  CHECK(json_decode_python_open(wide) == ERR_MALFORMED);
  CHECK(strcmp(osp_io_error(), "jsonDecode: byte 0: truncated wide JSON encoding") == 0);
  osp_release(wide);
  osp_release(inside);
  osp_release(suffix);
}

// [BUILTIN-JSON-TYPED] Python's decoder accepts the three non-finite float
// spellings -- NaN, Infinity and -Infinity -- wherever a value may appear.
// JSON has no such number, so a plain decode rejects all three. A near miss
// must not be mistaken for one: the word is compared in full, and anything
// left over is trailing text.
static void t_python_json_non_finite_numbers(void) {
  const char *words[] = {"NaN", "Infinity", "-Infinity"};
  const char *bad[] = {"Nab", "Infinit", "-Inf", "N", "I", "-I", "nan", "infinity"};
  int64_t h = json_decode_python_open("[1.5]");
  CHECK(h > 0);
  const int64_t float_kind = json_node_kind(h, 1);
  CHECK(json_decode_close(h) == 0);
  for (size_t i = 0; i < sizeof(words) / sizeof(words[0]); i++) {
    h = json_decode_python_open((char *)(uintptr_t)words[i]);
    CHECK(h > 0 && json_node_kind(h, 0) == float_kind);
    double v = json_node_float(h, 0);
    bool matches = i == 0   ? isnan(v)
                   : i == 1 ? (isinf(v) && v > 0)
                            : (isinf(v) && v < 0);
    CHECK(matches && json_node_int(h, 0) == 0); // never an integer
    CHECK(json_decode_close(h) == 0);
  }
  // The same spellings as array elements and as object values, mixed with a
  // finite number so the surrounding grammar is exercised too.
  h = json_decode_python_open("[NaN, Infinity, -Infinity, 1.5]");
  CHECK(h > 0 && json_node_first(h, 0) == 1 && json_node_end(h, 0) == 5);
  CHECK(isnan(json_node_float(h, 1)));
  CHECK(isinf(json_node_float(h, 2)) && json_node_float(h, 2) > 0);
  CHECK(isinf(json_node_float(h, 3)) && json_node_float(h, 3) < 0);
  CHECK(json_node_float(h, 4) == 1.5 && json_node_kind(h, 4) == float_kind);
  CHECK(json_decode_close(h) == 0);
  h = json_decode_python_open("{\"a\":NaN,\"b\":Infinity,\"c\":-Infinity,\"d\":1.5}");
  CHECK(h > 0 && json_node_first(h, 0) == 1 && json_node_end(h, 0) == 5);
  const char *keys[] = {"a", "b", "c", "d"};
  for (size_t i = 0; i < 4; i++) check_text(json_node_key(h, (int64_t)i + 1), keys[i], 1);
  CHECK(isnan(json_node_float(h, 1)));
  CHECK(isinf(json_node_float(h, 2)) && json_node_float(h, 2) > 0);
  CHECK(isinf(json_node_float(h, 3)) && json_node_float(h, 3) < 0);
  CHECK(json_node_float(h, 4) == 1.5);
  CHECK(json_decode_close(h) == 0);
  // Near misses: a truncated word is malformed, and a word with text after it
  // is a complete value followed by trailing garbage.
  for (size_t i = 0; i < sizeof(bad) / sizeof(bad[0]); i++) {
    CHECK(json_decode_python_open((char *)(uintptr_t)bad[i]) == ERR_MALFORMED);
  }
  CHECK(strcmp(osp_io_error(), "jsonDecode: byte 0: unexpected character") == 0);
  CHECK(json_decode_python_open("[Nab]") == ERR_MALFORMED);
  CHECK(json_decode_python_open("{\"a\":Infinit}") == ERR_MALFORMED);
  CHECK(json_decode_python_open("[NaNx]") == ERR_MALFORMED);
  const char *trailing[] = {"NaNx", "Infinityy", "-Infinityy"};
  for (size_t i = 0; i < sizeof(trailing) / sizeof(trailing[0]); i++) {
    CHECK(json_decode_python_open((char *)(uintptr_t)trailing[i]) == ERR_TRAILING);
  }
  // Without Python mode the words are not numbers at all.
  for (size_t i = 0; i < sizeof(words) / sizeof(words[0]); i++) {
    CHECK(json_decode_open((char *)(uintptr_t)words[i]) == ERR_MALFORMED);
    CHECK(json_parse((char *)(uintptr_t)words[i]) == ERR_MALFORMED);
  }
  CHECK(json_decode_open("[NaN, Infinity, -Infinity]") == ERR_MALFORMED);
  CHECK(json_parse("{\"a\":-Infinity}") == ERR_MALFORMED);
}

// A \u escape is four HEX digits. Decoding a non-hex digit as zero accepted
// "\uZZZZ" as U+0000 — malformed input turned into an embedded NUL that
// truncates the string the caller reads back, with no error anywhere.
typedef struct {
  const char *flag;
  void (*run)(void);
} suite_entry;

// argv[1] runs exactly the entries its flag tags, in table order; a NULL
// flag runs every entry, before this file's own suites below.
static const suite_entry suites[] = {
    {"--python-json-nul", t_python_json_nul_round_trip},
    {"--python-json-nul", t_python_json_non_finite_numbers},
    {"--python-json-nul", t_json_rejects_raw_nul},
    {"--owned-text", t_owned_text_preserves_nul_cursor_bounds},
    {"--owned-text", t_owned_text_survives_collection_and_growth},
    {"--owned-finalizer", t_owned_text_finalizer_reads_do_not_deadlock},
    {"--nul-arena", t_nul_arena_keys_keep_identity},
    {"--owned-operations", t_owned_text_search_and_slices},
    {"--owned-operations", t_owned_text_trim_and_lists},
    {"--owned-operations", t_bounded_search_exhaustive},
    {"--owned-operations", t_bounded_search_permutations},
    {"--owned-operations", t_bounded_search_long_repetitions},
};
#define SUITE_COUNT (sizeof(suites) / sizeof(suites[0]))

static void run_suites(const char *flag) {
  for (size_t i = 0; i < SUITE_COUNT; i++) {
    if (flag == NULL || strcmp(suites[i].flag, flag) == 0)
      suites[i].run();
  }
}

int main(int argc, char **argv) {
  for (size_t i = 0; argc == 2 && i < SUITE_COUNT; i++) {
    if (strcmp(suites[i].flag, argv[1]) == 0) {
      run_suites(argv[1]);
      return 0;
    }
  }
  CHECK(argc == 1);
  run_suites(NULL);
  t_scalars();
  t_string_escapes();
  t_paths_and_lengths();
  t_parse_errors();
  t_spec_rejections();
  t_handle_lifecycle();
  t_table_capacity_exact();
  t_big_array();
  t_string_grammar_rejects_everything_outside_it();
  t_number_grammar();
  t_codec();
  t_parse_survives_every_allocation_failure();
  t_accessors_survive_every_allocation_failure();
  printf("[ok] json_runtime: %ld assertions\n", g_checks);
  return 0;
}
