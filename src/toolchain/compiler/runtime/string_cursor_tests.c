// The string cursor [BUILTIN-STRING-CURSOR]: byte length and access, code
// points and their widths, and exact error messages. Part of the string_runtime suite.

#include "string_tests_shared.h"

/* A `want` of WANT_REJECTED means the builtin must report an error, not a value. */
enum { WANT_REJECTED = -1 };

/* One (string, index, result) probe of a fallible cursor builtin. */
typedef struct { const char *s; int64_t index; int64_t want; } cursor_probe;
typedef const char *(*cursor_at_fn)(const char *, int64_t, int64_t *);

/* Asserts `err` is NULL and `got == want`, or that the value was rejected. */
static void assert_value(const char *err, int64_t got, int64_t want) {
    const int rejected = want == WANT_REJECTED;
    assert(rejected ? err != NULL : err == NULL && got == want);
}

/* Runs every probe against one fallible cursor builtin. */
static void assert_cursor_probes(cursor_at_fn at, const cursor_probe *probes, size_t n) {
    for (size_t i = 0; i < n; i++) {
        int64_t out = 0;
        const char *err = at(probes[i].s, probes[i].index, &out); /* sequenced before `out` is read */
        assert_value(err, out, probes[i].want);
    }
}

/* Asserts `cp` encodes to exactly the NUL-terminated `bytes`, then frees it. */
static void assert_encodes(int64_t cp, const char *bytes) {
    char *e = osp_string_from_codepoint(cp);
    const size_t len = strlen(bytes);
    assert(e != NULL && osp_string_byte_length(e) == (int64_t)len);
    for (size_t i = 0; i < len; i++) assert((unsigned char)e[i] == (unsigned char)bytes[i]);
    release_test_buffer(e);
}

void test_cursor_byte_length(void) {
    /* byte count per string; longer than its code point count when multi-byte. */
    static const struct { const char *s; int64_t n; } lens[] = {
        {"", 0}, {"a", 1}, {"abc", 3}, {"héllo", 6},                  /* é = 2 bytes */
        {"\xc3\xa9", 2}, {"\xe4\xb8\x96", 3}, {"\xf0\x9f\x98\x80", 4},  /* é, 世, 😀 */
        {"a\xc3\xa9\xe4\xb8\x96\xf0\x9f\x98\x80", 10}, {NULL, 0},
    };
    for (size_t i = 0; i < sizeof lens / sizeof lens[0]; i++)
        assert(osp_string_byte_length(lens[i].s) == lens[i].n);
    char big[1025];
    for (int i = 0; i < 1024; i++) big[i] = 'x';
    big[1024] = '\0';
    assert(osp_string_byte_length(big) == 1024);
    printf("  ok  cursor.byteLength\n");
}

/* Near the start the length is not asked for: every length and index around that edge. */
static void test_every_edge_of_a_short_text(void) {
    char text[41];
    for (int64_t n = 0; n <= 40; n++) {
        for (int64_t i = 0; i < n; i++) text[i] = (char)('!' + i);
        text[n] = '\0';
        for (int64_t i = -1; i <= 40; i++) {
            const cursor_probe at = {text, i, i >= 0 && i < n ? '!' + i : WANT_REJECTED};
            assert_cursor_probes(osp_string_byte_at, &at, 1);
        }
    }
}

void test_cursor_byte_at(void) {
    int64_t out;
    /* every position of an ASCII string returns its exact byte */
    const char *s = "Hello";
    for (int i = 0; i < 5; i++) {
        assert(osp_string_byte_at(s, i, &out) == NULL);
        assert(out == (int64_t)(unsigned char)s[i]);
    }
    static const cursor_probe probes[] = {
        /* the high byte 0xFF survives as 255, not a sign-extended negative */
        {"\xff", 0, 255},
        /* multi-byte: each raw byte of é (0xC3 0xA9) is addressable */
        {"héllo", 1, 0xC3}, {"héllo", 2, 0xA9}, {"héllo", 3, 'l'},
        /* error positions: -1, len, len+99, empty, NULL — all reported */
        {"abc", -1, WANT_REJECTED}, {"abc", 3, WANT_REJECTED}, {"abc", 99, WANT_REJECTED},
        {"", 0, WANT_REJECTED}, {NULL, 0, WANT_REJECTED},
    };
    assert_cursor_probes(osp_string_byte_at, probes, sizeof probes / sizeof probes[0]);
    test_every_edge_of_a_short_text();
    printf("  ok  cursor.byteAt\n");
}

