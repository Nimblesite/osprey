/*
 * Implements [BUILTIN-STRING-INSPECTION], [BUILTIN-STRING-SEARCH],
 * [BUILTIN-STRING-CURSOR], [BUILTIN-STRING-SUBSTRINGS],
 * [BUILTIN-STRING-TRANSFORM], and [BUILTIN-STRING-PARSING].
 * Scalar (string -> string / bool / int) helpers exposed to Osprey IR.
 * List-returning helpers live in string_runtime_list.c.
 *
 * Conventions: owned text retains its byte length in GC/ARC metadata; borrowed
 * C text is terminated. Produced text is managed, and callers release its owner.
 */

#include <ctype.h>
#include <float.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "float_spelling.h"
#include "utf8_encode.h"
#include "string_runtime.h"
#include "memory_hooks.h"
#include "memory_refused.h"
#include "string_piece.h"
#include "string_search.h"

// [PORT-STRING-NUL-OPERATIONS] Every produced text value owns its exact byte length.
char *osp_string_alloc_internal(size_t n) {
    if (n >= UINT32_MAX) return NULL;
    char *out = osp_alloc_string(n + 1);
    if (out) out[n] = '\0';
    return out;
}

char *osp_string_dup_internal(const char *s, size_t n) {
    char *out = osp_string_alloc_internal(n);
    if (!out || !n) return out;
    memcpy(out, s, n);
    if (__builtin_expect(!osp_has_nul_string(), 1) && memchr(s, '\0', n)) osp_mark_nul_string();
    return out;
}

/* [MEM-REFUSED-STOP] See string_runtime.h. */
char *osp_string_alloc_for_compiled(size_t n) {
    return osp_alloc_checked(osp_string_alloc_internal(n), "text", n < SIZE_MAX ? n + 1 : n);
}

char *osp_string_dup_for_compiled(const char *s, size_t n) {
    return osp_alloc_checked(osp_string_dup_internal(s, n), "text", n < SIZE_MAX ? n + 1 : n);
}

/* [PORT-STRING-NUL-CODEGEN] Materialize a byte slice with exact length metadata. */
char *osp_string_from_bytes(const char *s, int64_t len) {
    return (s && len >= 0) ? osp_string_dup_for_compiled(s, (size_t)len) : osp_string_empty_internal();
}

/* [IOS-HOST-IMPORTS] Copy borrowed host text into the selected managed backend. */
char *osp_host_string_copy(const char *s) {
    return s ? osp_string_dup_internal(s, (size_t)osp_strlen(s)) : NULL;
}

char *osp_string_empty_internal(void) { return osp_string_dup_for_compiled("", 0); }
int osp_is_ws_internal(unsigned char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}
/* ---------- inspection / search (total) ---------- */

/* Byte length (see header), 0 of NULL. The heap knows it; a text of the program itself is walked. */
int64_t osp_strlen(const char *s) {
    if (!s) return 0;
    int64_t owned = osp_mem_string_length(s);
    return owned >= 0 ? owned : (int64_t)strlen(s);
}

// [PORT-STRING-NUL-CODEGEN] Compare and concatenate complete byte spans.
int32_t osp_string_compare(const char *left, const char *right) {
    if (left == right) return 0;
    if (!left || !right) return left ? 1 : -1;
    const unsigned char *a = (const unsigned char *)left, *b = (const unsigned char *)right;
    while (*a == *b && *a) { ++a; ++b; }
    if (*a != *b) return (int32_t)*a - (int32_t)*b;
    if (__builtin_expect(!osp_has_nul_string(), 1)) return 0;
    size_t n = (size_t)osp_strlen(left), m = (size_t)osp_strlen(right);
    int prefix = memcmp(left, right, n < m ? n : m);
    return prefix != 0 ? prefix : (n > m) - (n < m);
}

char *osp_string_concat(const char *left, const char *right) {
    if (!left || !right) return NULL;
    size_t n = (size_t)osp_strlen(left), m = (size_t)osp_strlen(right);
    char *out = osp_string_alloc_for_compiled(osp_text_total(n, m));
    memcpy(out, left, n);
    memcpy(out + n, right, m);
    return out;
}

/* [STRING-INTERPOLATION] Concatenate `count` strings with one allocation and
   no format parsing (#510); caches up to 16 part lengths on the stack. */
