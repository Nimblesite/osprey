// Portable POSIX + Windows tests for the shell-free path and host builtins in
// file_paths_posix.h, file_paths_win.h and host_info.h (#519). Included by
// file_dir_tests.h (for test_file_runtime's POSIX coverage) and runnable
// standalone on Windows under MinGW gcc. Implements [BUILTIN-FILE-PATHKIND],
// [BUILTIN-FILE-MODE], [BUILTIN-FILE-LINKS], [BUILTIN-FILE-REMOVE],
// [BUILTIN-FILE-REMOVE-TREE], [BUILTIN-FILE-RENAME],
// [BUILTIN-FILE-MAKEDIR-EXCLUSIVE], [BUILTIN-CLOCK], [BUILTIN-OS-NAME],
// [BUILTIN-TEMP-DIR], [BUILTIN-FIND-ON-PATH], [BUILTIN-RANDOM-BYTES].
#ifndef OSPREY_FILE_PATHS_TESTS_H
#define OSPREY_FILE_PATHS_TESTS_H

#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <direct.h>
#include <process.h>
#include <windows.h>
#else
#include <sys/stat.h>
#include <unistd.h>
#endif

#include "collection_runtime.h"
#include "io_error.h"
#include "host_rules_tests.h"
#include "memory_hooks.h"

char *osprey_path_kind(const char *path);
int64_t osprey_file_mode(const char *path);
int64_t osprey_link_count(const char *path);
int64_t osprey_remove_file(const char *path);
int64_t osprey_remove_tree(const char *path);
int64_t osprey_rename_path(const char *from, const char *to);
int64_t osprey_make_dir_exclusive(const char *path);
int64_t osprey_now_unix_millis(void);
int64_t osprey_monotonic_millis(void);
char *osprey_os_name(void);
char *osprey_temp_dir(void);
char *osprey_find_on_path(const char *name);
OspreyList *osprey_secure_random_bytes(int64_t count);

static char pt_root[320];

// Writes `body` to `path`, truncating any existing content.
static void pt_write(const char *path, const char *body) {
  FILE *file = fopen(path, "wb");
  CHECK(file != NULL);
  CHECK(fputs(body, file) >= 0);
  CHECK(fclose(file) == 0);
}

// Reads `path` and checks it matches `want` byte for byte.
static void pt_expect_text(const char *path, const char *want) {
  FILE *file = fopen(path, "rb");
  CHECK(file != NULL);
  char buf[64];
  size_t got = fread(buf, 1, sizeof buf - 1, file);
  buf[got] = '\0';
  CHECK(fclose(file) == 0);
  CHECK(strcmp(buf, want) == 0);
}

// Checks the failure channel names `needle` and clears it for the next case.
static void pt_reason_has(const char *needle) {
  CHECK(osp_io_error() != NULL && strstr(osp_io_error(), needle) != NULL);
  osp_io_error_clear();
}

// Checks `osprey_path_kind(path)` equals `want` with a clear error channel.
static void pt_kind_is(const char *path, const char *want) {
  osp_io_error_clear();
  char *kind = osprey_path_kind(path);
  CHECK(kind != NULL && strcmp(kind, want) == 0 && osp_io_error() == NULL);
  osp_release(kind);
}

// Formats `<pt_root>/<rel>` into `out` and returns `out`.
static const char *pt_join(char *out, size_t cap, const char *rel) {
  int wrote = snprintf(out, cap, "%s/%s", pt_root, rel);
  CHECK(wrote > 0 && (size_t)wrote < cap);
  return out;
}

// Creates a fresh per-process fixture folder under the host temp directory.
static void pt_fresh_root(void) {
#ifdef _WIN32
  char base[MAX_PATH + 1];
  DWORD len = GetTempPathA(sizeof base, base);
  CHECK(len > 0 && len < sizeof base);
  while (len > 1 && (base[len - 1] == '\\' || base[len - 1] == '/')) {
    base[--len] = '\0';
  }
  snprintf(pt_root, sizeof pt_root, "%s/osprey_paths_tests_%d", base, _getpid());
#else
  snprintf(pt_root, sizeof pt_root, "/tmp/osprey_paths_tests_%ld", (long)getpid());
#endif
  CHECK(osprey_remove_tree(pt_root) == 0);
  CHECK(osprey_make_dir_exclusive(pt_root) == 0);
}