void test_cursor_codepoint_at(void) {
    /* "Aé世😀" is U+0041, U+00E9, U+4E16, U+1F600 at those byte offsets. */
    static const cursor_probe probes[] = {
        {"Aé世😀", 0, 0x41}, {"Aé世😀", 1, 0xE9},
        {"Aé世😀", 3, 0x4E16}, {"Aé世😀", 6, 0x1F600},
        /* every boundary codepoint of each width decodes exactly */
        {"\x7f", 0, 0x7F}, {"\xc2\x80", 0, 0x80},
        {"\xdf\xbf", 0, 0x7FF}, {"\xe0\xa0\x80", 0, 0x800},
        {"\xef\xbf\xbf", 0, 0xFFFF}, {"\xf0\x90\x80\x80", 0, 0x10000},
        {"\xf4\x8f\xbf\xbf", 0, 0x10FFFF},
        /* errors: mid-codepoint (0xA9 lead), out of range, truncated, bad bytes */
        {"héllo", 2, WANT_REJECTED}, {"abc", 3, WANT_REJECTED},
        {"abc", -1, WANT_REJECTED}, {"\xf0", 0, WANT_REJECTED},
        {"\xe4\xb8", 0, WANT_REJECTED}, {"\xc3\x20", 0, WANT_REJECTED},
        {"\xff", 0, WANT_REJECTED}, {"\x80", 0, WANT_REJECTED},
        /* structurally complete but non-canonical / non-scalar UTF-8:
         * overlong NUL, overlong, overlong, surrogate, > U+10FFFF, bad lead */
        {"\xc0\x80", 0, WANT_REJECTED}, {"\xe0\x80\x80", 0, WANT_REJECTED},
        {"\xf0\x80\x80\x80", 0, WANT_REJECTED}, {"\xed\xa0\x80", 0, WANT_REJECTED},
        {"\xf4\x90\x80\x80", 0, WANT_REJECTED}, {"\xf5\x80\x80\x80", 0, WANT_REJECTED},
    };
    assert_cursor_probes(osp_string_codepoint_at, probes, sizeof probes / sizeof probes[0]);
    printf("  ok  cursor.codePointAt\n");
}

void test_cursor_codepoint_width(void) {
    static const struct { int64_t cp; int64_t want; } widths[] = {
        {0x00, 1}, {0x7F, 1}, {0x80, 2}, {0x7FF, 2}, {0x800, 3},
        {0xFFFF, 3}, {0x10000, 4}, {0x10FFFF, 4},
        /* surrogate range D800..DFFF rejected at both ends + middle */
        {0xD800, WANT_REJECTED}, {0xDC00, WANT_REJECTED}, {0xDFFF, WANT_REJECTED},
        /* just outside the surrogate block is fine */
        {0xD7FF, 3}, {0xE000, 3},
        /* out of range / negative */
        {0x110000, WANT_REJECTED}, {-1, WANT_REJECTED},
    };
    for (size_t i = 0; i < sizeof widths / sizeof widths[0]; i++) {
        int64_t out = 0;
        const char *err = osp_string_codepoint_width(widths[i].cp, &out); /* sequenced before `out` is read */
        assert_value(err, out, widths[i].want);
    }
    printf("  ok  cursor.codePointWidth\n");
}