char *osp_string_concat_parts(int64_t count, const char *const *parts) {
    if (count <= 0 || !parts) return osp_string_empty_internal();
    size_t stack_lens[16];
    size_t total = 0;
    for (int64_t i = 0; i < count; i++) {
        size_t n = parts[i] ? (size_t)osp_strlen(parts[i]) : 0;
        if (i < 16) stack_lens[i] = n;
        total = osp_text_total(total, n);
    }
    char *out = osp_string_alloc_for_compiled(total), *w = out;
    for (int64_t i = 0; i < count; i++) {
        size_t n = i < 16 ? stack_lens[i] : (parts[i] ? (size_t)osp_strlen(parts[i]) : 0);
        if (n) { memcpy(w, parts[i], n); w += n; }
    }
    return out;
}

int64_t osp_string_is_empty(const char *s) {
    if (!s) return 1;
    return osp_strlen(s) == 0;
}

int64_t osp_string_starts_with(const char *s, const char *prefix) {
    if (!s || !prefix) return 0;
    const unsigned char *a = (const unsigned char *)s, *p = (const unsigned char *)prefix;
    while (*p && *a == *p) { a++; p++; }
    if (*p) return 0;
    int64_t plen = osp_mem_string_length_if_nul(prefix);
    return plen < 0 ? 1 : (size_t)osp_strlen(s) >= (size_t)plen && memcmp(s, prefix, (size_t)plen) == 0;
}

int64_t osp_string_ends_with(const char *s, const char *suffix) {
    if (!s || !suffix) return 0;
    size_t n = (size_t)osp_strlen(s), tail = (size_t)osp_strlen(suffix);
    return n >= tail && memcmp(s + n - tail, suffix, tail) == 0;
}

/* Returns first byte-index of needle in s, or -1 if absent. Empty needle = 0. */
int64_t osp_string_index_of(const char *s, const char *needle) {
    if (!s || !needle) return -1;
    const char *hit = osp_string_find_internal(s, (size_t)osp_strlen(s), needle, (size_t)osp_strlen(needle));
    return hit ? (int64_t)(hit - s) : -1;
}

/* Single non-NUL byte search: uses strchr directly on C/rodata text, memchr on owned text. */
int64_t osp_string_index_of_byte(const char *s, int32_t byte) {
    if (!s) return -1;
    int64_t owned = osp_mem_string_length_if_nul(s);
    const char *hit = owned < 0 ? strchr(s, byte) : (const char *)memchr(s, byte, (size_t)owned);
    return hit ? (int64_t)(hit - s) : -1;
}

/* ---------- substrings (total) ---------- */

/* A cut never splits a UTF-8 character: it moves forward past the character's
 * continuation bytes, so take(s, n) + drop(s, n) == s and drop(s, 1) advances. */
static size_t osp_string_cut(const char *s, size_t cut) {
    while (((unsigned char)s[cut] & 0xC0) == 0x80) cut++;
    return cut;
}

char *osp_string_take(const char *s, int64_t n) {
    if (!s) return osp_string_empty_internal();
    size_t len = (size_t)osp_strlen(s);
    if (n <= 0) return osp_string_empty_internal();
    return string_piece(s, (size_t)n >= len ? len : osp_string_cut(s, (size_t)n));
}

char *osp_string_drop(const char *s, int64_t n) {
    if (!s) return osp_string_empty_internal();
    size_t len = (size_t)osp_strlen(s);
    if (n <= 0) return string_piece(s, len);
    if ((size_t)n >= len) return osp_string_empty_internal();
    size_t cut = osp_string_cut(s, (size_t)n);
    return string_piece(s + cut, len - cut);
}

/* substring: returns NULL on out-of-range or inverted indices.
 * Caller emits IndexOutOfRange when NULL. */
char *osp_string_substring(const char *s, int64_t start, int64_t end) {
    if (!s) return NULL;
    size_t len = (size_t)osp_strlen(s);
    if (start < 0 || end < start || (size_t)end > len) return NULL;
    return string_piece(s + start, (size_t)(end - start));
}

/* ---------- transformation (total) ---------- */

/* ASCII case conversion [BUILTIN-STRING-TOUPPERCASE]. */
static char *string_case(const char *s, int (*convert)(int)) {
    if (!s) return osp_string_empty_internal();
    size_t n = (size_t)osp_strlen(s);
    char *out = osp_string_dup_for_compiled(s, n);
    for (size_t i = 0; i < n; i++) out[i] = (char)convert((unsigned char)out[i]);
    return out;
}

char *osp_string_to_upper(const char *s) { return string_case(s, toupper); }
char *osp_string_to_lower(const char *s) { return string_case(s, tolower); }

/* ASCII trimming [BUILTIN-STRING-TRIMSTART] [BUILTIN-STRING-TRIMEND]: each
 * requested side is cut at its outermost non-whitespace byte. */
