// String parsing, splitting and joining: parseInt and parseFloat over every
// sign, prefix and byte mutation, split/lines/words, and join. Part of the string_runtime suite.

#include "string_tests_shared.h"

/* One strict-parse verdict per call. 71 is the untouched-output sentinel. */
static void int_is(const char *text, int64_t want) {
    int64_t v = 71;
    assert(osp_parse_int_strict(text, &v) == 0); assert(v == want);
}

static void int_rejects(const char *text) {
    int64_t v = 71;
    assert(osp_parse_int_strict(text, &v) != 0); assert(v == 71);
}

static void float_is(const char *text, double want) {
    double out;
    assert(osp_parse_float_strict(text, &out) == 0); assert(out == want);
}

static void float_between(const char *text, double lo, double hi) {
    double out;
    assert(osp_parse_float_strict(text, &out) == 0); assert(out > lo && out < hi);
}

static void float_rejects(const char *text) {
    double out;
    assert(osp_parse_float_strict(text, &out) != 0);
}

/* Every NULL-terminated entry is rejected. */
static void all_int_rejected(const char *const *texts) {
    for (size_t i = 0; texts[i] != NULL; i++) int_rejects(texts[i]);
}

static void all_float_rejected(const char *const *texts) {
    double out;
    for (size_t i = 0; texts[i] != NULL; i++) assert(osp_parse_float_strict(texts[i], &out) != 0);
}

void test_parse_int(void) {
    int_is("42", 42);
    int_is("-42", -42);
    int_is("+42", 42);
    int_is("0", 0);
    int_is("9223372036854775807", INT64_MAX);
    int_is("-9223372036854775808", INT64_MIN);

    /* rejections */
    static const char *const rejected[] = {
        "",
        "abc",
        "12abc",
        "abc12",
        " 42", /* leading space */
        "42 ", /* trailing space */
        "-", /* sign with no digits */
        "+",
        "9223372036854775808", /* overflow */
        "-9223372036854775809", /* underflow */
        NULL,
    };
    all_int_rejected(rejected);
    int_rejects(NULL); /* NULL text is rejected, output untouched */
    printf("  ok  parse_int_strict\n");
}

void test_parse_float(void) {
    float_between("3.14", 3.13, 3.15);
    float_is("0", 0.0);
    float_between("-2.5", -2.51, -2.49);
    float_between("1e3", 999.9, 1000.1);
    float_is(".5", 0.5);
    float_is("5.", 5.0);
    float_between("+1.25E-2", 0.0124, 0.0126);

    /* rejections */
    static const char *const rejected[] = {
        "",
        "abc",
        "3.14x", /* trailing junk */
        " 3.14", /* surrounding whitespace */
        "3.14 ",
        "nan", /* non-decimal spellings */
        "NaN",
        "inf",
        "-Infinity",
        "0x1p2", /* hexadecimal float */
        "1e9999", /* non-finite result */
        ".",
        "1e",
        "1e+",
        NULL,
    };
    all_float_rejected(rejected);
    float_rejects(NULL);
    assert(osp_parse_float_strict("1.0",     NULL) != 0);
    printf("  ok  parse_float_strict\n");
}

void test_split(void) {
    list_is(osp_string_split("a,b,c", ","), (const char *[]){"a", "b", "c", NULL});
    list_is(osp_string_split("hello", ","), (const char *[]){"hello", NULL});
    list_is(osp_string_split(",,", ","), (const char *[]){"", "", "", NULL});
    list_is(osp_string_split("foo::bar::baz", "::"), (const char *[]){"foo", "bar", "baz", NULL});

    /* error: empty separator */
    assert(osp_string_split("hello", "") == NULL);
    assert(osp_string_split(NULL,    ",") == NULL);
    printf("  ok  split\n");
}

void test_lines(void) {
    list_is(osp_string_lines("a\nb\nc"), (const char *[]){"a", "b", "c", NULL});

    /* trailing newline does NOT produce an empty final entry */
    list_is(osp_string_lines("a\nb\n"), (const char *[]){"a", "b", NULL});
    list_is(osp_string_lines(""), (const char *[]){NULL});
    list_is(osp_string_lines("single"), (const char *[]){"single", NULL});
    list_is(osp_string_lines(NULL), (const char *[]){NULL});
    printf("  ok  lines\n");
}

