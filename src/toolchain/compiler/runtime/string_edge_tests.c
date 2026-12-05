// Adversarial strings: very long inputs, round trips, raw UTF-8 bytes,
// pathological replace/split and pad overflow guards. Part of the string_runtime suite.

#include "string_tests_shared.h"

/* Build a string of `n` 'a' chars heap-allocated. Caller frees. */
static char *make_repeat_a(size_t n) {
    char *s = (char *)malloc(n + 1);
    assert(s != NULL);
    for (size_t i = 0; i < n; i++) s[i] = 'a';
    s[n] = '\0';
    return s;
}

/* Asserts `out` is non-NULL and holds `n` copies of `want`. Caller releases. */
static void assert_filled(const char *out, size_t n, char want) {
    assert(out != NULL);
    for (size_t i = 0; i < n; i++) assert(out[i] == want);
}

/* Asserts pad output is `width` bytes: `width - 1` bytes of `fill` cycling from `at`, plus
 * `base` at `base_at`. Stronger than spot checks: every byte is verified. */
static void assert_padded(char *out, size_t width, size_t at, const char *fill,
                          size_t base_at, char base) {
    assert(out != NULL);
    assert(strlen(out) == width);
    size_t cycle = strlen(fill);
    for (size_t i = 0; i + 1 < width; i++) assert(out[at + i] == fill[i % cycle]);
    assert(out[base_at] == base);
    release_test_buffer(out);
}

void test_long_strings(void) {
    /* length 10000: ensure no stack/buffer assumption breaks */
    const size_t big = 10000;
    char *s = make_repeat_a(big);

    char *out = osp_string_to_upper(s);
    assert_filled(out, big, 'A');
    assert(out[big] == '\0');
    release_test_buffer(out);

    out = osp_string_reverse(s);
    assert_filled(out, big, 'a');
    release_test_buffer(out);

    out = osp_string_take(s, 1000);
    assert(out != NULL);
    assert(strlen(out) == 1000);
    release_test_buffer(out);

    out = osp_string_drop(s, 9999);
    assert(strlen(out) == 1);
    assert(out[0] == 'a');
    release_test_buffer(out);

    /* trim no-op on a long non-whitespace string */
    out = osp_string_trim(s);
    assert(strlen(out) == big);
    release_test_buffer(out);

    release_test_buffer(s);
    printf("  ok  long_strings (10000 chars)\n");
}

void test_round_trips(void) {
    /* take(s, n) + drop(s, n) reconstructs s */
    const char *base = "the quick brown fox jumps over the lazy dog";
    size_t n = strlen(base);
    for (size_t i = 0; i <= n; i++) {
        char *left  = osp_string_take(base, (int64_t)i);
        char *right = osp_string_drop(base, (int64_t)i);
        size_t total = strlen(left) + strlen(right);
        assert(total == n);
        char *rebuilt = (char *)malloc(n + 1);
        memcpy(rebuilt, left, strlen(left));
        memcpy(rebuilt + strlen(left), right, strlen(right));
        rebuilt[n] = '\0';
        assert(strcmp(rebuilt, base) == 0);
        release_test_buffer(rebuilt);
        release_test_buffer(left);
        release_test_buffer(right);
    }

    /* reverse(reverse(s)) == s for every length up to 64 */
    char buf[65];
    for (size_t len = 0; len <= 64; len++) {
        for (size_t i = 0; i < len; i++) buf[i] = (char)('a' + (i % 26));
        buf[len] = '\0';
        char *r1 = osp_string_reverse(buf);
        char *r2 = osp_string_reverse(r1);
        assert(strcmp(r2, buf) == 0);
        release_test_buffer(r1);
        release_test_buffer(r2);
    }

    /* split + join round-trips */
    const char *seps[] = {",", "::", "-", " ", "|", NULL};
    const char *texts[] = {
        "a,b,c", "foo::bar::baz", "-a--b-",
        "this is a sentence", "", "single", "a||b||c", NULL};
    for (size_t i = 0; seps[i]; i++) {
        for (size_t j = 0; texts[j]; j++) {
            /* skip incompatible sep choices */
            osp_string_list *list = osp_string_split(texts[j], seps[i]);
            assert(list != NULL);
            char *back = osp_string_join(list, seps[i]);
            assert(back != NULL);
            assert(strcmp(back, texts[j]) == 0);
            release_test_buffer(back);
            osp_release(list);
        }
    }

    printf("  ok  round_trips (take/drop, reverse twice, split/join)\n");
}

