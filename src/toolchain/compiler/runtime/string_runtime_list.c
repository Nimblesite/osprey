/*
 * Implements [BUILTIN-STRING-LIST]: [BUILTIN-STRING-SPLIT],
 * [BUILTIN-STRING-LINES], [BUILTIN-STRING-WORDS], and [BUILTIN-STRING-JOIN].
 * List-returning string helpers (split, lines, words, join).
 * Scalars live in string_runtime.c.
 *
 * Also implements [BUILTIN-PROCESS-ARGS] and [BUILTIN-PROCESS-ENV]: the
 * process's command-line arguments as a List<string> and one environment
 * variable as a nullable string. Neither changes `main`'s signature; each
 * platform's own argv source is read instead.
 */

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "collection_runtime.h"
#include "memory_hooks.h"
#include "memory_refused.h"
#include "string_runtime.h"

#if defined(__APPLE__)
#include <crt_externs.h>
#elif defined(__wasm__)
#include <wasi/api.h>
#endif

/* [MEM-REFUSED-STOP] A refused list or text ends the run with status 71, so
 * NULL from this file is a builtin's own failure, such as an empty separator. */
static osp_string_list *osp_list_new(int64_t capacity) {
    if (capacity < 0 || (uint64_t)capacity > UINT32_MAX / sizeof(char *)) osp_alloc_refused("text list", SIZE_MAX);
    osp_string_list *list = osp_alloc_tagged(sizeof(osp_string_list), OSP_MEM_LIST_HDR_PTR);
    list->length = 0; list->items = NULL;
    if (capacity > 0) list->items = osp_alloc_tagged((int64_t)((size_t)capacity * sizeof(char *)), OSP_MEM_RAW);
    return list;
}

static void osp_list_add(osp_string_list *list, const char *bytes, size_t n) {
    list->items[list->length++] = osp_string_dup_for_compiled(bytes, n);
}

osp_string_list *osp_string_split(const char *s, const char *sep) {
    if (!s || !sep || osp_strlen(sep) == 0) return NULL;
    size_t length = (size_t)osp_strlen(s), width = (size_t)osp_strlen(sep), offset = 0;
    int64_t capacity = (int64_t)osp_string_count_internal(s, length, sep, width) + 1;
    const char *hit;
    osp_string_list *list = osp_list_new(capacity);
    offset = 0;
    while ((hit = osp_string_find_internal(s + offset, length - offset, sep, width)) != NULL) {
        osp_list_add(list, s + offset, (size_t)(hit - s) - offset);
        offset = (size_t)(hit - s) + width;
    }
    osp_list_add(list, s + offset, length - offset);
    return list;
}

osp_string_list *osp_string_lines(const char *s) {
    if (!s) return osp_list_new(0);
    size_t len = (size_t)osp_strlen(s);

    int64_t cap = 0;
    for (size_t i = 0; i < len; i++)
        if (s[i] == '\n') cap++;
    if (len > 0 && s[len - 1] != '\n') cap++;
    if (cap == 0) return osp_list_new(0);

    osp_string_list *list = osp_list_new(cap);
    const char *start = s;
    for (size_t i = 0; i < len; i++) {
        if (s[i] == '\n') {
            osp_list_add(list, start, (size_t)(s + i - start));
            start = s + i + 1;
        }
    }
    if (start < s + len) osp_list_add(list, start, (size_t)(s + len - start));
    return list;
}

osp_string_list *osp_string_words(const char *s) {
    if (!s) return osp_list_new(0);
    size_t len = (size_t)osp_strlen(s);

    int64_t cap = 0;
    int in_word = 0;
    for (size_t i = 0; i < len; i++) {
        if (osp_is_ws_internal((unsigned char)s[i])) {
            in_word = 0;
        } else if (!in_word) {
            in_word = 1;
            cap++;
        }
    }
    if (cap == 0) return osp_list_new(0);

    osp_string_list *list = osp_list_new(cap);
    size_t i = 0;
    while (i < len) {
        while (i < len && osp_is_ws_internal((unsigned char)s[i])) i++;
        if (i >= len) break;
        size_t start = i;
        while (i < len && !osp_is_ws_internal((unsigned char)s[i])) i++;
        osp_list_add(list, s + start, i - start);
    }
    return list;
}

