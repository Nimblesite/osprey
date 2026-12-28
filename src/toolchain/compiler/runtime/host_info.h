// host_info.h — the shell-free host facts every target answers: the wall and
// monotonic clocks, the OS name, the temp directory, a PATH lookup and secure
// random bytes (#519). Included once by file_runtime.c, which is in every
// archive. Implements [BUILTIN-CLOCK], [BUILTIN-OS-NAME], [BUILTIN-TEMP-DIR],
// [BUILTIN-FIND-ON-PATH], [BUILTIN-RANDOM-BYTES].
#ifndef OSPREY_HOST_INFO_H
#define OSPREY_HOST_INFO_H

#include "memory_refused.h"
#include "random_runtime.h"
#include <time.h>

static const char OP_FIND_ON_PATH[] = "findOnPath";
static const char OP_RANDOM_BYTES[] = "secureRandomBytes";


#if defined(_WIN32) && !defined(OSP_SYMBOLIC)
// 100 ns FILETIME ticks between 1601-01-01 and the Unix epoch.
#define OSP_EPOCH_TICKS 116444736000000000LL

int64_t osprey_now_unix_millis(void) {
  FILETIME now;
  GetSystemTimeAsFileTime(&now);
  int64_t ticks = (int64_t)(((uint64_t)now.dwHighDateTime << 32) | now.dwLowDateTime);
  return (ticks - OSP_EPOCH_TICKS) / 10000;
}

int64_t osprey_monotonic_millis(void) { return (int64_t)GetTickCount64(); }
#else
static int64_t clock_millis(clockid_t clock_id) {
  struct timespec now;
  return clock_gettime(clock_id, &now) == 0 ? (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000 : -1;
}

int64_t osprey_now_unix_millis(void) { return clock_millis(CLOCK_REALTIME); }

int64_t osprey_monotonic_millis(void) { return clock_millis(CLOCK_MONOTONIC); }
#endif

// Allocates a managed copy on native/wasm, or a libc strdup copy in KLEE's
// standalone symbolic mock where string_runtime.c is not linked. `osName` and
// `tempDir` have no failure to report. A refusal stops [MEM-REFUSED-STOP].
static char *host_info_copy(const char *text) {
#ifdef OSP_SYMBOLIC
  return osp_alloc_checked(strdup(text), "text", strlen(text) + 1);
#else
  return osp_string_dup_for_compiled(text, strlen(text));
#endif
}

// The host the program was built for, one lowercase word.
char *osprey_os_name(void) {
#if defined(__wasm__)
  return host_info_copy("wasi");
#elif defined(_WIN32)
  return host_info_copy("windows");
#elif defined(__APPLE__)
  return host_info_copy("macos");
#elif defined(__linux__)
  return host_info_copy("linux");
#else
  return host_info_copy("unix");
#endif
}

// The directory for scratch files with no trailing separator: TMPDIR (TEMP,
// then TMP on Windows), else the platform default.
char *osprey_temp_dir(void) {
#ifdef _WIN32
  static const char *const names[] = {"TEMP", "TMP", "USERPROFILE"};
  const char *fallback = "C:\\Windows\\Temp";
#else
  static const char *const names[] = {"TMPDIR"};
  const char *fallback = "/tmp";
#endif
  const char *dir = NULL;
  for (size_t i = 0; dir == NULL && i < sizeof names / sizeof names[0]; i++) {
    const char *value = getenv(names[i]);
    dir = value != NULL && value[0] != '\0' ? value : NULL;
  }
  char trimmed[OSP_PATH_MAX];
  (void)snprintf(trimmed, sizeof trimmed, "%s", dir != NULL ? dir : fallback);
  size_t floor = 1;
#ifdef _WIN32
  if (trimmed[0] != '\0' && trimmed[1] == ':') {
    floor = 3;
  }
#endif
  for (size_t n = strlen(trimmed); n > floor && (trimmed[n - 1] == '/' || trimmed[n - 1] == '\\'); n--) {
    trimmed[n - 1] = '\0';
  }
  return host_info_copy(trimmed);
}

#if !defined(__wasm__) && !defined(OSP_SYMBOLIC)
#ifdef _WIN32
#define OSP_PATH_LIST_SEP ';'
static const char *const PATH_SUFFIXES[] = {".exe", ".com", ".cmd", ".bat", ""};

// Windows runs only a name with an extension: a bare `name` matches as typed
// only when it already carries one ("git.exe"), as `where` does.
static int path_suffix_fits(const char *name, const char *suffix) {
  return suffix[0] != '\0' || strchr(name, '.') != NULL;
}

static int path_runnable(const char *candidate) {
  DWORD attributes = GetFileAttributesA(candidate);
  return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY) == 0;
}
#else
#define OSP_PATH_LIST_SEP ':'
static const char *const PATH_SUFFIXES[] = {""};

static int path_suffix_fits(const char *name, const char *suffix) {
  (void)name;
  (void)suffix;
  return 1;
}

static int path_runnable(const char *candidate) {
  struct stat info;
  return stat(candidate, &info) == 0 && S_ISREG(info.st_mode) && access(candidate, X_OK) == 0;
}
#endif