void test_unicode_bytes(void) {
    /* The general string operations are byte-oriented; the separate cursor
     * operations validate and decode UTF-8 codepoints. */
    const char *utf8 = "héllo";  /* h=1 byte, é=2 bytes, l,l,o each 1 */
    /* length = 6 bytes (5 codepoints) */
    osp_string_list *parts = osp_string_split(utf8, "l");
    assert(parts != NULL);
    assert(parts->length == 3);
    assert(strcmp(parts->items[0], "h\xc3\xa9") == 0); /* "hé" */
    assert(strcmp(parts->items[1], "") == 0);
    assert(strcmp(parts->items[2], "o") == 0);
    osp_release(parts);
    /* indexOf still works on raw bytes */
    assert(osp_string_index_of(utf8, "l") == 3);  /* byte offset, not codepoint */
    assert(osp_string_index_of(utf8, "o") == 5);
    printf("  ok  unicode_bytes (byte-level behaviour locked in)\n");
}

void test_repeated_replace(void) {
    /* replace many times, growing or shrinking */
    char *out;
    text_is(osp_string_replace("xxxxxxxxxx", "x", "ab"), "abababababababababab");
    text_is(osp_string_replace("xxxxxxxxxx", "x", ""), "");
    /* needle longer than replacement, exactly N matches */
    text_is(osp_string_replace("xyxyxyxy", "xy", "z"), "zzzz");
    /* overlapping-ish needles */
    out = osp_string_replace("aaaa", "aa", "b");
    assert(strcmp(out, "bb") == 0);  /* non-overlapping leftmost */
    release_test_buffer(out);
    /* multi-char replacement that contains the needle (no infinite recursion) */
    text_is(osp_string_replace("aaa", "a", "aa"), "aaaaaa");
    printf("  ok  repeated_replace\n");
}

void test_split_pathological(void) {
    /* separator at very start */
    list_is(osp_string_split(",a,b", ","), (const char *[]){"", "a", "b", NULL});

    /* separator at very end */
    list_is(osp_string_split("a,b,", ","), (const char *[]){"a", "b", "", NULL});

    /* separator IS the whole string */
    list_is(osp_string_split(",", ","), (const char *[]){"", "", NULL});

    /* empty input */
    list_is(osp_string_split("", ","), (const char *[]){"", NULL});

    /* sep longer than input */
    list_is(osp_string_split("ab", "abcdef"), (const char *[]){"ab", NULL});

    printf("  ok  split_pathological\n");
}

void test_pad_overflow_guards(void) {
    /* huge target_length but reasonable: fill cycle covers exactly */
    assert_padded(osp_string_pad_start("x", 100, "ab"), 100, 0, "ab", 99, 'x');
    assert_padded(osp_string_pad_end("x", 100, "abc"), 100, 1, "abc", 0, 'x');

    /* exact-match target_length == strlen(s) returns dup of s */
    text_is(osp_string_pad_start("abc", 3, "x"), "abc");
    printf("  ok  pad_overflow_guards\n");
}

/* ---------- spec matrices on long and multi-byte inputs ---------- */

/* [BUILTIN-STRING-SEARCH] [BUILTIN-STRING-TAKE] [BUILTIN-STRING-DROP] on
   10000 bytes: take and drop rebuild the text at every count from INT64_MIN
   to INT64_MAX and the sides answer startsWith/endsWith; a needle at either
   end, one that matches everywhere but its last byte, one as long as the
   text and one longer, all answer by byte index. */
void test_long_search_matrix(void) {
    enum { BIG = 10000 };
    static const int64_t ns[] = {INT64_MIN, -1, 0, 1, 2, 9998, 9999, BIG, BIG + 1, INT64_MAX};
    char *s = make_repeat_a(BIG);
    for (size_t i = 0; i < sizeof ns / sizeof ns[0]; i++) {
        char *head = osp_string_take(s, ns[i]), *tail = osp_string_drop(s, ns[i]);
        assert(osp_strlen(head) + osp_strlen(tail) == BIG);
        assert(osp_string_starts_with(s, head) == 1 && osp_string_ends_with(s, tail) == 1);
        assert((head[0] == '\0') == (ns[i] <= 0) && (tail[0] == '\0') == (ns[i] >= BIG));
        release_test_buffer(head);
        release_test_buffer(tail);
    }
    assert(osp_string_index_of(s, "a") == 0);
    assert(osp_string_index_of(s, s) == 0);
    assert(osp_string_index_of(s, "aaaaaaaaab") == -1);
    assert(osp_string_index_of(s, "ba") == -1);
    char *longer = make_repeat_a(BIG + 1);
    assert(osp_string_index_of(s, longer) == -1 && osp_string_starts_with(s, longer) == 0);
    longer[BIG] = 'b';
    assert(osp_string_ends_with(s, longer) == 0 && osp_string_index_of(s, longer) == -1);
    release_test_buffer(longer);
    s[9999] = 'b';
    assert(osp_string_index_of(s, "ab") == 9998 && osp_string_index_of(s, "b") == 9999);
    assert(osp_string_ends_with(s, "ab") == 1 && osp_string_starts_with(s, "ab") == 0);
    s[9999] = 'a';
    s[0] = 'b';
    assert(osp_string_index_of(s, "ba") == 0 && osp_string_index_of(s, "bb") == -1);
    s[0] = 'a';
    release_test_buffer(s);
}

