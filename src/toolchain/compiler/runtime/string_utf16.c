/* Text counted in UTF-16 code units, as Dart counts it [FLAVOR-DART-STRINGS].
 * A string is UTF-8, so a frontend turns every count and index into bytes and
 * back here. A character outside the basic plane takes four bytes and counts
 * as two units; every other character counts as one. */
#include "memory_hooks.h"
#include "string_runtime.h"
#include <string.h>

/* One bit and the top bit of each byte of a word. */
#define EACH_BYTE UINT64_C(0x0101010101010101)
#define TOP_BITS UINT64_C(0x8080808080808080)

/* What `skip_blocks` looks at in one step, and `skip_ascii` before it. */
#define BLOCK (4 * sizeof(uint64_t))
#define ASCII_RUN (64 * sizeof(uint64_t))

/* The size of `s`, which its allocation knows unless it is a constant. */
static size_t size_of_text(const char *s) {
    const int64_t owned = osp_mem_string_length(s);
    return owned >= 0 ? (size_t)owned : (size_t)osp_strlen(s);
}

/* Units that the byte `b` adds: a character counts where it starts. */
static uint64_t units_of(unsigned char b) {
    return (uint64_t)((b & 0xC0) != 0x80) + (uint64_t)(b >= 0xF0);
}

/* Units that the bytes at `s` add, for a whole block. */
static uint64_t units_in_block(const char *s) {
    uint64_t words[BLOCK / sizeof(uint64_t)];
    memcpy(words, s, sizeof words);
    if (((words[0] | words[1] | words[2] | words[3]) & TOP_BITS) == 0) return BLOCK;
    uint64_t inside = 0;
    uint64_t of_four = 0;
    for (size_t i = 0; i < BLOCK / sizeof(uint64_t); i++) {
        const uint64_t word = words[i];
        inside += (word >> 7) & ~(word >> 6) & EACH_BYTE;
        of_four += (word >> 7) & (word >> 6) & (word >> 5) & (word >> 4) & EACH_BYTE;
    }
    return BLOCK - ((inside * EACH_BYTE) >> 56) + ((of_four * EACH_BYTE) >> 56);
}

/* Whether a run of bytes at `s` is all ASCII. */
static int is_ascii_run(const char *s) {
    uint64_t all = 0;
    for (size_t i = 0; i < ASCII_RUN; i += sizeof(uint64_t)) {
        uint64_t word;
        memcpy(&word, s + i, sizeof word);
        all |= word;
    }
    return (all & TOP_BITS) == 0;
}

/* Bytes in the ASCII runs `s` starts with, up to `most`. */
static size_t skip_ascii(const char *s, size_t most) {
    size_t at = 0;
    while (most - at >= ASCII_RUN && is_ascii_run(s + at)) at += ASCII_RUN;
    return at;
}

/* Takes the units at the start of `s` from `*left`, a whole block at a time, as
 * long as there are enough. Answers the bytes it went past. A program that
 * walks a text asks for every index in turn, so this must be fast. */
static size_t skip_blocks(const char *s, size_t length, uint64_t *left) {
    size_t at = skip_ascii(s, *left < length ? (size_t)*left : length);
    *left -= at;
    while (length - at >= BLOCK) {
        const uint64_t units = units_in_block(s + at);
        if (units > *left) break;
        *left -= units;
        at += BLOCK;
    }
    return at;
}

/* Units in the first `bytes` bytes of `s`, or in all of a shorter one. */
int64_t osp_string_utf16_length(const char *s, int64_t bytes) {
    if (!s || bytes <= 0) return 0;
    const size_t length = size_of_text(s);
    const size_t end = (uint64_t)bytes < length ? (size_t)bytes : length;
    uint64_t left = UINT64_MAX;
    size_t at = skip_blocks(s, end, &left);
    while (at < end) left -= units_of((unsigned char)s[at++]);
    return (int64_t)(UINT64_MAX - left);
}

/* `osp_string_utf16_offset` in the `length` bytes at `s`. */
static int64_t offset_within(const char *s, size_t length, int64_t units) {
    if (units <= 0) return units == 0 ? 0 : -1;
    if (length == 0) return -1;
    uint64_t left = (uint64_t)units;
    size_t at = skip_blocks(s, length, &left);
    for (; at < length; at++) {
        const uint64_t added = units_of((unsigned char)s[at]);
        if (left == 0 && added > 0) break;
        if (added > left) return -2;
        left -= added;
    }
    return left == 0 ? (int64_t)at : -1;
}

/* The byte at which unit `units` starts, or the length of `s` for its end. -1
 * outside `s`, and -2 for the second half of a character that counts as two:
 * no string can start or end there. */
int64_t osp_string_utf16_offset(const char *s, int64_t units) {
    return offset_within(s, units > 0 && s ? size_of_text(s) : 0, units);
}

/* The text from unit `start` to unit `end`. NULL where either is outside `s`,
 * or inside a character, or where `end` is before `start`. */
char *osp_string_utf16_substring(const char *s, int64_t start, int64_t end) {
    if (!s || start < 0 || end < start) return NULL;
    const size_t length = size_of_text(s);
    const int64_t from = offset_within(s, length, start);
    if (from < 0) return NULL;
    const char *rest = s + from;
    const int64_t size = offset_within(rest, length - (size_t)from, end - start);
    return size < 0 ? NULL : osp_string_dup_for_compiled(rest, (size_t)size);
}
