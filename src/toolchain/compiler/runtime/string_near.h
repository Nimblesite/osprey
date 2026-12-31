// What a cursor asks of the bytes at hand [BUILTIN-STRING-CURSOR], for string_runtime.c.
#ifndef OSP_STRING_NEAR_H
#define OSP_STRING_NEAR_H

#include <stdint.h>

/* Whether s[0..i] holds no NUL. Then the text is longer than i, and its length
 * need not be asked for: a scan looks at the first few bytes again and again. */
#define OSP_NEAR_START 16
static inline int reaches(const char *s, int64_t i) {
    if (i >= OSP_NEAR_START) return 0;
    for (int64_t k = 0; k <= i; k++) {
        if (s[k] == '\0') return 0;
    }
    return 1;
}

/* UTF-8 bytes a lead byte begins, or 0 when it is not a valid lead. */
static inline int osp_utf8_lead_width(unsigned char b) {
    if (b < 0x80) return 1;
    if ((b & 0xE0) == 0xC0) return 2;
    if ((b & 0xF0) == 0xE0) return 3;
    if ((b & 0xF8) == 0xF0) return 4;
    return 0;
}

#endif