void test_cursor_from_codepoint(void) {
    /* exact byte encodings for each width: A, é, 世, 😀 */
    static const struct { int64_t cp; const char *bytes; } encodings[] = {
        {0x41, "A"}, {0xE9, "\xc3\xa9"},
        {0x4E16, "\xe4\xb8\x96"}, {0x1F600, "\xf0\x9f\x98\x80"},
    };
    for (size_t i = 0; i < sizeof encodings / sizeof encodings[0]; i++) {
        assert_encodes(encodings[i].cp, encodings[i].bytes);
    }
    /* invalid scalars rejected */
    assert(osp_string_from_codepoint(0) == NULL); /* C-string ABI cannot represent U+0000 */
    assert(osp_string_from_codepoint(0x110000) == NULL);
    assert(osp_string_from_codepoint(0xD800) == NULL);
    assert(osp_string_from_codepoint(0xDFFF) == NULL);
    assert(osp_string_from_codepoint(-1) == NULL);
    printf("  ok  cursor.fromCodePoint\n");
}

/* The four fallible cursor builtins return EXACT message strings — the text
 * threaded into the Result errmsg slot ([ERR-PAYLOAD]). Pin every one. */
/* Asserts a builtin returned exactly the error message `want`. */
static void assert_message(const char *got, const char *want) {
    assert(got != NULL && strcmp(got, want) == 0);
}

void test_cursor_error_messages(void) {
    int64_t out;
    assert_message(osp_string_byte_at("a", 5, &out), "byteAt: index out of range");
    assert_message(osp_string_byte_at(NULL, 0, &out), "byteAt: null string");
    assert_message(osp_string_codepoint_at("a", 9, &out),
                   "codePointAt: index out of range");
    assert_message(osp_string_codepoint_at("\xff", 0, &out),
                   "codePointAt: invalid UTF-8 lead byte");
    assert_message(osp_string_codepoint_at("\xf0", 0, &out),
                   "codePointAt: truncated codepoint");
    assert_message(osp_string_codepoint_at("\xc3\x20", 0, &out),
                   "codePointAt: invalid continuation byte");
    assert_message(osp_string_codepoint_at("\xc0\x80", 0, &out),
                   "codePointAt: invalid UTF-8 sequence");
    assert_message(osp_string_codepoint_width(0x110000, &out),
                   "codePointWidth: code point out of range");
    assert_message(osp_string_codepoint_width(0xD800, &out),
                   "codePointWidth: surrogate is not a scalar");
    printf("  ok  cursor.error_messages (exact text pinned)\n");
}

/* Exhaustive round-trip: encode then decode must recover the scalar, across
 * the whole code space (skipping surrogates and U+0000). Proves fromCodePoint
 * and codePointAt are exact inverses for every valid scalar. */
void test_cursor_roundtrip_exhaustive(void) {
    int64_t checked = 0;
    for (int64_t cp = 1; cp <= 0x10FFFF; cp++) {
        if (cp >= 0xD800 && cp <= 0xDFFF) continue; /* surrogates are not scalars */
        char *e = osp_string_from_codepoint(cp);
        assert(e != NULL);
        int64_t dec;
        const char *err = osp_string_codepoint_at(e, 0, &dec);
        assert(err == NULL && dec == cp);
        /* width agrees with the encoded byte count */
        int64_t w;
        assert(osp_string_codepoint_width(cp, &w) == NULL);
        assert(osp_string_byte_length(e) == w);
        release_test_buffer(e);
        checked++;
    }
    /* cp ∈ [1, 0x10FFFF] is 0x10FFFF values; minus the 2048 surrogates. */
    assert(checked == 0x10FFFF - (0xDFFF - 0xD800 + 1));
    printf("  ok  cursor.roundtrip_exhaustive (%lld scalars)\n", (long long)checked);
}

/* ---------- spec matrices ---------- */

/* [BUILTIN-STRING-BYTEAT] every byte value is addressable by value in an
   owned string, NUL and 0xFF included, up to but not including its
   terminator; byteLength agrees with the extent. */
