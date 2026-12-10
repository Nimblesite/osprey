// Spec matrices for the byte-level string builtins of string_runtime.c:
// inspection and search [BUILTIN-STRING-INSPECTION] [BUILTIN-STRING-SEARCH]
// [BUILTIN-STRING-LENGTH] [BUILTIN-STRING-ISEMPTY], substrings
// [BUILTIN-STRING-SUBSTRINGS] [BUILTIN-STRING-TAKE] [BUILTIN-STRING-DROP],
// transformation [BUILTIN-STRING-TRANSFORM] [BUILTIN-STRING-TOUPPERCASE]
// [BUILTIN-STRING-TRIMSTART] [BUILTIN-STRING-TRIMEND] [BUILTIN-STRING-REPLACE]
// [BUILTIN-STRING-REPEAT] [BUILTIN-STRING-PADSTART] [BUILTIN-STRING-PADEND],
// the quoted print form [BUILTIN-PRINT-FORM], and the embedded-NUL byte-extent
// rule [PORT-STRING-NUL-OPERATIONS]. Part of the string_runtime suite.

#include "string_tests_shared.h"

/* ---------- inspection and search ---------- */

/* One row of a two-string predicate table: fn(s, arg) must answer want. */
typedef struct { const char *s; const char *arg; int64_t want; } pair_row;

static void check_pairs(int64_t (*fn)(const char *, const char *), const pair_row *rows, size_t n) {
    for (size_t i = 0; i < n; i++) assert(fn(rows[i].s, rows[i].arg) == rows[i].want);
}

/* [BUILTIN-STRING-LENGTH] [BUILTIN-STRING-ISEMPTY] [BUILTIN-STRING-BYTELENGTH]:
   bytes, never codepoints, over UTF-8 and invalid bytes; the three spellings
   agree and NULL is the empty string. */
void test_length_matrix(void) {
    static const struct { const char *s; int64_t n; } lens[] = {
        {"", 0}, {"a", 1}, {"ab", 2}, {"h\xc3\xa9", 3}, {"\xe4\xb8\x96", 3}, {"\xf0\x9f\x98\x80", 4},
        {"\xff", 1}, {"\xff\xff\xff", 3}, {"a\nb\tc", 5}, {"1234567890", 10}, {NULL, 0}, {" ", 1},
        {"a\xc3\xa9\xe4\xb8\x96\xf0\x9f\x98\x80", 10}, {"\x01\x7f", 2},
    };
    for (size_t i = 0; i < sizeof lens / sizeof lens[0]; i++) {
        const char *s = lens[i].s;
        assert(osp_strlen(s) == lens[i].n);
        assert(osp_string_byte_length(s) == lens[i].n);
        assert(osp_string_is_empty(s) == (lens[i].n == 0));
    }
}

/* [BUILTIN-STRING-STARTSWITH] [BUILTIN-STRING-ENDSWITH] [BUILTIN-STRING-CONTAINS]
   [BUILTIN-STRING-INDEXOF]: raw byte comparison over ASCII, multi-byte UTF-8
   and invalid bytes; an empty needle matches everywhere at 0; a needle longer
   than s never matches; the first occurrence wins; case is never folded. */