// Normalises one PATH entry slice (quotes and trailing separators on Windows;
// empty segment means "." on POSIX and is skipped on Windows). Returns 0 to skip.
static int path_trim_dir(const char **dir, size_t *n) {
#ifdef _WIN32
  if (*n >= 2 && (*dir)[0] == '"' && (*dir)[*n - 1] == '"') {
    (*dir)++;
    *n -= 2;
  }
  if (*n == 0) return 0;
  while (*n > 0 && ((*dir)[*n - 1] == '/' || (*dir)[*n - 1] == '\\')) (*n)--;
#else
  if (*n == 0) {
    *dir = ".";
    *n = 1;
  }
  while (*n > 0 && (*dir)[*n - 1] == '/') (*n)--;
#endif
  return 1;
}

// `name` in the directory `dir` (length `n`) with one suffix that runs, or NULL.
static char *path_probe(const char *dir, size_t n, const char *name) {
  if (!path_trim_dir(&dir, &n) || n >= OSP_PATH_MAX) {
    return NULL;
  }
  char candidate[OSP_PATH_MAX];
  for (size_t i = 0; i < sizeof PATH_SUFFIXES / sizeof PATH_SUFFIXES[0]; i++) {
    int length = snprintf(candidate, sizeof candidate, "%.*s%c%s%s", (int)n, dir,
                          OSP_PATH_SEP, name, PATH_SUFFIXES[i]);
    if (length > 0 && (size_t)length < sizeof candidate && path_suffix_fits(name, PATH_SUFFIXES[i]) &&
        path_runnable(candidate)) {
      return osp_string_dup_for_compiled(candidate, (size_t)length);
    }
  }
  return NULL;
}

// The first runnable `name` along PATH, as `command -v` (`where` on Windows)
// finds it. A name with a separator is never looked up.
char *osprey_find_on_path(const char *name) {
  osp_io_error_clear();
  const char *path = getenv("PATH");
  if (name == NULL || name[0] == '\0' || strpbrk(name, "/\\") != NULL || path == NULL) {
    osp_io_error_text(OP_FIND_ON_PATH, name, name == NULL || path != NULL ? "not a bare program name" : "PATH is unset");
    return NULL;
  }
  for (const char *dir = path;; dir++) {
    const char *end = strchr(dir, OSP_PATH_LIST_SEP);
    size_t n = end != NULL ? (size_t)(end - dir) : strlen(dir);
    char *found = path_probe(dir, n, name);
    if (found != NULL || end == NULL) {
      return found != NULL ? found : (osp_io_error_text(OP_FIND_ON_PATH, name, "not found on PATH"), NULL);
    }
    dir = end;
  }
}
#else
char *osprey_find_on_path(const char *name) {
  osp_io_error_text(OP_FIND_ON_PATH, name, "no PATH lookup on this target");
  return NULL;
}
#endif

#ifndef OSP_SYMBOLIC
// Zeroes `len` bytes of key material and frees them, so a drawn secret never
// outlives the call in freed memory.
static void osp_wipe_free(unsigned char *bytes, size_t len) {
  volatile unsigned char *wipe = bytes;
  for (size_t i = 0; i < len; i++) {
    wipe[i] = 0;
  }
  free(bytes);
}

// `count` bytes from the OS CSPRNG as a List<int> of 0..=255, or NULL with the
// reason set when the count is outside 0..=OSP_RANDOM_BYTES_MAX or the entropy
// source fails. Every byte is drawn before the list is built, so a failure
// leaves no partial list [BUILTIN-RANDOM] [FAILURE-EXPLICIT].
OspreyList *osprey_secure_random_bytes(int64_t count) {
  osp_io_error_clear();
  char asked[24];
  (void)snprintf(asked, sizeof asked, "%lld", (long long)count);
  if (!osp_random_count_ok(count)) {
    osp_io_error_text(OP_RANDOM_BYTES, asked, "count must be 0 to 65536");
    return NULL;
  }
  size_t len = (size_t)count;
  unsigned char *bytes = malloc((size_t)osp_random_buffer_bytes(count));
  if (bytes == NULL) {
    osp_io_error_set(OP_RANDOM_BYTES, "allocate", ENOMEM);
    return NULL;
  }
  if (osp_random_bytes(bytes, len) < len) {
    osp_wipe_free(bytes, len);
    osp_io_error_text(OP_RANDOM_BYTES, asked, "the OS entropy source failed");
    return NULL;
  }
  OspreyListBuilder *builder = osprey_list_builder_new_of(0);
  for (size_t i = 0; builder != NULL && i < len; i++) {
    osprey_list_builder_push_of(builder, (int64_t)bytes[i], 0);
  }
  osp_wipe_free(bytes, len);
  if (builder == NULL) {
    osp_io_error_set(OP_RANDOM_BYTES, "allocate", ENOMEM);
    return NULL;
  }
  return osprey_list_builder_seal(builder);
}
#else
OspreyList *osprey_secure_random_bytes(int64_t count) {
  (void)count;
  osp_io_error_text(OP_RANDOM_BYTES, "symbolic", "no random byte list on this target");
  return NULL;
}
#endif

#endif // OSPREY_HOST_INFO_H