char *osp_string_join(const osp_string_list *list, const char *sep) {
    if (!list || !sep || list->length <= 0) return osp_string_empty_internal();
    size_t width = (size_t)osp_strlen(sep), total = 0;
    for (int64_t i = 0; i < list->length; i++) {
        size_t n = list->items[i] ? (size_t)osp_strlen(list->items[i]) : 0;
        total = osp_text_total(total, n);
        if (i > 0) total = osp_text_total(total, width);
    }
    char *out = osp_string_alloc_for_compiled(total), *w = out;
    for (int64_t i = 0; i < list->length; i++) {
        if (i > 0) { memcpy(w, sep, width); w += width; }
        size_t n = list->items[i] ? (size_t)osp_strlen(list->items[i]) : 0;
        if (n) { memcpy(w, list->items[i], n); w += n; }
    }
    return out;
}

// `join` over a RUNTIME list — the layout every list builtin produces
// (listAppend, toList, a fold) and every `let`-bound string list settles to.
// The elements are the `char *` words the list stores; they are borrowed into
// a flat view for osp_string_join, so the two layouts share one join.
char *osp_string_join_list(OspreyList *list, const char *sep) {
    int64_t n = list ? osprey_list_length(list) : 0;
    osp_string_list view = {n, NULL};
    if (n > 0) {
        if ((uint64_t)n > SIZE_MAX / sizeof(char *)) osp_alloc_refused("join", SIZE_MAX);
        size_t bytes = sizeof(char *) * (size_t)n;
        view.items = (char **)osp_alloc_checked(malloc(bytes), "join", bytes);
        for (int64_t i = 0; i < n; i++)
            view.items[i] = (char *)(intptr_t)osprey_list_get(list, i);
    }
    char *out = osp_string_join(&view, sep);
    free(view.items);
    return out;
}

// glibc and bionic call .init_array entries with (argc, argv, envp); keep them.
// KLEE calls constructors with no arguments and rejects the whole module when one
// takes three, so a symbolic run has no arguments [SYMEX-CORPUS].
#if (defined(__linux__) || defined(__ANDROID__)) && !defined(OSP_SYMBOLIC)
#define OSP_ARGV_FROM_CONSTRUCTOR 1
static int osp_saved_argc;
static char **osp_saved_argv;
__attribute__((constructor)) static void osp_save_argv(int argc, char **argv, char **envp) {
    (void)envp;
    osp_saved_argc = argc;
    osp_saved_argv = argv;
}
#endif

#if defined(_WIN32) && !defined(OSP_SYMBOLIC)
#include "process_win.h"
#endif

// Every argument after the program name, as a fresh owned list.
#if !defined(_WIN32) || defined(OSP_SYMBOLIC)
static osp_string_list *osp_args_from(int argc, char *const *argv) {
    int64_t count = argc > 1 && argv ? (int64_t)argc - 1 : 0;
    osp_string_list *list = osp_list_new(count);
    for (int64_t i = 0; i < count; i++) {
        const char *arg = argv[i + 1] ? argv[i + 1] : "";
        osp_list_add(list, arg, strlen(arg));
    }
    return list;
}
#endif

#if defined(__wasm__)
// WASI hands argv over through args_sizes_get/args_get, not a global.
static osp_string_list *osp_args_wasi(void) {
    __wasi_size_t argc = 0;
    __wasi_size_t bytes = 0;
    if (__wasi_args_sizes_get(&argc, &bytes) != 0 || argc == 0) return osp_list_new(0);
    size_t table = (size_t)argc * sizeof(char *);
    char **argv = osp_alloc_checked(malloc(table), "args", table);
    char *buf = osp_alloc_checked(malloc((size_t)bytes), "args", (size_t)bytes);
    if (__wasi_args_get((uint8_t **)argv, (uint8_t *)buf) != 0) osp_invariant_stop();
    osp_string_list *list = osp_args_from((int)argc, argv);
    free(argv);
    free(buf);
    return list;
}
#endif

// [BUILTIN-PROCESS-ARGS] Never NULL: a refused list ends the run [MEM-REFUSED-STOP].
osp_string_list *osp_process_args(void) {
#if defined(__APPLE__)
    return osp_args_from(*_NSGetArgc(), *_NSGetArgv());
#elif defined(OSP_ARGV_FROM_CONSTRUCTOR)
    return osp_args_from(osp_saved_argc, osp_saved_argv);
#elif defined(OSP_SYMBOLIC)
    return osp_args_from(0, NULL);
#elif defined(_WIN32)
    return osp_win_args_from_cmdline(GetCommandLineW());
#elif defined(__wasm__)
    return osp_args_wasi();
#else
    return osp_list_new(0);
#endif
}

// [BUILTIN-PROCESS-ENV] A fresh copy of the variable, or NULL when it is unset.
char *osp_process_env(const char *name) {
#if defined(_WIN32) && !defined(OSP_SYMBOLIC)
    return osp_win_process_env(name);
#else
    const char *value = name ? getenv(name) : NULL;
    return value ? osp_string_dup_for_compiled(value, strlen(value)) : NULL;
#endif
}