void test_cursor_byte_range(void) {
    char bytes[256];
    for (unsigned b = 0; b < 256; b++) bytes[b] = (char)b;
    char *s = owned_bytes(bytes, sizeof bytes);
    assert(osp_string_byte_length(s) == 256);
    for (unsigned b = 0; b < 256; b++) {
        int64_t out = 71;
        assert(osp_string_byte_at(s, (int64_t)b, &out) == NULL && out == (int64_t)b);
    }
    int64_t out = 71;
    assert(osp_string_byte_at(s, 256, &out) != NULL && out == 71);
    assert(osp_string_byte_at(s, INT64_MAX, &out) != NULL && out == 71);
    release_test_buffer(s);
}

/* [BUILTIN-STRING-BYTEAT] [BUILTIN-STRING-CODEPOINTAT] the index contract at
   the int64 limits and on NULL and empty operands: every negative index,
   INT64_MIN included, and every index at or past the length, INT64_MAX
   included, is the range Error and writes nothing; a NULL operand or a NULL
   out pointer is refused with a message. */
void test_cursor_index_extremes(void) {
    static const int64_t bad[] = {-1, INT64_MIN, INT64_MIN + 1, 3, 4, 1000, INT64_MAX - 1, INT64_MAX};
    int64_t out;
    for (size_t i = 0; i < sizeof bad / sizeof bad[0]; i++) {
        out = 71;
        const char *e = osp_string_byte_at("abc", bad[i], &out); /* sequenced before `out` */
        assert(e != NULL && strcmp(e, "byteAt: index out of range") == 0 && out == 71);
        out = 71;
        e = osp_string_codepoint_at("abc", bad[i], &out); /* sequenced before `out` */
        assert(e != NULL && strcmp(e, "codePointAt: index out of range") == 0 && out == 71);
        out = 71;
        assert(osp_string_byte_at("", bad[i], &out) != NULL && out == 71);
        assert(osp_string_codepoint_at("", bad[i], &out) != NULL && out == 71);
        assert(osp_string_byte_at(NULL, bad[i], &out) != NULL);
        assert(osp_string_codepoint_at(NULL, bad[i], &out) != NULL);
    }
    assert(osp_string_byte_at("a", 0, NULL) != NULL);
    assert(osp_string_codepoint_at("a", 0, NULL) != NULL);
    assert(osp_string_codepoint_width(0x41, NULL) != NULL);
}

/* [BUILTIN-STRING-CODEPOINTAT] every byte index of these strings: a lead
   byte decodes to the pinned scalar and a continuation byte, never a
   boundary, is an Error even in valid text; one past the end is out of range. */
void test_cursor_interior_indices(void) {
    static const struct { const char *s; int64_t cps[6]; } rows[] = {
        {"A\xc3\xa9", {0x41, 0xE9}},
        {"\xe4\xb8\x96\xe6\x9c\xac", {0x4E16, 0x672C}},
        {"\xf0\x9f\x98\x80x", {0x1F600, 0x78}},
        {"a\xe2\x80\x9c" "b", {0x61, 0x201C, 0x62}},
        {"\xc2\x80\xc2\x81", {0x80, 0x81}},
        {"h\xc3\xa9llo", {0x68, 0xE9, 0x6C, 0x6C, 0x6F}},
        {"\xf4\x8f\xbf\xbf\xf0\x90\x80\x80", {0x10FFFF, 0x10000}},
    };
    for (size_t r = 0; r < sizeof rows / sizeof rows[0]; r++) {
        int64_t len = osp_string_byte_length(rows[r].s), k = 0, out = 71;
        for (int64_t i = 0; i < len; i++) {
            const char *e = osp_string_codepoint_at(rows[r].s, i, &out);
            if (((unsigned char)rows[r].s[i] & 0xC0) == 0x80)
                assert(e != NULL && strcmp(e, "codePointAt: invalid UTF-8 lead byte") == 0 && out == 71);
            else {
                assert(e == NULL && out == rows[r].cps[k]);
                k++;
            }
            out = 71;
        }
        assert(osp_string_codepoint_at(rows[r].s, len, &out) != NULL && out == 71); /* one past the end */
    }
}