void test_words(void) {
    list_is(osp_string_words("a b c"), (const char *[]){"a", "b", "c", NULL});

    /* runs of whitespace collapse; empties dropped */
    list_is(osp_string_words("  hello\t\tworld  \n  goodbye  "), (const char *[]){"hello", "world", "goodbye", NULL});
    list_is(osp_string_words(""), (const char *[]){NULL});
    list_is(osp_string_words("   \t\n\r   "), (const char *[]){NULL});
    list_is(osp_string_words(NULL), (const char *[]){NULL});
    printf("  ok  words\n");
}

/* Splits `text` on `sep`, joins with `glue`, expects `want`. */
static void join_round_trip(const char *text, const char *sep, const char *glue, const char *want) {
    osp_string_list *list = osp_string_split(text, sep);
    text_is(osp_string_join(list, glue), want);
    osp_release(list);
}

void test_join(void) {
    /* Build a list manually and join it. */
    join_round_trip("a,b,c", ",", "-", "a-b-c");

    /* join round-trips split */
    join_round_trip("foo::bar::baz", "::", "::", "foo::bar::baz");

    /* empty list → "" */
    join_round_trip("", ",", "x", "");

    printf("  ok  join\n");
}

/* Append a borrowed word to a runtime list the way codegen stores strings. */
static OspreyList *push_word(OspreyList *list, const char *word) {
    return osprey_list_append_of(list, (int64_t)(intptr_t)word, 1);
}

void test_join_runtime_list(void) {
    /* NULL list → "" */
    text_is(osp_string_join_list(NULL, ", "), "");

    /* empty runtime list → "" */
    OspreyList *list = osprey_list_empty();
    text_is(osp_string_join_list(list, ", "), "");

    /* one word: the separator is never applied */
    list = push_word(list, "solo");
    text_is(osp_string_join_list(list, "-"), "solo");

    /* two words with a separator */
    const char second[] = "duo";
    list = push_word(list, second);
    char *out = osp_string_join_list(list, "-");
    assert(strcmp(out, "solo-duo") == 0);
    /* the result is a fresh allocation the caller owns, never an element */
    assert(out != second && out != (char *)(intptr_t)osprey_list_get(list, 0));
    out[0] = 'S';
    assert(strcmp(second, "duo") == 0);
    release_test_buffer(out);

    printf("  ok  join_runtime_list\n");
}

void test_parse_int_signs(void) {
    /* every legal digit pair */
    int_is("000", 0);
    int_is("-000", 0);
    int_is("+000", 0);
    int_is("1", 1);
    int_is("-1", -1);
    /* boundary at INT64_MAX one-off */
    int_is("9223372036854775806", 9223372036854775806LL); /* MAX-1 */
    int_is("9223372036854775807", INT64_MAX); /* MAX */
    /* one digit past MAX still rejects */
    int_rejects("9223372036854775808");
    /* INT64_MIN */
    int_is("-9223372036854775808", INT64_MIN);
    /* one digit past MIN rejects */
    int_rejects("-9223372036854775809");
    /* leading zeros are OK */
    int_is("00042", 42);
    int_is("-00042", -42);
    /* lone sign, sign + non-digit, embedded sign, hex, unicode digit rejected */
    static const char *const rejected[] = {"-", "+", "-x", "1-2", "0x10",
        "\xef\xbc\x91", /* full-width '1' */ NULL};
    all_int_rejected(rejected);
    printf("  ok  parse_int_signs (boundary + sign + leading zeros + rejection)\n");
}

void test_parse_int_long_prefixes(void) {
    const char *accepted[] = {"0000000000000000000000000000000000000",
        "+000000000000000000009223372036854775807",
        "-000000000000000000009223372036854775808", "999999999", "1000000000",
        "1000000001", "999999999999999999", "1000000000000000000"};
    const int64_t expected[] = {0, INT64_MAX, INT64_MIN, 999999999, 1000000000,
        1000000001, 999999999999999999LL, 1000000000000000000LL};
    const char *const rejected[] = {"000000000000000000009223372036854775808",
        "-000000000000000000009223372036854775809",
        "10000000000000000000", "-10000000000000000000",
        "00000000000000000000x", "123456789012345678x", "-000+1", NULL};
    for (size_t i = 0; i < sizeof(accepted) / sizeof(*accepted); i++) int_is(accepted[i], expected[i]);
    all_int_rejected(rejected);
}

