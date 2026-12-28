/*
 * Windows UTF-8 process arguments and environment variables for
 * string_runtime_list.c. Implements [BUILTIN-PROCESS-ARGS] and
 * [BUILTIN-PROCESS-ENV] using kernel32 wide APIs so non-ASCII argv and
 * environment values survive without ANSI codepage corruption and without
 * linking shell32.dll.
 */
#ifndef OSPREY_PROCESS_WIN_H
#define OSPREY_PROCESS_WIN_H

#if defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <limits.h>
#include <windows.h>

osp_string_list *osp_win_args_from_cmdline(const wchar_t *cmd);

static const wchar_t *osp_win_skip_program(const wchar_t *p) {
    int in_quotes = 0;
    while (*p != L'\0' && (in_quotes || (*p != L' ' && *p != L'\t'))) {
        if (*p == L'"') in_quotes = !in_quotes;
        p++;
    }
    return p;
}

static void osp_win_emit_slashes(wchar_t *out, size_t *len, size_t count) {
    for (size_t i = 0; i < count; i++) {
        if (out) out[*len] = L'\\';
        (*len)++;
    }
}

static const wchar_t *osp_win_quote_step(
    const wchar_t *p, size_t slashes, int *in_quotes, wchar_t *out, size_t *len
) {
    osp_win_emit_slashes(out, len, slashes / 2);
    if ((slashes & 1U) != 0U) {
        if (out) out[*len] = L'"';
        (*len)++;
        return p + 1;
    }
    if (*in_quotes && p[1] == L'"') {
        if (out) out[*len] = L'"';
        (*len)++;
        return p + 2;
    }
    *in_quotes = !*in_quotes;
    return p + 1;
}

static int osp_win_next_arg(const wchar_t **cursor, wchar_t *out, size_t *out_len) {
    const wchar_t *p = *cursor;
    while (*p == L' ' || *p == L'\t') p++;
    if (*p == L'\0') { *cursor = p; return 0; }
    size_t len = 0;
    int in_quotes = 0;
    while (*p != L'\0') {
        size_t slashes = 0;
        while (*p == L'\\') { slashes++; p++; }
        if (*p == L'"') { p = osp_win_quote_step(p, slashes, &in_quotes, out, &len); continue; }
        osp_win_emit_slashes(out, &len, slashes);
        if (*p == L'\0' || (!in_quotes && (*p == L' ' || *p == L'\t'))) break;
        if (out) out[len] = *p;
        len++;
        p++;
    }
    *cursor = p;
    if (out_len) *out_len = len;
    return 1;
}

// [MEM-REFUSED-STOP] Room for `chars` wide characters, or the run ends.
static wchar_t *osp_win_wide_alloc(size_t chars, const char *site) {
    size_t bytes = chars * sizeof(wchar_t);
    return osp_alloc_checked(malloc(bytes), site, bytes);
}

static char *osp_win_wide_to_utf8_malloc(const wchar_t *wide, size_t wlen, size_t *out_len) {
    if (wlen == 0) {
        char *empty = osp_alloc_checked(malloc(1), "text", 1);
        empty[0] = '\0';
        *out_len = 0;
        return empty;
    }
    if (wlen > (size_t)INT_MAX) return NULL;
    int need = WideCharToMultiByte(CP_UTF8, 0, wide, (int)wlen, NULL, 0, NULL, NULL);
    if (need <= 0) return NULL;
    char *utf8 = osp_alloc_checked(malloc((size_t)need), "text", (size_t)need);
    if (WideCharToMultiByte(CP_UTF8, 0, wide, (int)wlen, utf8, need, NULL, NULL) != need) {
        free(utf8);
        return NULL;
    }
    *out_len = (size_t)need;
    return utf8;
}

static void osp_win_push_arg(osp_string_list *list, const wchar_t *start, size_t wlen) {
    if (wlen == 0) { osp_list_add(list, "", 0); return; }
    wchar_t *wbuf = osp_win_wide_alloc(wlen, "args");
    const wchar_t *scan = start;
    size_t written = 0;
    (void)osp_win_next_arg(&scan, wbuf, &written);
    size_t ulen = 0;
    char *utf8 = osp_win_wide_to_utf8_malloc(wbuf, written, &ulen);
    free(wbuf);
    if (!utf8) osp_invariant_stop(); // the command line is always text
    osp_list_add(list, utf8, ulen);
    free(utf8);
}

osp_string_list *osp_win_args_from_cmdline(const wchar_t *cmd) {
    if (!cmd || *cmd == L'\0') return osp_list_new(0);
    const wchar_t *args_start = osp_win_skip_program(cmd);
    const wchar_t *scan = args_start;
    int64_t count = 0;
    while (osp_win_next_arg(&scan, NULL, NULL)) count++;
    osp_string_list *list = osp_list_new(count);
    scan = args_start;
    for (int64_t i = 0; i < count; i++) {
        const wchar_t *item_start = scan;
        size_t wlen = 0;
        if (!osp_win_next_arg(&scan, NULL, &wlen)) break;
        osp_win_push_arg(list, item_start, wlen);
    }
    return list;
}

static wchar_t *osp_win_utf8_to_wide(const char *utf8) {
    int need = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, -1, NULL, 0);
    if (need <= 0) return NULL;
    wchar_t *wide = osp_win_wide_alloc((size_t)need, "env");
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, -1, wide, need) != need) {
        free(wide);
        return NULL;
    }
    return wide;
}

static char *osp_win_wide_to_osp_string(const wchar_t *wide, size_t wlen) {
    if (wlen == 0) return osp_string_empty_internal();
    size_t ulen = 0;
    char *utf8 = osp_win_wide_to_utf8_malloc(wide, wlen, &ulen);
    if (!utf8) return NULL;
    char *out = osp_string_dup_for_compiled(utf8, ulen);
    free(utf8);
    return out;
}

static char *osp_win_read_env_w(const wchar_t *wname, DWORD need) {
    for (int attempt = 0; attempt < 4; attempt++) {
        wchar_t *wval = osp_win_wide_alloc((size_t)need, "env");
        SetLastError(0);
        DWORD got = GetEnvironmentVariableW(wname, wval, need);
        if (got == 0 && GetLastError() != ERROR_SUCCESS) { free(wval); return NULL; }
        if (got < need) {
            char *out = osp_win_wide_to_osp_string(wval, (size_t)got);
            free(wval);
            return out;
        }
        free(wval);
        need = got;
    }
    return NULL;
}

static char *osp_win_process_env(const char *name) {
    if (!name || name[0] == '\0') return NULL;
    wchar_t *wname = osp_win_utf8_to_wide(name);
    if (!wname) return NULL;
    SetLastError(0);
    DWORD need = GetEnvironmentVariableW(wname, NULL, 0);
    char *result = need == 0
        ? (GetLastError() == ERROR_SUCCESS ? osp_string_empty_internal() : NULL)
        : osp_win_read_env_w(wname, need);
    free(wname);
    return result;
}
#endif

#endif
