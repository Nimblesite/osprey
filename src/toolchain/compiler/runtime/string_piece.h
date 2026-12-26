// Pieces cut out of a text, for string_runtime.c.
#ifndef OSP_STRING_PIECE_H
#define OSP_STRING_PIECE_H

#include <string.h>

#include "memory_hooks.h"
#include "string_runtime.h"

/* A piece of a text: `s` points into one, or at its end. Where no text has a NUL byte, the piece
 * has none either and need not be searched for one. */
static inline char *string_piece(const char *s, size_t n) {
    if (__builtin_expect(osp_has_nul_string(), 0)) return osp_string_dup_internal(s, n);
    char *out = osp_string_alloc_internal(n);
    if (out) memcpy(out, s, n);
    return out;
}

#endif