/* [BUILTIN-STRING-CODEPOINTAT] "reads at most 4 bytes once the index is
   bounds-checked": a sequence cut off by the end of an exact-size buffer is
   the truncation Error, never a read past the allocation, and a complete one
   at the very end decodes. */
void test_cursor_truncated_in_exact_buffer(void) {
    static const struct { const char *bytes; size_t n; int64_t at; int64_t cp; } rows[] = {
        {"\xc3", 1, 0, WANT_REJECTED},
        {"\xe4\xb8", 2, 0, WANT_REJECTED},
        {"\xf0\x9f\x98", 3, 0, WANT_REJECTED},
        {"\xf4\x8f\xbf", 3, 0, WANT_REJECTED},
        {"\xed\xa0", 2, 0, WANT_REJECTED},
        {"\xc2", 1, 0, WANT_REJECTED},
        {"x\xf0\x9f", 3, 1, WANT_REJECTED},
        {"ab\xc3", 3, 2, WANT_REJECTED},
        {"\xf0\x9f\x98\x80", 4, 0, 0x1F600},
        {"\xf0\x90\x80\x80", 4, 0, 0x10000},
        {"x\xc3\xa9", 3, 1, 0xE9},
        {"\xef\xbf\xbf", 3, 0, 0xFFFF},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *s = owned_bytes(rows[i].bytes, rows[i].n);
        int64_t out = 71;
        const char *e = osp_string_codepoint_at(s, rows[i].at, &out);
        assert_value(e, out, rows[i].cp);
        if (rows[i].cp == WANT_REJECTED) assert(strcmp(e, "codePointAt: truncated codepoint") == 0);
        release_test_buffer(s);
    }
}

/* [BUILTIN-STRING-CODEPOINTWIDTH]: 1 to 4 over the whole scalar range and
   the exact Errors outside it, at the int64 limits; nothing is written on
   an Error. */
void test_cursor_width_extremes(void) {
    static const struct { int64_t cp; int64_t want; } rows[] = {
        {INT64_MIN, WANT_REJECTED}, {INT64_MIN + 1, WANT_REJECTED}, {-1, WANT_REJECTED},
        {0, 1}, {1, 1}, {0x7F, 1}, {0x80, 2}, {0x7FF, 2}, {0x800, 3}, {0xD7FF, 3},
        {0xD800, WANT_REJECTED}, {0xDFFF, WANT_REJECTED}, {0xE000, 3}, {0xFFFF, 3},
        {0x10000, 4}, {0x10FFFE, 4}, {0x10FFFF, 4}, {0x110000, WANT_REJECTED},
        {INT64_MAX - 1, WANT_REJECTED}, {INT64_MAX, WANT_REJECTED},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        int64_t out = 71;
        const char *e = osp_string_codepoint_width(rows[i].cp, &out); /* sequenced before `out` */
        assert_value(e, out, rows[i].want);
    }
}

/* [BUILTIN-STRING-FROMCODEPOINT] the exact encoding at every width boundary:
   U+0000, surrogates, anything past U+10FFFF and both int64 limits are
   Errors (NULL); every encoding keeps its extent and terminator, and
   codePointWidth agrees with its byte count. */