// Sets or clears a process environment variable in the CRT environment block.
static void pt_env_set(const char *name, const char *value) {
#ifdef _WIN32
  CHECK(_putenv_s(name, value != NULL ? value : "") == 0);
#else
  CHECK((value != NULL ? setenv(name, value, 1) : unsetenv(name)) == 0);
#endif
}

// Heap copy of environment variable `name`, or NULL when unset.
static char *pt_env_dup(const char *name) {
  const char *cur = getenv(name);
  if (cur == NULL) return NULL;
  size_t len = strlen(cur) + 1;
  char *copy = (char *)malloc(len);
  CHECK(copy != NULL);
  memcpy(copy, cur, len);
  return copy;
}

// Restores `name` from `saved` (NULL unsets it) and frees `saved`.
static void pt_env_restore(const char *name, char *saved) {
  pt_env_set(name, saved);
  free(saved);
}

// Creates a symbolic link `link_path` -> `target`. Returns 1 when created, or
// 0 only on unprivileged Windows hosts without Developer Mode.
static int pt_make_symlink(const char *target, const char *link_path, int is_dir) {
#ifdef _WIN32
  DWORD flags = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE | (is_dir ? SYMBOLIC_LINK_FLAG_DIRECTORY : 0);
  if (CreateSymbolicLinkA(link_path, target, flags) != 0) return 1;
  CHECK(GetLastError() == ERROR_PRIVILEGE_NOT_HELD);
  return 0;
#else
  (void)is_dir;
  CHECK(symlink(target, link_path) == 0);
  return 1;
#endif
}

// Creates a hard link `dest` naming the same file as `src`.
static void pt_make_hardlink(const char *src, const char *dest) {
#ifdef _WIN32
  CHECK(CreateHardLinkA(dest, src, NULL) != 0);
#else
  CHECK(link(src, dest) == 0);
#endif
}