static char *string_trim(const char *s, int at_start, int at_end) {
    if (!s) return osp_string_empty_internal();
    size_t end = (size_t)osp_strlen(s), start = 0;
    if (at_start) while (start < end && osp_is_ws_internal((unsigned char)s[start])) start++;
    if (at_end) while (end > start && osp_is_ws_internal((unsigned char)s[end - 1])) end--;
    return string_piece(s + start, end - start);
}

char *osp_string_trim_start(const char *s) { return string_trim(s, 1, 0); }
char *osp_string_trim_end(const char *s) { return string_trim(s, 0, 1); }
char *osp_string_trim(const char *s) { return string_trim(s, 1, 1); }

char *osp_string_reverse(const char *s) {
    if (!s) return osp_string_empty_internal();
    size_t len = (size_t)osp_strlen(s);
    char *out = osp_string_alloc_for_compiled(len);
    for (size_t i = 0; i < len; i++) out[i] = s[len - 1 - i];
    out[len] = '\0';
    return out;
}

/* ---------- transformation (fallible) ----------
 * NULL return = caller should emit InvalidArgument. */

char *osp_string_replace(const char *s, const char *needle, const char *replacement) {
    if (!s || !needle || !replacement) return NULL;
    size_t slen = (size_t)osp_strlen(s), nlen = (size_t)osp_strlen(needle), rlen = (size_t)osp_strlen(replacement);
    if (nlen == 0) return NULL;
    size_t count = osp_string_count_internal(s, slen, needle, nlen);
    size_t kept = slen - count * nlen;
    if (kept >= UINT32_MAX || (rlen && count > (UINT32_MAX - 1 - kept) / rlen)) return NULL;
    size_t out_len = kept + count * rlen;
    char *out = osp_string_alloc_for_compiled(out_len), *w = out;
    size_t offset = 0;
    const char *hit;
    while ((hit = osp_string_find_internal(s + offset, slen - offset, needle, nlen)) != NULL) {
        size_t before = (size_t)(hit - s) - offset;
        memcpy(w, s + offset, before); w += before;
        memcpy(w, replacement, rlen); w += rlen; offset = (size_t)(hit - s) + nlen;
    }
    memcpy(w, s + offset, slen - offset);
    return out;
}

char *osp_string_repeat(const char *s, int64_t n) {
    if (!s || n < 0) return NULL;
    if (n == 0) return osp_string_empty_internal();
    size_t len = (size_t)osp_strlen(s);
    if (len == 0) return osp_string_empty_internal();
    if ((uint64_t)n > (UINT32_MAX - 1) / len) return NULL;
    size_t out_len = len * (size_t)n;
    char *out = osp_string_alloc_for_compiled(out_len);
    for (int64_t i = 0; i < n; i++) memcpy(out + (size_t)i * len, s, len);
    out[out_len] = '\0';
    return out;
}

static char *string_pad(const char *s, int64_t target, const char *fill, int at_start) {
    if (!s || !fill || osp_strlen(fill) == 0) return NULL;
    if (target > 0 && (uint64_t)target >= UINT32_MAX) return NULL;
    size_t n = (size_t)osp_strlen(s), width = (size_t)osp_strlen(fill);
    if (target <= 0 || (size_t)target <= n) return osp_string_dup_for_compiled(s, n);
    size_t padding = (size_t)target - n;
    char *out = osp_string_alloc_for_compiled((size_t)target);
    memcpy(out + (at_start ? padding : 0), s, n);
    for (size_t i = 0; i < padding; i++) out[(at_start ? 0 : n) + i] = fill[i % width];
    return out;
}

char *osp_string_pad_start(const char *s, int64_t target, const char *fill) {
    return string_pad(s, target, fill, 1);
}

char *osp_string_pad_end(const char *s, int64_t target, const char *fill) {
    return string_pad(s, target, fill, 0);
}
/* ---------- parsing ---------- */

#include "string_parse_int.h"

int64_t osp_parse_int_strict(const char *s, int64_t *out) {
    int64_t length = osp_mem_string_length_if_nul(s);
    if (length > 0 && memchr(s, '\0', (size_t)length)) return 1;
    return osp_parse_int_cstr(s, out);
}

/* [BUILTIN-STRING-PARSEFLOAT] decimal grammar:
 *   sign? (digits ('.' digits?)? | '.' digits) exponent?
 * where exponent is [eE] sign? digits. Validate before strtod so its
 * whitespace, infinity/NaN, and hexadecimal extensions are not exposed. */
/* Advances *p past a run of ASCII digits and answers how many it skipped. */
static int skip_digits(const unsigned char **p) {
    int n = 0;
    while (**p >= '0' && **p <= '9') {
        n++;
        (*p)++;
    }
    return n;
}