/* libc supplies the independent value/range oracle; Osprey rejects whitespace. */
static void check_parse_int_oracle(const char *text) {
    char *end = NULL;
    errno = 0;
    long long expected = strtoll(text, &end, 10);
    int valid = end != text && *end == 0 && errno != ERANGE && !isspace((unsigned char)*text);
    int64_t value = 71;
    assert((osp_parse_int_strict(text, &value) == 0) == valid);
    assert(value == (valid ? (int64_t)expected : 71));
}

void test_parse_int_byte_mutations(void) {
    const char *seeds[] = {"9223372036854775807", "-9223372036854775808",
        "+000000000000000000000000000000000000000000009223372036854775807"};
    for (size_t seed = 0; seed < sizeof(seeds) / sizeof(*seeds); seed++) {
        for (size_t at = 0; at < strlen(seeds[seed]); at++) {
            for (unsigned byte = 0; byte <= 255; byte++) {
                char text[96];
                strcpy(text, seeds[seed]);
                text[at] = (char)byte;
                check_parse_int_oracle(text);
            }
        }
    }
    assert(osp_parse_int_strict("1", NULL) != 0);
}

/* ---------- spec matrices ---------- */

/* One parseInt row: ok = 0 means Error, and the output word stays untouched. */
typedef struct { const char *text; int64_t want; int ok; } int_row;

/* [BUILTIN-STRING-PARSEINT] base-10 signed integers over every shape: either
   sign, leading zeros, the int64 limits one digit inside and outside, the
   int32 edges, and every rejected neighbour (whitespace, a lone or doubled
   sign, another base, a decimal point, non-ASCII digits). */
void test_parse_int_matrix(void) {
    static const int_row rows[] = {
        {"0", 0, 1}, {"-0", 0, 1}, {"+0", 0, 1}, {"1", 1, 1}, {"-1", -1, 1}, {"+1", 1, 1},
        {"007", 7, 1}, {"-007", -7, 1}, {"+007", 7, 1}, {"9223372036854775807", INT64_MAX, 1},
        {"+9223372036854775807", INT64_MAX, 1}, {"-9223372036854775808", INT64_MIN, 1},
        {"9223372036854775808", 0, 0}, {"-9223372036854775809", 0, 0}, {"18446744073709551615", 0, 0},
        {"2147483647", 2147483647, 1}, {"2147483648", 2147483648, 1}, {"-2147483648", -2147483648, 1},
        {"-2147483649", -2147483649, 1}, {" 1", 0, 0}, {"1 ", 0, 0}, {"1\t", 0, 0}, {"\n1", 0, 0},
        {"\xc2\xa0" "1", 0, 0}, {"", 0, 0}, {"-", 0, 0}, {"+", 0, 0}, {"+-1", 0, 0}, {"-+1", 0, 0},
        {"--1", 0, 0}, {"1-", 0, 0}, {"0x1F", 0, 0}, {"1.0", 0, 0}, {"1e3", 0, 0}, {"1_000", 0, 0},
        {"\xef\xbc\x91", 0, 0}, {"1,000", 0, 0}, {"+00000000000000000000000000000000000001", 1, 1},
        {"-00000000000000000000000000000000000000", 0, 1},
        {"00000000000000000000000000000000000009223372036854775807", INT64_MAX, 1},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        int64_t v = 71;
        assert((osp_parse_int_strict(rows[i].text, &v) == 0) == rows[i].ok);
        assert(v == (rows[i].ok ? rows[i].want : 71));
    }
}

/* One parseFloat row: ok = 0 means Error and the output stays untouched. */
typedef struct { const char *text; int ok; } float_row;

/* [BUILTIN-STRING-PARSEFLOAT] the decimal grammar sign? (digits ('.' digits?)?
   | '.' digits) exponent? over every shape; surrounding whitespace, NaN,
   infinity, hexadecimal, a malformed exponent, doubled signs or dots and
   non-ASCII digits are Errors, as is a non-finite result. Every accepted text
   reads back through strtod as itself. */