void test_search_matrix(void) {
    static const pair_row sw[] = {
        {"", "", 1}, {"a", "a", 1}, {"a", "ab", 0}, {"abc", "abc", 1}, {"abc", "abd", 0},
        {"abc", "", 1}, {"Abc", "A", 1}, {"Abc", "a", 0}, {"aaa", "aa", 1}, {"baa", "aa", 0},
        {"\xc3\xa9x", "\xc3", 1}, {"\xc3\xa9x", "\xa9", 0}, {"\xff\xfe", "\xff", 1},
        {"\xff", "\xff\xff", 0}, {"GET /api/users", "GET ", 1}, {"GET /api/users", "get ", 0},
        {"x", "x", 1}, {"x", "", 1}, {NULL, "a", 0}, {"a", NULL, 0}, {"image.png", "image", 1},
    };
    static const pair_row ew[] = {
        {"", "", 1}, {"a", "a", 1}, {"a", "ba", 0}, {"abc", "abc", 1}, {"abc", "xbc", 0},
        {"abc", "", 1}, {"Abc", "bc", 1}, {"Abc", "bC", 0}, {"aaa", "aa", 1}, {"aab", "aa", 0},
        {"x\xc3\xa9", "\xa9", 1}, {"x\xc3\xa9", "\xc3", 0}, {"\xff\xfe", "\xfe", 1},
        {"\xfe", "\xff\xfe", 0}, {"image.png", ".png", 1}, {"image.png", ".PNG", 0},
        {"x", "x", 1}, {"x", "", 1}, {NULL, "a", 0}, {"a", NULL, 0}, {"image.png", "png", 1},
    };
    static const pair_row io[] = {
        {"", "", 0}, {"", "a", -1}, {"a", "", 0}, {"a", "a", 0}, {"a", "b", -1}, {"abc", "abc", 0},
        {"abc", "c", 2}, {"abc", "b", 1}, {"aaaa", "aa", 0}, {"abab", "ab", 0}, {"abab", "ba", 1},
        {"x\xc3\xa9y", "\xc3\xa9", 1}, {"x\xc3\xa9y", "y", 3}, {"\xff\x80\xff", "\x80\xff", 1},
        {"a.b.c", ".", 1}, {"a.b.c", "..", -1}, {"hello world", "world", 6}, {"hello", "lo", 3},
        {"banana", "ana", 1}, {"banana", "na", 2}, {"abcabc", "abc", 0}, {"abc", "abcd", -1},
        {NULL, "a", -1}, {"a", NULL, -1}, {NULL, NULL, -1}, {"a", "aa", -1}, { "\xff\x80", "\x80\xff", -1 },
    };
    check_pairs(osp_string_starts_with, sw, sizeof sw / sizeof sw[0]);
    check_pairs(osp_string_ends_with, ew, sizeof ew / sizeof ew[0]);
    check_pairs(osp_string_index_of, io, sizeof io / sizeof io[0]);
    for (size_t i = 0; i < sizeof io / sizeof io[0]; i++)  /* contains folds to index_of >= 0 */
        assert((osp_string_index_of(io[i].s, io[i].arg) >= 0) == (io[i].want >= 0));
}

/* ---------- substrings ---------- */

/* One (string, count) row: take yields `head`, drop yields `tail`. */
typedef struct { const char *in; int64_t n; const char *head; const char *tail; } cut_row;

/* [BUILTIN-STRING-TAKE] [BUILTIN-STRING-DROP]: n <= 0 gives "" / s; n >= length
   gives s / ""; a count inside a multi-byte character, or on a continuation
   byte, includes that character on BOTH sides so take + drop == s; NULL is
   the empty string. */
