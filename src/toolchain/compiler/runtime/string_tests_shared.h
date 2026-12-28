// Shared by the translation units of the string_runtime suite: the main file
// (string_runtime_tests.c) and its parse, edge, cursor and float halves. One
// binary, so coverage of string_runtime.c is measured across all of them.
#ifndef OSPREY_STRING_TESTS_SHARED_H
#define OSPREY_STRING_TESTS_SHARED_H

#include <assert.h>
#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "collection_runtime.h"
#include "float_spelling.h"
#include "string_runtime.h"
#include "memory_hooks.h"

// Releases runtime-produced text through its manager and fixture text through libc.
void release_test_buffer(void *p);

// Asserts runtime-produced `out` is exactly `want`, then releases it.
static inline void text_is(char *out, const char *want) {
    assert(out != NULL && strcmp(out, want) == 0);
    release_test_buffer(out);
}

// Asserts `list` holds exactly `items` (NULL-terminated), in order, then frees it.
static inline void list_is(osp_string_list *list, const char *const *items) {
    assert(list != NULL);
    size_t n = 0;
    for (; items[n] != NULL; n++) {
        assert(n < (size_t)list->length && strcmp(list->items[n], items[n]) == 0);
    }
    assert((size_t)list->length == n);
    osp_release(list);
}

// [PORT-STRING-NUL-OPERATIONS] An owned string of exactly `n` bytes, embedded
// NULs included, carrying its byte length in the manager's metadata and
// keeping a C terminator after it. Release it through release_test_buffer.
static inline char *owned_bytes(const void *bytes, size_t n) {
    char *s = osp_string_dup_internal((const char *)bytes, n);
    assert(s != NULL && s[n] == '\0' && osp_strlen(s) == (int64_t)n);
    return s;
}

// Asserts `out` holds exactly the `n` bytes of `want` plus its terminator
// (the extent a derived text must retain), then releases it.
static inline void bytes_are(char *out, const void *want, size_t n) {
    assert(out != NULL && osp_strlen(out) == (int64_t)n && out[n] == '\0');
    assert(memcmp(out, want, n) == 0);
    release_test_buffer(out);
}


// string_parse_tests.c
void test_parse_int(void);
void test_parse_float(void);
void test_split(void);
void test_lines(void);
void test_words(void);
void test_join(void);
void test_join_runtime_list(void);
void test_parse_int_signs(void);
void test_parse_int_long_prefixes(void);
void test_parse_int_byte_mutations(void);
void test_parse_int_matrix(void);
void test_parse_float_matrix(void);
void test_split_matrix(void);
void test_lines_matrix(void);
void test_words_matrix(void);
void test_join_matrix(void);
void test_parsers_reject_embedded_nul(void);

// string_edge_tests.c
void test_long_strings(void);
void test_round_trips(void);
void test_unicode_bytes(void);
void test_repeated_replace(void);
void test_split_pathological(void);
void test_pad_overflow_guards(void);
void test_long_search_matrix(void);
void test_utf8_byte_matrix(void);

// string_transform_tests.c
void test_length_matrix(void);
void test_search_matrix(void);
void test_take_drop_matrix(void);
void test_substring_matrix(void);
void test_case_ascii_matrix(void);
void test_case_byte_range(void);
void test_trim_matrix(void);
void test_reverse_matrix(void);
void test_replace_matrix(void);
void test_repeat_matrix(void);
void test_pad_matrix(void);
void test_show_matrix(void);
void test_embedded_nul_text(void);
void test_embedded_nul_text_ops(void);
void test_embedded_nul_lists(void);
void test_format_matrix(void);
void test_format_measure_write(void);
void test_show(void);

// string_cursor_tests.c
void test_cursor_byte_length(void);
void test_cursor_byte_at(void);
void test_cursor_codepoint_at(void);
void test_cursor_codepoint_width(void);
void test_cursor_from_codepoint(void);
void test_cursor_error_messages(void);
void test_cursor_roundtrip_exhaustive(void);
void test_cursor_byte_range(void);
void test_cursor_index_extremes(void);
void test_cursor_interior_indices(void);
void test_cursor_truncated_in_exact_buffer(void);
void test_cursor_width_extremes(void);
void test_cursor_encode_boundaries(void);
void test_cursor_utf16_counts(void);
void test_cursor_utf16_offsets(void);

// string_float_tests.c
void test_float_to_string(void);
void test_float16_conversion(void);
void test_float16_spelling_roundtrip(void);
void test_float32_spelling_roundtrip(void);
void test_sized_float_strings(void);
void test_subnormal_float_strings(void);
void test_float_to_string_matches_reference(void);
void test_float32_string_matrix(void);
void test_float16_string_matrix(void);
void test_float_marker_matrix(void);
void test_float_special_spellings(void);

#endif
