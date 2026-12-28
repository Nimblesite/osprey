/*
 * Implements [BUILTIN-STRING-INSPECTION], [BUILTIN-STRING-SEARCH],
 * [BUILTIN-STRING-CURSOR], [BUILTIN-STRING-SUBSTRINGS], [BUILTIN-STRING-LIST],
 * [BUILTIN-STRING-TRANSFORM], and [BUILTIN-STRING-PARSING].
 * Shared declarations for string_runtime.c and string_runtime_list.c.
 */

#ifndef OSP_STRING_RUNTIME_H
#define OSP_STRING_RUNTIME_H

#include <stddef.h>
#include <stdint.h>

typedef struct {
    int64_t length;
    char **items;
} osp_string_list;

/* internal helpers shared between TUs */
char *osp_string_alloc_internal(size_t n);
size_t osp_string_count_internal(const char *text, size_t length, const char *pattern, size_t width);
const char *osp_string_find_internal(const char *text, size_t length, const char *pattern, size_t width);
char *osp_string_dup_internal(const char *s, size_t n);
char *osp_host_string_copy(const char *s);
char *osp_string_empty_internal(void);
/* [MEM-REFUSED-STOP] The two above for a builtin's own answer: compiled code
 * uses it without a test for NULL, or reads NULL as the builtin's ordinary
 * failure ("no such key"). A refused text ends the run with status 71. */
char *osp_string_alloc_for_compiled(size_t n);
char *osp_string_dup_for_compiled(const char *s, size_t n);

/* The bytes of two texts together. One past the longest text there can be is a
 * size every allocator refuses. */
static inline size_t osp_text_total(size_t n, size_t more) {
    return n < UINT32_MAX && more < UINT32_MAX - n ? n + more : UINT32_MAX;
}
int osp_is_ws_internal(unsigned char c);

/* scalar API — see string_runtime.c */
/* Fixed-width byte length. Owned STRING allocations retain every byte,
 * including NUL, in their existing GC/ARC allocation metadata; borrowed C
 * text follows the C terminator contract. [PORT-STRING-NUL-OWNERSHIP]
 * `int64_t` keeps emitted IR stable across native and wasm32 targets. */
int64_t osp_strlen(const char *s);
char *osp_string_from_bytes(const char *s, int64_t len);
int32_t osp_string_compare(const char *left, const char *right);
char *osp_string_concat(const char *left, const char *right);
char *osp_string_concat_parts(int64_t count, const char *const *parts);
int64_t osp_string_is_empty(const char *s);
int64_t osp_string_starts_with(const char *s, const char *prefix);
int64_t osp_string_ends_with(const char *s, const char *suffix);
int64_t osp_string_index_of(const char *s, const char *needle);
int64_t osp_string_index_of_byte(const char *s, int32_t byte);
char *osp_string_take(const char *s, int64_t n);
char *osp_string_drop(const char *s, int64_t n);
char *osp_string_substring(const char *s, int64_t start, int64_t end);
char *osp_string_to_upper(const char *s);
char *osp_string_to_lower(const char *s);
char *osp_string_trim(const char *s);
char *osp_string_trim_start(const char *s);
char *osp_string_trim_end(const char *s);
char *osp_string_reverse(const char *s);
char *osp_string_replace(const char *s, const char *needle, const char *replacement);
char *osp_string_repeat(const char *s, int64_t n);
char *osp_string_show(const char *s, int64_t quoted);
char *osp_string_pad_start(const char *s, int64_t target_length, const char *fill);
char *osp_string_pad_end(const char *s, int64_t target_length, const char *fill);
int64_t osp_parse_int_strict(const char *s, int64_t *out);
int64_t osp_parse_float_strict(const char *s, double *out);
int osp_float_marker_internal(char *buf, int n, size_t cap);
char *osp_float_to_string(double d);
char *osp_float32_to_string(float value);
char *osp_float16_to_string(uint16_t bits);

/* O(1) byte / codepoint cursor — BUILTIN-STRING-CURSOR. The fallible three
 * write their result through `*out` and return NULL on success, else a static
 * error message string. */
int64_t osp_string_byte_length(const char *s);
const char *osp_string_byte_at(const char *s, int64_t i, int64_t *out);
const char *osp_string_codepoint_at(const char *s, int64_t byte_index, int64_t *out);
const char *osp_string_codepoint_width(int64_t cp, int64_t *out);
/* Returns NULL for U+0000 as well as non-scalars: NUL-terminated runtime
 * strings cannot distinguish its encoding from the empty-string terminator.
 * [BUILTIN-STRING-FROMCODEPOINT] */
char *osp_string_from_codepoint(int64_t cp);

/* Counts in UTF-16 code units — see string_utf16.c. [FLAVOR-DART-STRINGS] */
int64_t osp_string_utf16_length(const char *s, int64_t bytes);
int64_t osp_string_utf16_offset(const char *s, int64_t units);
char *osp_string_utf16_substring(const char *s, int64_t start, int64_t end);

/* String-interpolation formatting, two-pass: measure, then write into an
   exactly-sized buffer. Codegen calls THESE rather than snprintf directly
   because the emitted IR is target-neutral and `size_t` is not: it is 32-bit on
   wasm32 and 64-bit natively, so a literal size type in the IR mismatches
   wasi-libc's snprintf signature at wasm-ld time. `int64_t` is the same
   everywhere. [STRING-INTERPOLATION] */
int64_t osp_format_size(const char *fmt, ...);
void osp_format_into(char *buf, int64_t cap, const char *fmt, ...);

/* list API — see string_runtime_list.c */
osp_string_list *osp_string_split(const char *s, const char *sep);
osp_string_list *osp_string_lines(const char *s);
osp_string_list *osp_string_words(const char *s);
osp_string_list *osp_process_args(void);
char *osp_process_env(const char *name);
char *osp_string_join(const osp_string_list *list, const char *sep);
/* The same join over a runtime OspreyList of string words (collection_runtime.h). */
struct OspreyList;
char *osp_string_join_list(struct OspreyList *list, const char *sep);

#endif