// [BUILTIN-FILE-PATHKIND] Missing vs file vs dir vs symlink, plus NULL refusal.
static void t_path_kind_basic(void) {
  pt_fresh_root();
  char leaf[384], sub[384], absent[384], under[384], sym[384], dangling[384];
  pt_write(pt_join(leaf, sizeof leaf, "leaf.txt"), "hello");
  CHECK(osprey_make_dir_exclusive(pt_join(sub, sizeof sub, "sub")) == 0);
  pt_kind_is(leaf, "file");
  pt_kind_is(sub, "dir");
  pt_kind_is(pt_join(absent, sizeof absent, "no_such"), "missing");
  pt_kind_is(pt_join(under, sizeof under, "leaf.txt/child"), "missing");
  if (pt_make_symlink(leaf, pt_join(sym, sizeof sym, "sym_leaf"), 0)) pt_kind_is(sym, "symlink");
  if (pt_make_symlink(absent, pt_join(dangling, sizeof dangling, "dangling"), 0)) pt_kind_is(dangling, "symlink");
  CHECK(osprey_path_kind(NULL) == NULL && (pt_reason_has("pathKind"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

#ifndef _WIN32
// [BUILTIN-FILE-PATHKIND] POSIX-only: FIFO is "other"; unreadable parent is Error.
static void t_path_kind_posix_special(void) {
  pt_fresh_root();
  char fifo[384], locked[384], inside[416];
  CHECK(mkfifo(pt_join(fifo, sizeof fifo, "pipe"), 0600) == 0);
  pt_kind_is(fifo, "other");
  CHECK(osprey_make_dir_exclusive(pt_join(locked, sizeof locked, "locked")) == 0);
  pt_join(inside, sizeof inside, "locked/secret");
  if (geteuid() != 0) {
    CHECK(chmod(locked, 0000) == 0);
    CHECK(osprey_path_kind(inside) == NULL && (pt_reason_has("pathKind"), 1));
    CHECK(osprey_remove_tree(inside) == -1 && (pt_reason_has("removeTree"), 1));
    CHECK(chmod(locked, 0700) == 0);
  }
  CHECK(osprey_remove_tree(pt_root) == 0);
}
#endif

// [BUILTIN-FILE-MODE] Permission bits on POSIX; readonly + dir bits on Windows.
static void t_file_mode(void) {
  pt_fresh_root();
  char leaf[384], sub[384], absent[384];
  pt_write(pt_join(leaf, sizeof leaf, "mode.bin"), "m");
  CHECK(osprey_make_dir_exclusive(pt_join(sub, sizeof sub, "sub")) == 0);
#ifdef _WIN32
  CHECK(osprey_file_mode(leaf) == 0666 && osp_io_error() == NULL);
  CHECK(SetFileAttributesA(leaf, FILE_ATTRIBUTE_READONLY) != 0);
  CHECK(osprey_file_mode(leaf) == 0444);
  CHECK(SetFileAttributesA(leaf, FILE_ATTRIBUTE_NORMAL) != 0);
  CHECK(osprey_file_mode(sub) == 0777);
#else
  CHECK(chmod(leaf, 0755) == 0 && osprey_file_mode(leaf) == 0755);
  CHECK(chmod(leaf, 0644) == 0 && osprey_file_mode(leaf) == 0644);
  CHECK(osprey_file_mode(sub) == 0700);
#endif
  CHECK(osprey_file_mode(pt_join(absent, sizeof absent, "missing")) == -1 && (pt_reason_has("fileMode"), 1));
  CHECK(osprey_file_mode(NULL) == -1 && (pt_reason_has("fileMode"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// [BUILTIN-FILE-LINKS] Hard-link count tracks link creation and removal.
static void t_link_count(void) {
  pt_fresh_root();
  char first[384], second[384], absent[384];
  pt_write(pt_join(first, sizeof first, "one.txt"), "1");
  CHECK(osprey_link_count(first) == 1 && osp_io_error() == NULL);
  pt_make_hardlink(first, pt_join(second, sizeof second, "two.txt"));
  CHECK(osprey_link_count(first) == 2 && osprey_link_count(second) == 2);
  CHECK(osprey_remove_file(second) == 0 && osprey_link_count(first) == 1);
  CHECK(osprey_link_count(pt_join(absent, sizeof absent, "missing")) == -1 && (pt_reason_has("linkCount"), 1));
  CHECK(osprey_link_count(NULL) == -1 && (pt_reason_has("linkCount"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

#ifdef _WIN32
// Windows removeFile clears read-only bits and unlinks directory symlinks.
static void pt_remove_file_win(const char *sub) {
  char ro[384], dir_sym[384];
  pt_write(pt_join(ro, sizeof ro, "ro.txt"), "locked");
  CHECK(SetFileAttributesA(ro, FILE_ATTRIBUTE_READONLY) != 0);
  CHECK(osprey_remove_file(ro) == 0 && osp_io_error() == NULL);
  pt_kind_is(ro, "missing");
  if (pt_make_symlink(sub, pt_join(dir_sym, sizeof dir_sym, "dir_sym"), 1)) {
    CHECK(osprey_remove_file(dir_sym) == 0 && osp_io_error() == NULL);
    pt_kind_is(dir_sym, "missing");
    pt_kind_is(sub, "dir");
  }
}
#endif

// [BUILTIN-FILE-REMOVE] Idempotent file/symlink delete; refuses directories.
static void t_remove_file(void) {
  pt_fresh_root();
  char leaf[384], sub[384], sym[384], under[384];
  pt_write(pt_join(leaf, sizeof leaf, "gone.txt"), "bye");
  CHECK(osprey_make_dir_exclusive(pt_join(sub, sizeof sub, "keepdir")) == 0);
  if (pt_make_symlink(leaf, pt_join(sym, sizeof sym, "sym"), 0)) {
    CHECK(osprey_remove_file(sym) == 0 && osp_io_error() == NULL);
    pt_kind_is(sym, "missing");
    pt_kind_is(leaf, "file");
  }
  CHECK(osprey_remove_file(pt_join(under, sizeof under, "gone.txt/child")) == 0);
  CHECK(osprey_remove_file(leaf) == 0 && osp_io_error() == NULL);
  pt_kind_is(leaf, "missing");
  CHECK(osprey_remove_file(leaf) == 0 && osp_io_error() == NULL);
#ifdef _WIN32
  pt_remove_file_win(sub);
#endif
  CHECK(osprey_remove_file(sub) == -1 && (pt_reason_has("removeFile"), 1));
  pt_kind_is(sub, "dir");
  CHECK(osprey_remove_file(NULL) == -1 && (pt_reason_has("removeFile"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// [BUILTIN-FILE-REMOVE-TREE] Recursive delete never follows a symlink outside.
static void t_remove_tree(void) {
  pt_fresh_root();
  char tree[384], nested[384], f1[384], f2[384], outside[384], keep[384], escape[384];
  CHECK(osprey_make_dir_exclusive(pt_join(tree, sizeof tree, "tree")) == 0);
  CHECK(osprey_make_dir_exclusive(pt_join(nested, sizeof nested, "tree/nested")) == 0);
  pt_write(pt_join(f1, sizeof f1, "tree/nested/a.txt"), "a");
  pt_write(pt_join(f2, sizeof f2, "tree/ro.txt"), "r");
#ifdef _WIN32
  CHECK(SetFileAttributesA(f2, FILE_ATTRIBUTE_READONLY) != 0);
#endif
  CHECK(osprey_make_dir_exclusive(pt_join(outside, sizeof outside, "outside")) == 0);
  pt_write(pt_join(keep, sizeof keep, "outside/keep.txt"), "safe");
  (void)pt_make_symlink(outside, pt_join(escape, sizeof escape, "tree/escape"), 1);
  CHECK(osprey_remove_tree(tree) == 0 && osp_io_error() == NULL);
  pt_kind_is(tree, "missing");
  pt_kind_is(keep, "file");
  CHECK(osprey_remove_tree(tree) == 0 && osprey_remove_tree(keep) == 0);
  CHECK(osprey_remove_tree(NULL) == -1 && (pt_reason_has("removeTree"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// [BUILTIN-FILE-RENAME] Moves files and replaces an existing destination file.
static void t_rename_path(void) {
  pt_fresh_root();
  char src[384], dst[384], rep[384], absent[384];
  pt_write(pt_join(src, sizeof src, "src.txt"), "alpha");
  pt_join(dst, sizeof dst, "dst.txt");
  CHECK(osprey_rename_path(src, dst) == 0 && osp_io_error() == NULL);
  pt_kind_is(src, "missing");
  pt_expect_text(dst, "alpha");
  pt_write(pt_join(rep, sizeof rep, "rep.txt"), "beta");
  CHECK(osprey_rename_path(rep, dst) == 0 && osp_io_error() == NULL);
  pt_kind_is(rep, "missing");
  pt_expect_text(dst, "beta");
  CHECK(osprey_rename_path(pt_join(absent, sizeof absent, "nope"), dst) == -1 && (pt_reason_has("renamePath"), 1));
  CHECK(osprey_rename_path(NULL, dst) == -1 && (pt_reason_has("renamePath"), 1));
  CHECK(osprey_rename_path(dst, NULL) == -1 && (pt_reason_has("renamePath"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// [BUILTIN-FILE-MAKEDIR-EXCLUSIVE] Claim fails if anything already exists.
static void t_make_dir_exclusive(void) {
  pt_fresh_root();
  char claim[384], blocker[384], deep[384];
  pt_join(claim, sizeof claim, "claim");
  CHECK(osprey_make_dir_exclusive(claim) == 0 && osp_io_error() == NULL);
  pt_kind_is(claim, "dir");
  CHECK(osprey_make_dir_exclusive(claim) == -1 && (pt_reason_has("makeDirExclusive"), 1));
  pt_write(pt_join(blocker, sizeof blocker, "file"), "x");
  CHECK(osprey_make_dir_exclusive(blocker) == -1 && (pt_reason_has("makeDirExclusive"), 1));
  CHECK(osprey_make_dir_exclusive(pt_join(deep, sizeof deep, "no_parent/child")) == -1 &&
        (pt_reason_has("makeDirExclusive"), 1));
  CHECK(osprey_make_dir_exclusive(NULL) == -1 && (pt_reason_has("makeDirExclusive"), 1));
  CHECK(osprey_make_dir_exclusive("") == -1 && (pt_reason_has("makeDirExclusive"), 1));
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// [BUILTIN-CLOCK] [BUILTIN-OS-NAME] Wall clock, monotonic clock, and OS label.
static void t_clocks_and_os_name(void) {
  CHECK(osprey_now_unix_millis() > 1700000000000LL);
  int64_t m1 = osprey_monotonic_millis();
  int64_t m2 = osprey_monotonic_millis();
  CHECK(m1 >= 0 && m2 >= m1);
  char *name = osprey_os_name();
  CHECK(name != NULL);
#if defined(_WIN32)
  CHECK(strcmp(name, "windows") == 0);
#elif defined(__APPLE__)
  CHECK(strcmp(name, "macos") == 0);
#elif defined(__linux__)
  CHECK(strcmp(name, "linux") == 0);
#else
  CHECK(name[0] != '\0');
#endif
  osp_release(name);
}

// Checks `osprey_temp_dir` trimming and empty-env fallback for `env_var`.
static void pt_check_temp_env(const char *env_var) {
  char *saved = pt_env_dup(env_var);
  char slashed[384];
  snprintf(slashed, sizeof slashed, "%s///", pt_root);
  pt_env_set(env_var, slashed);
  char *trimmed = osprey_temp_dir();
  CHECK(trimmed != NULL && strcmp(trimmed, pt_root) == 0);
  osp_release(trimmed);
  pt_env_set(env_var, "");
  char *fallback = osprey_temp_dir();
  CHECK(fallback != NULL && fallback[0] != '\0');
  osp_release(fallback);
#ifdef _WIN32
  pt_env_set(env_var, "C:\\\\");
  char *drive = osprey_temp_dir();
  CHECK(drive != NULL && strcmp(drive, "C:\\") == 0);
  osp_release(drive);
#endif
  pt_env_restore(env_var, saved);
}

// [BUILTIN-TEMP-DIR] Returns a real directory with trailing separators trimmed.
static void t_temp_dir(void) {
  pt_fresh_root();
  char *cur = osprey_temp_dir();
  CHECK(cur != NULL && cur[0] != '\0');
  size_t len = strlen(cur);
  CHECK(len == 1 || (cur[len - 1] != '/' && cur[len - 1] != '\\'));
  pt_kind_is(cur, "dir");
  osp_release(cur);
#ifdef _WIN32
  pt_check_temp_env("TEMP");
#else
  pt_check_temp_env("TMPDIR");
#endif
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// Plants runnable and non-runnable entries inside `<pt_root>/bin` for PATH lookup.
static void pt_seed_bin(char *bin_dir, size_t cap) {
  CHECK(osprey_make_dir_exclusive(pt_join(bin_dir, cap, "bin")) == 0);
  char f1[416], f2[416], sub[416];
  CHECK(osprey_make_dir_exclusive(pt_join(sub, sizeof sub, "bin/osprey_dir_tool")) == 0);
#ifdef _WIN32
  pt_write(pt_join(f1, sizeof f1, "bin/osprey_probe.cmd"), "@echo ok\r\n");
  pt_write(pt_join(f2, sizeof f2, "bin/osprey_bare"), "not-runnable");
#else
  pt_write(pt_join(f1, sizeof f1, "bin/osprey_probe"), "#!/bin/sh\n");
  CHECK(chmod(f1, 0755) == 0);
  pt_write(pt_join(f2, sizeof f2, "bin/osprey_bare"), "#!/bin/sh\n");
  CHECK(chmod(f2, 0644) == 0);
#endif
}

// Checks bare-name rejections and unset-PATH handling for findOnPath.
static void t_find_on_path_refusals(void) {
  CHECK(osprey_find_on_path(NULL) == NULL && (pt_reason_has("not a bare program name"), 1));
  CHECK(osprey_find_on_path("") == NULL && (pt_reason_has("not a bare program name"), 1));
  CHECK(osprey_find_on_path("a/b") == NULL && (pt_reason_has("not a bare program name"), 1));
  CHECK(osprey_find_on_path("a\\b") == NULL && (pt_reason_has("not a bare program name"), 1));
  CHECK(osprey_find_on_path("osprey_dir_tool") == NULL && (pt_reason_has("not found on PATH"), 1));
  CHECK(osprey_find_on_path("osprey_bare") == NULL && (pt_reason_has("not found on PATH"), 1));
  CHECK(osprey_find_on_path("osprey_no_such_999") == NULL && (pt_reason_has("not found on PATH"), 1));
  pt_env_set("PATH", NULL);
  CHECK(osprey_find_on_path("osprey_probe") == NULL && (pt_reason_has("PATH is unset"), 1));
}

// Verifies `osprey_find_on_path(query)` finds a path containing `needle`.
static void pt_expect_on_path(const char *query, const char *needle) {
  char *found = osprey_find_on_path(query);
  CHECK(found != NULL && strstr(found, needle) != NULL && osp_io_error() == NULL);
  osp_release(found);
}

// [BUILTIN-FIND-ON-PATH] Walks multi-entry PATH, honours platform runnability.
static void t_find_on_path(void) {
  pt_fresh_root();
  char bin_dir[384], empty_dir[384], search[1024];
  char *saved = pt_env_dup("PATH");
  CHECK(osprey_make_dir_exclusive(pt_join(empty_dir, sizeof empty_dir, "empty")) == 0);
  pt_seed_bin(bin_dir, sizeof bin_dir);
#ifdef _WIN32
  snprintf(search, sizeof search, ";\"%s\\\";;%s", empty_dir, bin_dir);
  pt_env_set("PATH", search);
  pt_expect_on_path("osprey_probe.cmd", "osprey_probe.cmd");
  snprintf(search, sizeof search, "\"%s\\\"", bin_dir);
#else
  snprintf(search, sizeof search, "%s:%s", empty_dir, bin_dir);
#endif
  pt_env_set("PATH", search);
  pt_expect_on_path("osprey_probe", "osprey_probe");
  t_find_on_path_refusals();
  pt_env_restore("PATH", saved);
  CHECK(osprey_remove_tree(pt_root) == 0);
}

// Checks every element of `bytes` is in 0..=255 and releases the list.
static void pt_check_byte_list(OspreyList *bytes, int64_t want_len) {
  CHECK(bytes != NULL && osp_io_error() == NULL);
  CHECK(osprey_list_length(bytes) == want_len);
  for (int64_t i = 0; i < want_len; i++) {
    int64_t value = osprey_list_get(bytes, i);
    CHECK(value >= 0 && value <= 255);
  }
  osp_release(bytes);
}

// [BUILTIN-RANDOM-BYTES] Zero, small, multi-chunk (>256), entropy, and bounds.
static void t_secure_random_bytes(void) {
  pt_check_byte_list(osprey_secure_random_bytes(0), 0);
  pt_check_byte_list(osprey_secure_random_bytes(16), 16);
  pt_check_byte_list(osprey_secure_random_bytes(300), 300);
  OspreyList *a = osprey_secure_random_bytes(32);
  OspreyList *b = osprey_secure_random_bytes(32);
  CHECK(a != NULL && b != NULL);
  int differ = 0;
  for (int64_t i = 0; i < 32; i++) {
    if (osprey_list_get(a, i) != osprey_list_get(b, i)) differ = 1;
  }
  CHECK(differ);
  osp_release(a);
  osp_release(b);
  CHECK(osprey_secure_random_bytes(-1) == NULL && (pt_reason_has("secureRandomBytes"), 1));
  CHECK(osprey_secure_random_bytes(65537) == NULL && (pt_reason_has("secureRandomBytes"), 1));
}

// Every #519 path and host builtin test, runnable on POSIX and Windows.
static void run_path_and_host_tests(void) {
  t_path_kind_basic();
#ifndef _WIN32
  t_path_kind_posix_special();
#endif
  t_file_mode();
  t_link_count();
  t_remove_file();
  t_remove_tree();
  t_rename_path();
  t_make_dir_exclusive();
  t_clocks_and_os_name();
  t_temp_dir();
  t_find_on_path();
  t_secure_random_bytes();
  run_host_rules_tests();
}

#endif // OSPREY_FILE_PATHS_TESTS_H