/* [BUILTIN-STRING-TAKE] [BUILTIN-STRING-DROP]: every byte count of a
   multi-byte text cuts at a character boundary, so take + drop rebuilds it
   and neither side starts on a continuation byte or ends on a lead byte. */
static void check_utf8_cuts(const char *s, int64_t len) {
    for (int64_t n = 0; n <= len; n++) {
        char *head = osp_string_take(s, n), *tail = osp_string_drop(s, n);
        int64_t hl = osp_strlen(head);
        assert(hl + osp_strlen(tail) == len && strncmp(s, head, (size_t)hl) == 0);
        assert(strcmp(s + hl, tail) == 0);
        if (hl > 0) assert((((unsigned char)tail[0]) & 0xC0) != 0x80);        /* a boundary */
        if (tail[0]) assert((((unsigned char)head[hl - 1]) & 0xC0) != 0xC0);  /* not a lead */
        release_test_buffer(head);
        release_test_buffer(tail);
    }
}

/* [BUILTIN-STRING-REVERSE] [BUILTIN-STRING-TOUPPERCASE] [BUILTIN-STRING-TOLOWERCASE]:
   byte order reversed exactly, and the ASCII case rules leave every
   multi-byte byte alone. */
static void check_utf8_bytes(const char *s, int64_t len) {
    char *up = osp_string_to_upper(s), *low = osp_string_to_lower(s);
    assert(strcmp(up, s) == 0 && strcmp(low, s) == 0);
    release_test_buffer(up);
    release_test_buffer(low);
    char *rev = osp_string_reverse(s), *back = osp_string_reverse(rev);
    for (int64_t i = 0; i < len; i++) assert(rev[i] == s[len - 1 - i]);
    assert(strcmp(back, s) == 0);
    release_test_buffer(rev);
    release_test_buffer(back);
}

/* [BUILTIN-STRING-SEARCH] each character's bytes are found at a lead
   position, start their own position, and end the text only as its last. */
static void check_utf8_search(const char *s, int64_t len) {
    for (int64_t i = 0; i < len; i++) {
        if (((unsigned char)s[i] & 0xC0) == 0x80) continue;
        int64_t width = 1;
        while (i + width < len && (((unsigned char)s[i + width] & 0xC0) == 0x80)) width++;
        char *one = osp_string_take(s + i, width);
        int64_t at = osp_string_index_of(s, one);
        assert(at >= 0 && memcmp(s + at, one, (size_t)width) == 0);
        assert(((unsigned char)s[at] & 0xC0) != 0x80);
        int ends = memcmp(s + len - width, s + i, (size_t)width) == 0; /* the last character's bytes */
        assert(osp_string_starts_with(s + i, one) == 1 && osp_string_ends_with(s, one) == ends);
        release_test_buffer(one);
    }
}

/* [BUILTIN-STRING-LENGTH] over multi-byte text of two, three and four byte
   characters: the length counts bytes, not characters. */
void test_utf8_byte_matrix(void) {
    static const char *const texts[] = {
        "\xe4\xb8\x96\xe7\x95\x8c",                 /* 世界 */
        "\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80",   /* é€😀 */
        "\xf0\x9f\x8e\x89\xf0\x9f\x8e\x89",        /* 🎉🎉 */
        "\xed\x95\x9c\xea\xb5\xad\xec\x96\xb4",    /* 한국어 */
        "\xd7\xa2\xd7\x91\xd7\x91\xd7\x99\xd7\xaa", /* עברית */
        "\xc2\x80\xc2\xbf\xdf\xbf\xe0\xa0\x80",    /* the smallest of each width */
    };
    for (size_t t = 0; t < sizeof texts / sizeof texts[0]; t++) {
        const char *s = texts[t];
        int64_t len = osp_strlen(s), chars = 0;
        for (int64_t i = 0; i < len; i++) chars += (((unsigned char)s[i] & 0xC0) != 0x80);
        assert(len > chars && osp_string_byte_length(s) == len && osp_string_is_empty(s) == 0);
        check_utf8_cuts(s, len);
        check_utf8_bytes(s, len);
        check_utf8_search(s, len);
    }
}