void test_cursor_encode_boundaries(void) {
    static const struct { int64_t cp; const char *bytes; } rows[] = {
        {INT64_MIN, NULL}, {-1, NULL}, {0, NULL}, {1, "\x01"}, {0x41, "A"}, {0x7F, "\x7f"},
        {0x80, "\xc2\x80"}, {0x7FF, "\xdf\xbf"}, {0x800, "\xe0\xa0\x80"}, {0xD7FF, "\xed\x9f\xbf"},
        {0xD800, NULL}, {0xDFFF, NULL}, {0xE000, "\xee\x80\x80"}, {0xE9, "\xc3\xa9"}, {0xFFFF, "\xef\xbf\xbf"},
        {0x10000, "\xf0\x90\x80\x80"}, {0x1F600, "\xf0\x9f\x98\x80"}, {0x10FFFF, "\xf4\x8f\xbf\xbf"},
        {0x110000, NULL}, {INT64_MAX, NULL},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        char *e = osp_string_from_codepoint(rows[i].cp);
        int64_t w = 71;
        if (rows[i].bytes == NULL) {
            int64_t cp = rows[i].cp;
            int scalar = cp >= 0 && cp <= 0x10FFFF && !(cp >= 0xD800 && cp <= 0xDFFF);
            assert(e == NULL); /* U+0000 alone is a scalar width() accepts but cannot encode */
            assert((osp_string_codepoint_width(cp, &w) == NULL) == scalar);
            assert(w == (cp == 0 ? 1 : 71));
            continue;
        }
        bytes_are(e, rows[i].bytes, strlen(rows[i].bytes));
        assert(osp_string_codepoint_width(rows[i].cp, &w) == NULL && w == (int64_t)strlen(rows[i].bytes));
    }
}

/* [FLAVOR-DART-STRINGS] counts and offsets in UTF-16 code units: one for each
   character, two for one that takes four bytes, and none for a byte inside
   one. Each offset answers the byte where its unit starts. */
void test_cursor_utf16_counts(void) {
    static const struct { const char *s; int64_t units; } rows[] = {
        {NULL, 0}, {"", 0}, {"abc", 3}, {"h\xc3\xa9llo", 5}, {"\xe2\x82\xac", 1},
        {"\xf0\x9f\x98\x80", 2}, {"a\xf0\x9f\x98\x80z", 4}, {"\xf0\x9f\x98\x80\xc3\xa9", 3},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        const int64_t bytes = osp_strlen(rows[i].s);
        assert(osp_string_utf16_length(rows[i].s, bytes) == rows[i].units);
        assert(osp_string_utf16_length(rows[i].s, INT64_MAX) == rows[i].units);
        assert(osp_string_utf16_length(rows[i].s, 0) == 0 && osp_string_utf16_length(rows[i].s, -1) == 0);
        assert(osp_string_utf16_offset(rows[i].s, 0) == 0);
        assert(osp_string_utf16_offset(rows[i].s, rows[i].units) == bytes);
        assert(osp_string_utf16_offset(rows[i].s, rows[i].units + 1) == -1);
        assert(osp_string_utf16_offset(rows[i].s, INT64_MAX) == -1);
        assert(osp_string_utf16_offset(rows[i].s, -1) == -1 && osp_string_utf16_offset(rows[i].s, INT64_MIN) == -1);
    }
}

/* Whether `cut` is the `size` bytes at `from`; frees it. */
static int is_cut(char *cut, const char *from, size_t size) {
    const int same = cut && (size_t)osp_strlen(cut) == size && memcmp(cut, from, size) == 0;
    if (cut) release_test_buffer(cut);
    return same;
}

/* Every cut of one unit, and from each unit to the end, of the `length` bytes
   of `text`. A cut inside a character that counts as two gives nothing. */
static void utf16_cuts(const char *text, size_t length) {
    const int64_t units = osp_string_utf16_length(text, INT64_MAX);
    for (int64_t unit = 0; unit < units; unit++) {
        const int64_t at = osp_string_utf16_offset(text, unit);
        const int64_t next = osp_string_utf16_offset(text, unit + 1);
        char *one = osp_string_utf16_substring(text, unit, unit + 1);
        char *rest = osp_string_utf16_substring(text, unit, units);
        if (at < 0) assert(!one && !rest);
        else {
            assert(next < 0 ? !one : is_cut(one, text + at, (size_t)(next - at)));
            assert(is_cut(rest, text + at, length - (size_t)at));
        }
        assert(!osp_string_utf16_substring(text, unit + 1, unit));
        assert(!osp_string_utf16_substring(text, unit, units + 1));
    }
    assert(is_cut(osp_string_utf16_substring(text, 0, units), text, length));
    assert(is_cut(osp_string_utf16_substring(text, units, units), "", 0));
    assert(!osp_string_utf16_substring(text, -1, 0) && !osp_string_utf16_substring(NULL, 0, 0));
    assert(!osp_string_utf16_substring(text, INT64_MIN, INT64_MAX));
    assert(!osp_string_utf16_substring(text, 0, INT64_MAX));
}