void test_take_drop_matrix(void) {
    static const cut_row rows[] = {
        {"hello", INT64_MIN, "", "hello"}, {"hello", -1, "", "hello"}, {"hello", 0, "", "hello"},
        {"hello", 1, "h", "ello"}, {"hello", 4, "hell", "o"}, {"hello", 5, "hello", ""},
        {"hello", 6, "hello", ""}, {"hello", INT64_MAX, "hello", ""}, {"", 0, "", ""},
        {"", 7, "", ""}, {"", -7, "", ""}, {NULL, 3, "", ""}, {NULL, -3, "", ""},
        {"\xc3\xa9", 1, "\xc3\xa9", ""}, {"\xc3\xa9x", 1, "\xc3\xa9", "x"},
        {"\xc3\xa9x", 2, "\xc3\xa9", "x"}, {"\xc3\xa9x", 3, "\xc3\xa9x", ""},
        {"a\xe4\xb8\x96", 2, "a\xe4\xb8\x96", ""}, {"a\xe4\xb8\x96", 3, "a\xe4\xb8\x96", ""},
        {"a\xf0\x9f\x98\x80" "b", 2, "a\xf0\x9f\x98\x80", "b"}, {"a\xf0\x9f\x98\x80" "b", 5, "a\xf0\x9f\x98\x80", "b"},
        {"a\xf0\x9f\x98\x80" "b", 6, "a\xf0\x9f\x98\x80" "b", ""}, {"\xff\xfe", 1, "\xff", "\xfe"},
        {"a\x80" "b", 1, "a\x80", "b"}, {"a\x80" "b", 2, "a\x80", "b"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        text_is(osp_string_take(rows[i].in, rows[i].n), rows[i].head);
        text_is(osp_string_drop(rows[i].in, rows[i].n), rows[i].tail);
    }
}

/* One (string, start, end) row; a NULL `want` is the Error contract. */
typedef struct { const char *in; int64_t start, end; const char *want; } sub_row;

/* [BUILTIN-STRING-SUBSTRING]: the bytes in [start, end) exactly, even when a
   bound splits a character; Error for start < 0, end > length or start > end,
   at the int64 limits too; NULL input is an Error. */
void test_substring_matrix(void) {
    static const sub_row rows[] = {
        {"hello", 0, 5, "hello"}, {"hello", 1, 4, "ell"}, {"hello", 0, 0, ""}, {"hello", 5, 5, ""},
        {"hello", 3, 3, ""}, {"hello", -1, 3, NULL}, {"hello", 0, 6, NULL}, {"hello", 4, 2, NULL},
        {"hello", INT64_MIN, 1, NULL}, {"hello", 0, INT64_MAX, NULL}, {"hello", INT64_MAX, INT64_MAX, NULL},
        {"hello", INT64_MAX, INT64_MIN, NULL}, {"", 0, 0, ""}, {"", 0, 1, NULL}, {"", -1, 0, NULL},
        {"", INT64_MIN, 0, NULL}, {NULL, 0, 0, NULL}, {NULL, 0, INT64_MAX, NULL},
        {"h\xc3\xa9llo", 1, 3, "\xc3\xa9"}, {"h\xc3\xa9llo", 1, 2, "\xc3"}, {"\xff\x80", 1, 2, "\x80"},
        {"abc", 0, INT64_MAX - 1, NULL}, {"abc", 1, INT64_MIN, NULL},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *out = osp_string_substring(rows[i].in, rows[i].start, rows[i].end);
        if (rows[i].want == NULL) assert(out == NULL);
        else text_is(out, rows[i].want);
    }
}

/* ---------- transformation ---------- */

/* [BUILTIN-STRING-TOUPPERCASE] [BUILTIN-STRING-TOLOWERCASE]: every ASCII
   letter folds, in both directions; digits, punctuation, spaces and UTF-8
   bytes are copied unchanged. */
void test_case_ascii_matrix(void) {
    static const struct { const char *in; const char *up; const char *low; } rows[] = {
        {"hello", "HELLO", "hello"}, {"HELLO", "HELLO", "hello"}, {"AbC", "ABC", "abc"},
        {"abcdefghijklmnopqrstuvwxyz", "ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz"},
        {"ZYXWVUTSRQPONMLKJIHGFEDCBA", "ZYXWVUTSRQPONMLKJIHGFEDCBA", "zyxwvutsrqponmlkjihgfedcba"},
        {"0123456789", "0123456789", "0123456789"}, {"!@#$%^&*()_+-=[]{};':\",./<>?", "!@#$%^&*()_+-=[]{};':\",./<>?",
         "!@#$%^&*()_+-=[]{};':\",./<>?"},
        {"a b\tc\nd", "A B\tC\nD", "a b\tc\nd"}, {"h\xc3\xa9llo", "H\xc3\xa9LLO", "h\xc3\xa9llo"},
        {"\xff\x80\x7f", "\xff\x80\x7f", "\xff\x80\x7f"}, {"", "", ""}, {"mIxEd 42 CsV", "MIXED 42 CSV", "mixed 42 csv"},
        {"\x01\x1f z", "\x01\x1f Z", "\x01\x1f z"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        text_is(osp_string_to_upper(rows[i].in), rows[i].up);
        text_is(osp_string_to_lower(rows[i].in), rows[i].low);
    }
}

/* The rule byte by byte: for every byte value, ASCII folds exactly as
   <ctype.h> does and every byte >= 0x80 (UTF-8 lead, continuation or
   invalid) is copied unchanged [BUILTIN-STRING-TOUPPERCASE]. */
void test_case_byte_range(void) {
    char in[2], up[2], low[2];
    for (unsigned b = 0; b < 256; b++) {
        in[0] = (char)b; in[1] = '\0';
        up[0] = b < 0x80 ? (char)toupper((int)b) : (char)b; up[1] = '\0';
        low[0] = b < 0x80 ? (char)tolower((int)b) : (char)b; low[1] = '\0';
        char *u = osp_string_to_upper(in), *l = osp_string_to_lower(in);
        assert(strcmp(u, up) == 0 && strcmp(l, low) == 0);
        assert(osp_strlen(u) == (int64_t)strlen(up) && osp_strlen(l) == (int64_t)strlen(low));
        release_test_buffer(u);
        release_test_buffer(l);
    }
}

/* One row pinning all three trims of `in`. */
typedef struct { const char *in; const char *start; const char *end; const char *both; } side_row;

/* [BUILTIN-STRING-TRIMSTART] [BUILTIN-STRING-TRIMEND] [BUILTIN-STRING-TRIM]:
   exactly the six ASCII whitespace bytes are trimmed, from the requested
   side only; a UTF-8 no-break space, C0 controls and NUL are not whitespace. */
void test_trim_matrix(void) {
    static const side_row rows[] = {
        {" hello world ", "hello world ", " hello world", "hello world"},
        {"\t\n\v\f\r x \r\f\v\n\t", "x \r\f\v\n\t", "\t\n\v\f\r x", "x"},
        {"\v\f", "", "", ""}, {"\r\n", "", "", ""}, {"\xc2\xa0", "\xc2\xa0", "\xc2\xa0", "\xc2\xa0"},
        {" \x1c ", "\x1c ", " \x1c", "\x1c"},
        {"a\n", "a\n", "a", "a"}, {"\na", "a", "\na", "a"}, {"a", "a", "a", "a"},
        {"", "", "", ""}, {NULL, "", "", ""},
        {"  \xc3\xa9  ", "\xc3\xa9  ", "  \xc3\xa9", "\xc3\xa9"}, {"x y", "x y", "x y", "x y"},
        {"  a  b  ", "a  b  ", "  a  b", "a  b"}, {"\xff \xff", "\xff \xff", "\xff \xff", "\xff \xff"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        text_is(osp_string_trim_start(rows[i].in), rows[i].start);
        text_is(osp_string_trim_end(rows[i].in), rows[i].end);
        text_is(osp_string_trim(rows[i].in), rows[i].both);
    }
}

/* [BUILTIN-STRING-REVERSE]: byte order, so multi-byte characters come back
   reversed and invalid bytes are kept by value; NULL is "". */
void test_reverse_matrix(void) {
    static const struct { const char *in; const char *want; } rows[] = {
        {"abc", "cba"}, {"a", "a"}, {"", ""}, {"ab", "ba"}, {"12345", "54321"}, {NULL, ""},
        {"h\xc3\xa9", "\xa9\xc3h"}, {"\xff\x80", "\x80\xff"}, {"\xed\xa0\x80", "\x80\xa0\xed"},
        {"a\x01" "b", "b\x01" "a"}, {"\x7f", "\x7f"}, {"ab\ncd", "dc\nba"}, {"a b c", "c b a"},
        {"\xf0\x9f\x98\x80", "\x80\x98\x9f\xf0"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++)
        text_is(osp_string_reverse(rows[i].in), rows[i].want);
}

/* One replace row; a NULL `want` is the Error contract. */
typedef struct { const char *in; const char *needle; const char *rep; const char *want; } rep_row;

/* [BUILTIN-STRING-REPLACE]: every occurrence, leftmost and non-overlapping,
   replaced by the literal replacement (which may contain the needle, be
   empty, or be longer or shorter); no match copies; an empty needle or a NULL
   operand is an Error. */
void test_replace_matrix(void) {
    static const rep_row rows[] = {
        {"a-b-c", "-", "_", "a_b_c"}, {"aaa", "a", "bb", "bbbbbb"}, {"hello", "xyz", "Q", "hello"},
        {"hello", "l", "", "heo"}, {"", "x", "y", ""}, {"abc", "abc", "X", "X"},
        {"abcabc", "abc", "z", "zz"}, {"aaaa", "aa", "b", "bb"}, {"aaa", "a", "aa", "aaaaaa"},
        {"banana", "ana", "x", "bxna"}, {"aaa", "aa", "a", "aa"}, {"ab", "b", "b", "ab"},
        {"h\xc3\xa9llo", "\xc3\xa9", "e", "hello"}, {"\xff\xff", "\xff", "x", "xx"},
        {"a.b|c", ".b|", "!", "a!c"}, {"-", "-", "--", "--"}, {"x", "x", "", ""},
        {"a a a", " ", "-", "a-a-a"}, {"aaa", "a", "$$", "$$$$$$"}, {"", "", "y", NULL},
        {"hello", "", "x", NULL}, {NULL, "a", "b", NULL}, {"a", NULL, "b", NULL}, {"a", "b", NULL, NULL},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *out = osp_string_replace(rows[i].in, rows[i].needle, rows[i].rep);
        if (rows[i].want == NULL) assert(out == NULL);
        else text_is(out, rows[i].want);
    }
}

/* [BUILTIN-STRING-REPEAT]: n copies, n = 0 is "", a negative n or a NULL
   source is an Error, and a product past the 4 GiB extent ceiling is an
   Error rather than a wrap. */
void test_repeat_matrix(void) {
    static const struct { const char *in; int64_t n; const char *want; } rows[] = {
        {"ab", 3, "ababab"}, {"x", 5, "xxxxx"}, {"ab", 0, ""}, {"ab", 1, "ab"}, {"", 99, ""},
        {"", 0, ""}, {"", INT64_MAX, ""}, {"ab", -1, NULL}, {"ab", INT64_MIN, NULL}, {NULL, 3, NULL},
        {NULL, 0, NULL}, {"a", 10, "aaaaaaaaaa"}, {"\xc3\xa9", 2, "\xc3\xa9\xc3\xa9"},
        {"\xff", 2, "\xff\xff"}, {"a", INT64_MAX, NULL}, {"ab", INT64_MAX, NULL}, {"x", 2, "xx"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *out = osp_string_repeat(rows[i].in, rows[i].n);
        if (rows[i].want == NULL) assert(out == NULL);
        else text_is(out, rows[i].want);
    }
}

/* One pad row pinning both sides; a NULL `start` is the Error contract. */
typedef struct { const char *in; int64_t target; const char *fill; const char *start; const char *end; } pad_rule;

/* [BUILTIN-STRING-PADSTART] [BUILTIN-STRING-PADEND]: repeated bytes of `fill`
   from its first byte until exactly target bytes; a target at or below the
   length returns s unchanged; an empty or NULL fill, a NULL s, or a target
   past the extent ceiling is an Error. */
void test_pad_matrix(void) {
    static const pad_rule rows[] = {
        {"7", 3, "0", "007", "700"}, {"42", 5, "ab", "aba42", "42aba"}, {"hi", 2, "x", "hi", "hi"},
        {"hi", 1, "x", "hi", "hi"}, {"hi", 0, "x", "hi", "hi"}, {"hi", -7, "x", "hi", "hi"},
        {"hi", INT64_MIN, "x", "hi", "hi"}, {"", 3, "0", "000", "000"}, {"", 1, "\xff", "\xff", "\xff"},
        {"x", 2, "abc", "ax", "xa"}, {"x", 4, "abc", "abcx", "xabc"}, {"x", 5, "ab", "ababx", "xabab"},
        {"h\xc3\xa9", 4, "\xc3\xa9", "\xc3h\xc3\xa9", "h\xc3\xa9\xc3"},
        {"h\xc3\xa9", 5, "\xc3\xa9", "\xc3\xa9h\xc3\xa9", "h\xc3\xa9\xc3\xa9"},
        {"\xff", 3, "\x80", "\x80\x80\xff", "\xff\x80\x80"},
        {"hi", 5, "", NULL, NULL}, {"hi", 5, NULL, NULL, NULL}, {NULL, 5, "x", NULL, NULL},
        {"hi", INT64_MAX, "x", NULL, NULL}, {"hi", (int64_t)UINT32_MAX, "x", NULL, NULL},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *a = osp_string_pad_start(rows[i].in, rows[i].target, rows[i].fill);
        char *b = osp_string_pad_end(rows[i].in, rows[i].target, rows[i].fill);
        if (rows[i].start == NULL) assert(a == NULL && b == NULL);
        else { text_is(a, rows[i].start); text_is(b, rows[i].end); }
    }
}

/* [BUILTIN-PRINT-FORM] the quoted form escapes exactly as a literal is
   written [LEX-STRING-LITERAL] (`\"`, `\\`, `\n`, `\r`, `\t`, `\e`, `\0`)
   and copies every other byte, controls and UTF-8 included; the unquoted
   form is a fresh copy, and any nonzero flag quotes. */
void test_show_matrix(void) {
    static const struct { const char *in; int64_t quoted; const char *want; } rows[] = {
        {"plain", 0, "plain"}, {"", 0, ""}, {NULL, 0, ""}, {"a\"b", 0, "a\"b"}, {"a\\b", 0, "a\\b"},
        {"", 1, "\"\""}, {"x", 1, "\"x\""}, {"a\"b", 1, "\"a\\\"b\""},
        {"back\\slash", 1, "\"back\\\\slash\""}, {"\n", 1, "\"\\n\""}, {"\r", 1, "\"\\r\""},
        {"\t", 1, "\"\\t\""}, {"\x1b", 1, "\"\\e\""}, {"\x01", 1, "\"\x01\""},
        {"\x7f", 1, "\"\x7f\""}, {"h\xc3\xa9", 1, "\"h\xc3\xa9\""},
        {"\"\\\"", 1, "\"\\\"\\\\\\\"\""}, {"abc", 7, "\"abc\""}, {"a\\\nb", 1, "\"a\\\\\\nb\""},
        {"\xff", 1, "\"\xff\""},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++)
        text_is(osp_string_show(rows[i].in, rows[i].quoted), rows[i].want);
}

/* ---------- embedded NUL [PORT-STRING-NUL-OPERATIONS] ---------- */

static const char g_nul_text[] = {'a', '\0', 'b', '\0', 'c'};  /* 5 bytes, two NULs */

/* An owned copy of g_nul_text. */
static char *nul_text(void) { return owned_bytes(g_nul_text, sizeof g_nul_text); }

/* [PORT-STRING-NUL-OPERATIONS] search, slicing and transformation run over
   the whole managed extent, embedded NULs included, and the text they produce
   keeps its extent and its trailing C terminator. */
void test_embedded_nul_text(void) {
    char *s = nul_text(), *nul = owned_bytes("\0", 1);
    char *mid = owned_bytes("\0b\0", 3), *ab = owned_bytes("a\0", 2), *bc = owned_bytes("\0c", 2);
    assert(osp_strlen(s) == 5 && osp_string_is_empty(s) == 0 && osp_string_byte_length(s) == 5);
    assert(osp_string_starts_with(s, ab) == 1 && osp_string_starts_with(s, "a") == 1);
    assert(osp_string_ends_with(s, bc) == 1 && osp_string_ends_with(s, "c") == 1);
    assert(osp_string_index_of(s, mid) == 1 && osp_string_index_of(s, nul) == 1);
    assert(osp_string_index_of(s, "b") == 2 && osp_string_index_of(s, "abc") == -1);
    assert(osp_string_index_of_byte(s, 'b') == 2 && osp_string_index_of_byte(s, 'z') == -1);
    assert(osp_string_index_of_byte("hello", 'o') == 4 && osp_string_index_of_byte("hello", 'z') == -1);
    assert(osp_string_index_of_byte(NULL, 'a') == -1);
    assert(osp_string_index_of(s, ab) == 0 && osp_string_index_of(s, bc) == 3);
    bytes_are(osp_string_take(s, 2), "a\0", 2);
    bytes_are(osp_string_drop(s, 2), "b\0c", 3);
    bytes_are(osp_string_substring(s, 1, 4), "\0b\0", 3);
    bytes_are(osp_string_to_upper(s), "A\0B\0C", 5);
    bytes_are(osp_string_reverse(s), "c\0b\0a", 5);
    bytes_are(osp_string_trim(s), g_nul_text, 5);
    bytes_are(osp_string_concat(ab, bc), "a\0\0c", 4);
    release_test_buffer(s); release_test_buffer(nul); release_test_buffer(mid);
    release_test_buffer(ab); release_test_buffer(bc);
}

/* [PORT-STRING-NUL-OPERATIONS] replace, repeat, pad and show over the same
   extent: NUL is an ordinary byte to them. */
void test_embedded_nul_text_ops(void) {
    char *s = nul_text(), *nul = owned_bytes("\0", 1);
    char *nb = owned_bytes("\0b", 2), *anul = owned_bytes("a\0", 2);
    bytes_are(osp_string_replace(s, nul, "-"), "a-b-c", 5);
    bytes_are(osp_string_replace(s, nb, "X"), "aX\0c", 4);
    bytes_are(osp_string_repeat(anul, 2), "a\0a\0", 4);
    bytes_are(osp_string_pad_start(nul, 3, "x"), "xx\0", 3);
    bytes_are(osp_string_pad_end(anul, 4, nul), "a\0\0\0", 4);
    text_is(osp_string_show(s, 1), "\"a\\0b\\0c\"");
    release_test_buffer(s); release_test_buffer(nul);
    release_test_buffer(nb); release_test_buffer(anul);
}

/* [PORT-STRING-NUL-OPERATIONS] split and join keep a NUL separator and a NUL
   inside a piece, by extent rather than by the C terminator. */
void test_embedded_nul_lists(void) {
    char *s = nul_text(), *nul = owned_bytes("\0", 1), *anb = owned_bytes("a\0b", 3);
    osp_string_list *parts = osp_string_split(s, nul);
    assert(parts != NULL && parts->length == 3);
    assert(strcmp(parts->items[0], "a") == 0 && strcmp(parts->items[1], "b") == 0);
    assert(strcmp(parts->items[2], "c") == 0);
    bytes_are(osp_string_join(parts, nul), g_nul_text, 5);
    osp_release(parts);
    osp_string_list *split = osp_string_split(anb, "b");
    assert(split != NULL && split->length == 2 && osp_strlen(split->items[0]) == 2);
    assert(memcmp(split->items[0], "a\0", 2) == 0 && strcmp(split->items[1], "") == 0);
    osp_release(split);
    release_test_buffer(s); release_test_buffer(nul); release_test_buffer(anb);
}

/* ---------- interpolation and print form ---------- */

/* [STRING-INTERPOLATION] the measure/write pair: size matches the write
   exactly, the write NUL-terminates within cap, and hostile caps are safe. */
void test_format_measure_write(void) {
    int64_t need = osp_format_size("%s|%s", "ab", "cde");
    assert(need == 6);
    char buf[16];
    memset(buf, 'Z', sizeof(buf));
    osp_format_into(buf, (int64_t)sizeof(buf), "%s|%s", "ab", "cde");
    assert(strcmp(buf, "ab|cde") == 0);
    assert(osp_format_size("%s", "") == 0);
    osp_format_into(buf, 4, "%s", "abcdef"); /* truncates, still terminated */
    assert(strcmp(buf, "abc") == 0);
    osp_format_into(NULL, 8, "%s", "x");  /* NULL buffer: no-op */
    osp_format_into(buf, 0, "%s", "x");   /* zero cap: no-op */
    osp_format_into(buf, -5, "%s", "x");  /* negative cap: no-op */
    assert(strcmp(buf, "abc") == 0);      /* untouched by the no-ops */
}

/* [BUILTIN-PRINT-FORM] a nested string is quoted and escaped as its literal. */
void test_show(void) {
    text_is(osp_string_show("plain", 0), "plain");
    text_is(osp_string_show("a\"b", 0), "a\"b");
    text_is(osp_string_show("", 1), "\"\"");
    text_is(osp_string_show("osprey", 1), "\"osprey\"");
    text_is(osp_string_show("a\"b", 1), "\"a\\\"b\"");
    text_is(osp_string_show("back\\slash", 1), "\"back\\\\slash\"");
    text_is(osp_string_show("l1\nl2\r\t\x1b", 1), "\"l1\\nl2\\r\\t\\e\"");
    text_is(osp_string_show("\"\"", 1), "\"\\\"\\\"\"");
    text_is(osp_string_show(NULL, 1), "\"\"");
}
/* [STRING-INTERPOLATION] measure and write agree for every shape: the size
   is the exact byte count (UTF-8 and invalid bytes included, "%%" is one
   byte), and a cap of every width from 0 writes at most cap-1 bytes plus the
   terminator, leaving the rest of the buffer untouched. */
void test_format_matrix(void) {
    static const struct { const char *fmt; const char *a; const char *b; const char *want; } rows[] = {
        {"%s", "", "", ""}, {"%s", "x", "y", "x"}, {"%s%s", "", "", ""}, {"%s%s", "a", "b", "ab"},
        {"%s-%s", "ab", "cd", "ab-cd"}, {"[%s]", "q", "r", "[q]"}, {"100%%", "a", "b", "100%"},
        {"a%%b%s", "c", "d", "a%bc"}, {"", "a", "b", ""}, {"%s.", "", "", "."}, {"%s.%s", "1", "5", "1.5"},
        {"h\xc3\xa9 %s", "\xe4\xb8\x96", "z", "h\xc3\xa9 \xe4\xb8\x96"},
        {"\xff%s", "\x80", "", "\xff\x80"}, {"%s\n", "x", "", "x\n"},
        {"long literal text %s", "v", "", "long literal text v"}, {"%s|%s", "ab", "", "ab|"},
    };
    char buf[64];
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        int64_t need = osp_format_size(rows[i].fmt, rows[i].a, rows[i].b);
        size_t want = strlen(rows[i].want);
        assert(need == (int64_t)want);
        for (int64_t cap = -1; cap <= need + 2; cap++) {
            memset(buf, 'Z', sizeof buf);
            osp_format_into(buf, cap, rows[i].fmt, rows[i].a, rows[i].b);
            size_t keep = cap <= 0 ? 0 : (size_t)cap - 1 < want ? (size_t)cap - 1 : want;
            assert(memcmp(buf, rows[i].want, keep) == 0);
            if (cap > 0) assert(buf[keep] == '\0');
            assert(buf[keep + (cap > 0 ? 1 : 0)] == 'Z'); /* nothing written past the terminator */
        }
    }
}