static int osp_is_decimal_float(const char *s) {
    const unsigned char *p = (const unsigned char *)s;
    if (*p == '+' || *p == '-') p++;
    int whole_digits = skip_digits(&p);
    int fractional_digits = 0;
    if (*p == '.') {
        p++;
        fractional_digits = skip_digits(&p);
    }
    if (whole_digits == 0 && fractional_digits == 0) return 0;
    if (*p == 'e' || *p == 'E') {
        p++;
        if (*p == '+' || *p == '-') p++;
        if (skip_digits(&p) == 0) return 0;
    }
    return *p == '\0';
}

int64_t osp_parse_float_strict(const char *s, double *out) {
    if (!s || !out || memchr(s, '\0', (size_t)osp_strlen(s)) || !osp_is_decimal_float(s)) return 1;
    char *endp = NULL;
    double v = strtod(s, &endp);
    if (!endp || *endp != '\0' || endp == s) return 1;
    if (v != v || v > DBL_MAX || v < -DBL_MAX) return 1;
    *out = v;
    return 0;
}

/* Formats a spelled float so whole-valued floats keep a visible ".0" —
 * without this, 3.0 yields "3", indistinguishable from int 3 in user output
 * [TYPE-NUMERIC-PRINT]. The copy is malloc'd and owned by the caller. NaN /
 * +inf / -inf pass through unchanged. */
int osp_float_marker_internal(char *buf, int n, size_t cap) {
    if (n < 0 || (size_t)n >= cap) return -1;
    int has_marker = 0;
    for (const char *p = buf; *p; p++) {
        if (*p == '.' || *p == 'e' || *p == 'E' || *p == 'n' || *p == 'i') {
            has_marker = 1;
            break;
        }
    }
    if (!has_marker && (size_t)n + 2 >= cap) return -1;
    if (!has_marker) {
        memcpy(buf + n, ".0", 3);
        n += 2;
    }
    return n;
}

static char *float_string(char *buf, int n, size_t cap) {
    n = osp_float_marker_internal(buf, n, cap);
    return n < 0 ? NULL : osp_string_dup_for_compiled(buf, (size_t)n);
}

char *osp_float_to_string(double d) {
    char buf[64];
    return float_string(buf, osp_float_spelling(d, buf, sizeof(buf)), sizeof(buf));
}

char *osp_float32_to_string(float value) {
    char buf[64];
    return float_string(buf, osp_float32_spelling(value, buf, sizeof(buf)), sizeof(buf));
}

char *osp_float16_to_string(uint16_t bits) {
    char buf[64];
    return float_string(buf, osp_float16_spelling(bits, buf, sizeof(buf)), sizeof(buf));
}

/* ---------- O(1) byte / codepoint cursor (BUILTIN-STRING-CURSOR) ----------
 * The irreducible primitive layer a pure-Osprey parser walks input with; every
 * higher op (take/drop/substring) allocates, these do not. The fallible three
 * report through `int64_t *out` + a returned `const char *` message (NULL on
 * success); the message is a static .rodata string (process lifetime). The
 * codegen side (strings.rs `cursor_int`) lowers that into the Result errmsg
 * slot — see docs/specs/runtime/0012-Built-InFunctions.md (Cursor Access). */

int64_t osp_string_byte_length(const char *s) {
    if (!s) return 0;
    return osp_strlen(s);
}

/* Whether s[0..i] holds no NUL. Then the text is longer than i, and its length
 * need not be asked for: a scan looks at the first few bytes again and again. */
#define OSP_NEAR_START 16
static int reaches(const char *s, int64_t i) {
    if (i >= OSP_NEAR_START) return 0;
    for (int64_t k = 0; k <= i; k++) {
        if (s[k] == '\0') return 0;
    }
    return 1;
}

/* Shared cursor prologue: answers the caller's static message for a null
 * operand or an out-of-range index, NULL when the read may proceed. */
static const char *cursor_error(const char *s, const int64_t *out, int64_t i,
                                const char *null_msg, const char *range_msg) {
    if (!s || !out) return null_msg;
    if (i < 0 || (!reaches(s, i) && i >= osp_strlen(s))) return range_msg;
    return NULL;
}

const char *osp_string_byte_at(const char *s, int64_t i, int64_t *out) {
    const char *err = cursor_error(s, out, i, "byteAt: null string", "byteAt: index out of range");
    if (err) return err;
    *out = (int64_t)(unsigned char)s[i];
    return NULL;
}