/* Texts longer than the words and blocks the counts read at once, compared
   with a count of one byte at a time at every length and every index. */
static void utf16_long_texts(void) {
    static const char *const parts[] = {"a", "\xc3\xa9", "\xe2\x82\xac", "\xf0\x9f\x98\x80", "0123456789abcdef0123456789abcdef"};
    enum { PARTS = sizeof parts / sizeof parts[0], ROUNDS = 700 };
    char text[ROUNDS + 40];
    uint32_t state = 7;
    for (int round = 0; round < ROUNDS; round++) {
        size_t length = 0;
        while (length < (size_t)round) {
            state = state * 1103515245u + 12345u;
            const char *part = parts[(state >> 16) % (round % 2 == 0 ? 4u : (unsigned)PARTS)];
            memcpy(text + length, part, strlen(part));
            length += strlen(part);
        }
        text[length] = '\0';
        int64_t units = 0;
        for (size_t at = 0; at < length; at++) {
            const unsigned char b = (unsigned char)text[at];
            if ((b & 0xC0) == 0x80) continue;
            assert(osp_string_utf16_length(text, (int64_t)at) == units);
            assert(osp_string_utf16_offset(text, units) == (int64_t)at);
            if (b >= 0xF0) assert(osp_string_utf16_offset(text, units + 1) == -2);
            units += b >= 0xF0 ? 2 : 1;
        }
        assert(osp_string_utf16_length(text, INT64_MAX) == units);
        assert(osp_string_utf16_offset(text, units) == (int64_t)length);
        assert(osp_string_utf16_offset(text, units + 1) == -1);
        utf16_cuts(text, length);
    }
}

/* Plain ASCII in front of, and behind, the first characters that are not, for
   sizes around the runs that are passed over at once. The text is a string of
   the program's own, whose allocation knows its size. */
static void utf16_after_ascii(void) {
    static const size_t sizes[] = {0, 1, 511, 512, 513, 1023, 1024, 1025};
    static const char wide[] = "\xc3\xa9\xf0\x9f\x98\x80";
    enum { AFTER = 600 };
    for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        const size_t length = sizes[i] + strlen(wide) + AFTER;
        char *text = osp_string_alloc_internal(length);
        assert(text);
        memset(text, 'x', length);
        memcpy(text + sizes[i], wide, strlen(wide));
        const int64_t first = (int64_t)sizes[i];
        assert(osp_string_utf16_length(text, INT64_MAX) == first + 3 + AFTER);
        assert(osp_string_utf16_offset(text, first) == first);
        assert(osp_string_utf16_offset(text, first + 1) == first + 2);
        assert(osp_string_utf16_offset(text, first + 2) == -2);
        assert(osp_string_utf16_offset(text, first + 3) == first + 6);
        assert(is_cut(osp_string_utf16_substring(text, first, first + 3), wide, strlen(wide)));
        utf16_cuts(text, length);
        release_test_buffer(text);
    }
}

/* Every offset of a text with characters of all four widths, and back. */
void test_cursor_utf16_offsets(void) {
    static const char text[] = "a\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80z";
    static const int64_t offsets[] = {0, 1, 3, 6, -2, 10, 11, -1};
    for (size_t i = 0; i < sizeof offsets / sizeof offsets[0]; i++) {
        assert(osp_string_utf16_offset(text, (int64_t)i) == offsets[i]);
        if (offsets[i] >= 0) assert(osp_string_utf16_length(text, offsets[i]) == (int64_t)i);
    }
    utf16_long_texts();
    utf16_after_ascii();
}