void test_parse_float_matrix(void) {
    static const float_row rows[] = {
        {"0", 1}, {"-0", 1}, {"+0", 1}, {"1", 1}, {"-1", 1}, {"+1", 1}, {".5", 1}, {"5.", 1},
        {"5.5", 1}, {"0.5", 1}, {"000.000", 1}, {"1e3", 1}, {"1E3", 1}, {"1e+3", 1}, {"1e-3", 1},
        {"1.e3", 1}, {".5e1", 1}, {"-.5", 1}, {"+.5e+1", 1}, {"1.7976931348623157e308", 1},
        {"4.9e-324", 1}, {"1e-400", 1}, {"2.2250738585072014e-308", 1},
        {"123456789012345678901234567890", 1},
        {"", 0}, {".", 0}, {"e3", 0}, {"1e", 0}, {"1e+", 0}, {"1e-", 0}, {"1ee3", 0}, {"1e3.5", 0},
        {"1e3e4", 0}, {"+-.5", 0}, {"--5", 0}, {"++5", 0}, {" 1", 0}, {"1 ", 0}, {"1\n", 0}, {"\t1", 0},
        {"nan", 0}, {"NaN", 0}, {"nan(1)", 0}, {"inf", 0}, {"-inf", 0}, {"Infinity", 0}, {"INF", 0},
        {"+INF", 0}, {"0x1p2", 0}, {"0x10", 0}, {"0X1.8p1", 0}, {"1e9999", 0}, {"-1e9999", 0},
        {"1,5", 0}, {"1d5", 0}, {"1.5.5", 0}, {"..5", 0}, {"5..", 0}, {"1f", 0}, {"1L", 0},
        {"\xd9\xa1", 0}, {"\xc2\xa0" "1", 0},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        double out = NAN;
        assert((osp_parse_float_strict(rows[i].text, &out) == 0) == rows[i].ok);
        if (rows[i].ok) assert(out == strtod(rows[i].text, NULL));
        else assert(out != out);
    }
}

/* One split row: `in` cut on `sep` yields the NULL-terminated `parts`. */
typedef struct { const char *in; const char *sep; const char *parts[8]; } split_row;

/* One list row for lines and words, which take no separator. */
typedef struct { const char *in; const char *parts[8]; } list_row;

static void check_splits(const split_row *rows, size_t n) {
    for (size_t i = 0; i < n; i++) list_is(osp_string_split(rows[i].in, rows[i].sep), rows[i].parts);
}

/* [BUILTIN-STRING-SPLIT]: cuts on every occurrence, adjacent, leading and
   trailing ones included; a multi-byte or invalid-byte separator works by
   bytes; a text without the separator is one piece; an empty separator is
   the one Error. */
void test_split_matrix(void) {
    static const split_row rows[] = {
        {"a,b,c", ",", {"a", "b", "c", NULL}},
        {",", ",", {"", "", NULL}},
        {"", ",", {""}},
        {"a", ",", {"a", NULL}},
        {"::", "::", {"", "", NULL}},
        {"a::b::c", "::", {"a", "b", "c", NULL}},
        {"a:b:c", "::", {"a:b:c", NULL}},
        {"\xc3\xa9x\xc3\xa9", "\xc3\xa9", {"", "x", ""}},
        {"\xff\xff", "\xff", {"", "", "", NULL}},
        {"a\n\nb", "\n\n", {"a", "b", NULL}},
        {"a,b,,c,", ",", {"a", "b", "", "c", "", NULL}},
        {"abc", "abc", {"", "", NULL}},
        {"ab", "abcdefgh", {"ab", NULL}},
        {"aaa", "aa", {"", "a", NULL}},
        {"aXXbXXc", "XX", {"a", "b", "c", NULL}},
    };
    check_splits(rows, sizeof rows / sizeof rows[0]);
    assert(osp_string_split("a,b", "") == NULL);
    assert(osp_string_split("a,b", NULL) == NULL);
}

static void check_lists(osp_string_list *(*fn)(const char *), const list_row *rows, size_t n) {
    for (size_t i = 0; i < n; i++) list_is(fn(rows[i].in), rows[i].parts);
}

/* [BUILTIN-STRING-LINES]: cuts on "\n" alone; a trailing newline adds no
   empty final line, an interior one does, and "\r" is an ordinary byte. */
void test_lines_matrix(void) {
    static const list_row rows[] = {
        {"a\nb\nc", {"a", "b", "c", NULL}},
        {"a\nb\n", {"a", "b", NULL}},
        {"", {NULL}},
        {"single", {"single", NULL}},
        {"\n", {""}},
        {"\n\n", {"", "", NULL}},
        {"a\n\nb", {"a", "", "b", NULL}},
        {"\n a", {"", " a", NULL}},
        {"a\r\nb\r\n", {"a\r", "b\r", NULL}},
        {"a\r\nb", {"a\r", "b", NULL}},
        {"\n\na\n\n", {"", "", "a", "", NULL}},
        {"\xc3\xa9\n\xc3\xa9", {"\xc3\xa9", "\xc3\xa9", NULL}},
        {NULL, {NULL}},
    };
    check_lists(osp_string_lines, rows, sizeof rows / sizeof rows[0]);
}