/* UTF-8 bytes a lead byte begins, or 0 when it is not a valid lead. */
static int osp_utf8_lead_width(unsigned char b) {
    if (b < 0x80) return 1;
    if ((b & 0xE0) == 0xC0) return 2;
    if ((b & 0xF0) == 0xE0) return 3;
    if ((b & 0xF8) == 0xF0) return 4;
    return 0;
}

const char *osp_string_codepoint_at(const char *s, int64_t byte_index, int64_t *out) {
    const char *err = cursor_error(s, out, byte_index, "codePointAt: null string", "codePointAt: index out of range");
    if (err) return err;
    int64_t len = osp_strlen(s);
    const unsigned char *p = (const unsigned char *)s + byte_index;
    int width = osp_utf8_lead_width(p[0]);
    if (width == 0) return "codePointAt: invalid UTF-8 lead byte";
    if (byte_index + width > len) return "codePointAt: truncated codepoint";
    int64_t cp = (int64_t)(p[0] & (0x7F >> width));
    for (int k = 1; k < width; k++) {
        if ((p[k] & 0xC0) != 0x80) return "codePointAt: invalid continuation byte";
        cp = (cp << 6) | (int64_t)(p[k] & 0x3F);
    }
    if (width == 1) cp = p[0];
    const int64_t minimum = width == 1 ? 0 : width == 2 ? 0x80 : width == 3 ? 0x800 : 0x10000;
    if (cp < minimum || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) {
        return "codePointAt: invalid UTF-8 sequence";
    }
    *out = cp;
    return NULL;
}

const char *osp_string_codepoint_width(int64_t cp, int64_t *out) {
    if (!out) return "codePointWidth: null out";
    if (cp < 0 || cp > 0x10FFFF) return "codePointWidth: code point out of range";
    if (cp >= 0xD800 && cp <= 0xDFFF) return "codePointWidth: surrogate is not a scalar";
    *out = cp <= 0x7F ? 1 : cp <= 0x7FF ? 2 : cp <= 0xFFFF ? 3 : 4;
    return NULL;
}

char *osp_string_from_codepoint(int64_t cp) {
    /* [BUILTIN-STRING-FROMCODEPOINT] U+0000 cannot inhabit this runtime's
     * NUL-terminated string ABI: returning "\0" would be the empty string. */
    if (cp <= 0 || cp > 0x10FFFF) return NULL;
    if (cp >= 0xD800 && cp <= 0xDFFF) return NULL;
    char buf[5];
    size_t n = utf8_encode((unsigned long)cp, buf);
    buf[n] = '\0';
    return osp_string_dup_for_compiled(buf, n);
}

/* Interpolation formatting (see string_runtime.h for why these exist). The
   format string is codegen-built and contains only `%s` holes plus escaped
   literal text, so the varargs are always `const char *`. */
int64_t osp_format_size(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(NULL, 0, fmt, ap);
    va_end(ap);
    return n < 0 ? 0 : (int64_t)n;
}

void osp_format_into(char *buf, int64_t cap, const char *fmt, ...) {
    if (buf == NULL || cap <= 0) return;
    va_list ap;
    va_start(ap, fmt);
    (void)vsnprintf(buf, (size_t)cap, fmt, ap);
    va_end(ap);
}

// The escape a string literal spells for byte `c`, or NULL when `c` stands for
// itself [LEX-STRING-LITERAL].
static const char *osp_literal_escape(unsigned char c) {
    switch (c) {
    case '"': return "\\\"";
    case '\\': return "\\\\";
    case '\n': return "\\n";
    case '\r': return "\\r";
    case '\t': return "\\t";
    case 0x1b: return "\\e";
    case '\0': return "\\0";
    default: return NULL;
    }
}

// A string as it reads inside a record, variant or list: in quotes, escaped
// as its literal is written, so `{ why: "a\"b" }` reads back unambiguously.
// `quoted == 0` answers a fresh copy, so both shapes own a new string.
// Implements [BUILTIN-PRINT-FORM].
char *osp_string_show(const char *s, int64_t quoted) {
    size_t n = s ? (size_t)osp_strlen(s) : 0;
    if (!quoted) return osp_string_dup_for_compiled(s, n);
    size_t total = 2;
    for (size_t i = 0; i < n; i++) total += osp_literal_escape((unsigned char)s[i]) ? 2 : 1;
    char *out = osp_string_alloc_for_compiled(total), *w = out;
    *w++ = '"';
    for (size_t i = 0; i < n; i++) {
        const char *e = osp_literal_escape((unsigned char)s[i]);
        if (e) { *w++ = e[0]; *w++ = e[1]; } else *w++ = s[i];
    }
    *w = '"';
    return out;
}
