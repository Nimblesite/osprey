/* Text counted in UTF-16 code units, as Dart counts it [FLAVOR-DART-STRINGS].
 * A string is UTF-8, so a frontend turns every count and index into bytes and
 * back here. A character outside the basic plane takes four bytes and counts
 * as two units; every other character counts as one. */
#include "string_runtime.h"

/* Units that the byte `b` adds: a character counts where it starts. */
static int64_t units_of(unsigned char b) {
    return (int64_t)((b & 0xC0) != 0x80) + (int64_t)(b >= 0xF0);
}

/* Units in the first `bytes` bytes of `s`, or in all of a shorter one. */
int64_t osp_string_utf16_length(const char *s, int64_t bytes) {
    const int64_t length = osp_strlen(s);
    const int64_t end = bytes < length ? bytes : length;
    int64_t units = 0;
    for (int64_t i = 0; i < end; i++) units += units_of((unsigned char)s[i]);
    return units;
}

/* The byte at which unit `units` starts, or the length of `s` for its end. -1
 * outside `s`, and -2 for the second half of a character that counts as two:
 * no string can start or end there. */
int64_t osp_string_utf16_offset(const char *s, int64_t units) {
    const int64_t length = osp_strlen(s);
    int64_t left = units;
    int64_t at = 0;
    while (at < length && left > 0) {
        left -= units_of((unsigned char)s[at++]);
        while (at < length && ((unsigned char)s[at] & 0xC0) == 0x80) at++;
    }
    return left == 0 ? at : left == -1 && units > 0 ? -2 : -1;
}