/* [BUILTIN-STRING-WORDS]: runs of the six ASCII whitespace bytes separate
   words and empty results are dropped; other bytes, UTF-8 spaces and
   controls included, are word bytes. */
void test_words_matrix(void) {
    static const list_row rows[] = {
        {"a b c", {"a", "b", "c", NULL}},
        {"  hello\t\tworld  \n  goodbye  ", {"hello", "world", "goodbye", NULL}},
        {"", {NULL}},
        {"   \t\n\r   ", {NULL}},
        {NULL, {NULL}},
        {"a\tb\nc\rd\ve\ff", {"a", "b", "c", "d", "e", "f", NULL}},
        {"a  b", {"a", "b", NULL}},
        {"\xc2\xa0" "a\xc2\xa0", {"\xc2\xa0" "a\xc2\xa0", NULL}},
        {"a\xff" "b", {"a\xff" "b", NULL}},
        {" one", {"one", NULL}},
        {"x", {"x", NULL}},
        {"\v\f", {NULL}},
        {"a\x01" "b c", {"a\x01" "b", "c", NULL}},
    };
    check_lists(osp_string_words, rows, sizeof rows / sizeof rows[0]);
}

/* One join row: `in` split on `sep`, joined with `glue`, reads as `want`. */
typedef struct { const char *in; const char *sep; const char *glue; const char *want; } join_row;

/* [BUILTIN-STRING-JOIN]: the separator goes between each pair, so one piece
   gets none and an empty list gives ""; an empty glue concatenates; split
   then join with the same separator restores the text. */
void test_join_matrix(void) {
    static const join_row rows[] = {
        {"a,b,c", ",", "-", "a-b-c"}, {"", ",", "x", ""}, {",", ",", "-", "-"}, {"a,b,", ",", "", "ab"},
        {",a", ",", "+", "+a"}, {"a", ",", "??", "a"}, {"::", "::", "::", "::"}, {"a,b", ",", ", ", "a, b"},
        {"", ",", "", ""}, {"a,b,c", ",", "::", "a::b::c"}, {"a,,c", ",", "-", "a--c"}, {",,", ",", "-", "--"},
    };
    for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        osp_string_list *list = osp_string_split(rows[i].in, rows[i].sep);
        text_is(osp_string_join(list, rows[i].glue), rows[i].want);
        osp_release(list);
    }
    text_is(osp_string_join(NULL, "-"), "");
}

/* [PORT-STRING-NUL-OPERATIONS] the numeric parsers reject an embedded NUL
   anywhere in the managed extent instead of accepting the prefix that the C
   terminator would hide, and leave their output untouched. */
void test_parsers_reject_embedded_nul(void) {
    static const char twelve_nul[] = {'1', '2', '\0'}, one_nul_nul[] = {'1', '\0', '\0'};
    char *a = owned_bytes(twelve_nul, 3), *b = owned_bytes(one_nul_nul, 3), *c = owned_bytes("\0", 1);
    char *d = owned_bytes("12", 2), *e = owned_bytes("1.\0", 3), *f = owned_bytes("1.5", 3);
    int64_t i = 71;
    double x = 1.0;
    assert(osp_parse_int_strict(a, &i) != 0 && i == 71);
    assert(osp_parse_int_strict(b, &i) != 0 && i == 71);
    assert(osp_parse_int_strict(c, &i) != 0 && i == 71);
    assert(osp_parse_int_strict(d, &i) == 0 && i == 12);
    assert(osp_parse_float_strict(a, &x) != 0 && x == 1.0);
    assert(osp_parse_float_strict(e, &x) != 0 && x == 1.0);
    assert(osp_parse_float_strict(c, &x) != 0 && x == 1.0);
    assert(osp_parse_float_strict(f, &x) == 0 && x == 1.5);
    release_test_buffer(a); release_test_buffer(b); release_test_buffer(c);
    release_test_buffer(d); release_test_buffer(e); release_test_buffer(f);
}
