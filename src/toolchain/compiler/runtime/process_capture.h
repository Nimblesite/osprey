// process_capture.h — runArgv: one program run from an argv list with no
// shell, to completion, its stdout, stderr and status captured into a handle
// the accessors read (#519). `spawnProcess` hands a command to /bin/sh or
// cmd.exe, so the same string means different things per OS; this never
// does. Included once by system_runtime.c in its native (non-wasm) half.
// Implements [BUILTIN-PROCESS-ARGV].
#ifndef OSPREY_PROCESS_CAPTURE_H
#define OSPREY_PROCESS_CAPTURE_H

#include "collection_runtime.h"
#include "io_error.h"
#include "string_runtime.h"

static const char OP_RUN_ARGV[] = "runArgv";

#define CAPTURE_SLOTS 256
// A stream past 64 MiB is refused rather than held: runArgv is for tools.
#define CAPTURE_LIMIT ((size_t)64 * 1024 * 1024)

typedef struct {
  char *data;
  size_t len;
  size_t cap;
  int overflow;
} CaptureBuffer;

// Slot `i` holds the run whose handle is `runs * CAPTURE_SLOTS + i`. Freeing it
// raises `runs`, so a freed handle never names a later run [BUILTIN-PROCESS-ARGV].
typedef struct {
  int used;
  int64_t runs;
  int64_t status;
  char *out;
  char *err;
} Capture;

static Capture captures[CAPTURE_SLOTS];
static pthread_mutex_t capture_mutex = PTHREAD_MUTEX_INITIALIZER;

// Appends `n` bytes, keeping the buffer NUL-terminated; past the limit or out
// of memory it marks the overflow and keeps what it had.
static void capture_append(CaptureBuffer *buffer, const char *bytes, size_t n) {
  if (buffer->overflow || n >= CAPTURE_LIMIT || buffer->len > CAPTURE_LIMIT - 1 - n) {
    buffer->overflow = 1;
    return;
  }
  size_t need = buffer->len + n + 1;
  if (need > buffer->cap) {
    size_t cap = buffer->cap == 0 ? 4096 : buffer->cap;
    while (cap < need) {
      cap *= 2;
    }
    char *grown = realloc(buffer->data, cap);
    if (grown == NULL) {
      buffer->overflow = 1;
      return;
    }
    buffer->data = grown;
    buffer->cap = cap;
  }
  memcpy(buffer->data + buffer->len, bytes, n);
  buffer->len += n;
  buffer->data[buffer->len] = '\0';
}

// The program then each element of `args`, NULL-terminated; NULL if out of memory.
static char **capture_argv(const char *program, OspreyList *args) {
  int64_t count = args == NULL ? 0 : osprey_list_length(args);
  if (count < 0) {
    return NULL;
  }
  char **argv = calloc((size_t)count + 2, sizeof *argv);
  if (argv == NULL) {
    return NULL;
  }
  argv[0] = (char *)(intptr_t)program;
  for (int64_t i = 0; i < count; i++) {
    const char *item = (const char *)(intptr_t)osprey_list_get(args, i);
    argv[i + 1] = (char *)(intptr_t)(item == NULL ? "" : item);
  }
  return argv;
}

#ifndef _WIN32
#include <poll.h>

// Reads whichever of the two pipes is ready until both reach end of file.
static void capture_drain(int out_fd, int err_fd, CaptureBuffer *out, CaptureBuffer *err) {
  struct pollfd fds[2] = {{out_fd, POLLIN, 0}, {err_fd, POLLIN, 0}};
  CaptureBuffer *sinks[2] = {out, err};
  char chunk[8192];
  while (fds[0].fd >= 0 || fds[1].fd >= 0) {
    int ready = poll(fds, 2, -1);
    if (ready < 0) {
      if (errno == EINTR) continue;
      return;
    }
    for (int i = 0; i < 2; i++) {
      if (fds[i].fd >= 0 && fds[i].revents != 0) {
        ssize_t got = read(fds[i].fd, chunk, sizeof chunk);
        if (got > 0) {
          capture_append(sinks[i], chunk, (size_t)got);
        } else if (got == 0 || errno != EINTR) {
          fds[i].fd = -1;
        }
      }
    }
  }
}

static void capture_close_fd(int fd) {
  if (fd >= 0) {
    close(fd);
  }
}

static void capture_close(int a, int b, int c) {
  capture_close_fd(a);
  capture_close_fd(b);
  capture_close_fd(c);
}

// The child: stdout and stderr onto the pipes, stdin from /dev/null, into
// `cwd`, then exec. Closes inherited pipe ends before exec; a failure writes
// its errno down `report[1]` and exits.
static void capture_child(char *const argv[], const char *cwd, const int out[2], const int err[2],
                          const int report[2]) {
  // Lead a group the watchdog can end with this process [BUILTIN-PROCESS-ORPHANS].
  setpgid(0, 0);
  int null_in = open("/dev/null", O_RDONLY);
  if (null_in >= 0) {
    dup2(null_in, STDIN_FILENO);
    if (null_in > STDERR_FILENO) close(null_in);
  }
  dup2(out[1], STDOUT_FILENO);
  dup2(err[1], STDERR_FILENO);
  capture_close(out[0], out[1], err[0]);
  capture_close(err[1], report[0], -1);
  if (cwd[0] == '\0' || chdir(cwd) == 0) {
    execvp(argv[0], argv);
  }
  int failure = errno;
  ssize_t wrote = write(report[1], &failure, sizeof failure);
  (void)wrote;
  _exit(127);
}

// Creates a pipe with FD_CLOEXEC on both ends so concurrent forks never inherit it.
static int capture_pipe_cloexec(int pair[2]) {
  if (pipe(pair) != 0) return -1;
  if (fcntl(pair[0], F_SETFD, FD_CLOEXEC) != 0 || fcntl(pair[1], F_SETFD, FD_CLOEXEC) != 0) {
    return -1;
  }
  return 0;
}

// Reads the child's exec/chdir errno from `fd`, retrying across EINTR.
static int capture_read_errno(int fd) {
  int failure = 0;
  size_t got = 0;
  while (got < sizeof failure) {
    ssize_t n = read(fd, (char *)&failure + got, sizeof failure - got);
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) return 0;
    got += (size_t)n;
  }
  return failure;
}

// Forks and runs argv; 0 with the child's status, or the errno that stopped
// it (no pipes, no fork, exec or chdir refused).
static int capture_run(char *const argv[], const char *cwd, CaptureBuffer *out, CaptureBuffer *err,
                       int64_t *status) {
  int o[2] = {-1, -1}, e[2] = {-1, -1}, r[2] = {-1, -1};
  if (capture_pipe_cloexec(o) != 0 || capture_pipe_cloexec(e) != 0 || capture_pipe_cloexec(r) != 0) {
    int saved = errno;
    capture_close(o[0], o[1], e[0]);
    capture_close(e[1], r[0], r[1]);
    return saved;
  }
  pid_t pid = fork();
  if (pid == 0) {
    capture_child(argv, cwd, o, e, r);
  }
  capture_close(o[1], e[1], r[1]);
  int unguarded = 0;
  if (pid > 0) {
    setpgid(pid, pid);
    if (!guard_child(pid)) {
      unguarded = errno ? errno : EAGAIN;
      kill(-pid, SIGKILL);
    }
  }
  int failure = pid < 0 ? errno : capture_read_errno(r[0]);
  failure = failure ? failure : unguarded;
  if (pid > 0 && failure == 0) {
    capture_drain(o[0], e[0], out, err);
  }
  capture_close(o[0], e[0], r[0]);
  int raw = 0;
  while (pid > 0 && waitpid(pid, &raw, 0) < 0 && errno == EINTR) {
  }
  if (pid > 0 && !unguarded)
    guard_release(pid);
  *status = WIFEXITED(raw) ? WEXITSTATUS(raw) : 128 + WTERMSIG(raw);
  return failure;
}
#else
// One argument quoted the way CommandLineToArgvW and the C runtime split it.
static void capture_quote(CaptureBuffer *line, const char *arg) {
  if (arg[0] != '\0' && strpbrk(arg, " \t\n\v\"") == NULL) {
    capture_append(line, arg, strlen(arg));
    return;
  }
  capture_append(line, "\"", 1);
  for (const char *c = arg;; c++) {
    size_t slashes = 0;
    while (*c == '\\') {
      c++;
      slashes++;
    }
    size_t doubled = *c == '\0' ? slashes * 2 : *c == '"' ? slashes * 2 + 1 : slashes;
    for (size_t i = 0; i < doubled; i++) {
      capture_append(line, "\\", 1);
    }
    if (*c == '\0') {
      break;
    }
    capture_append(line, c, 1);
  }
  capture_append(line, "\"", 1);
}

static int capture_win_errno(DWORD error) {
  return error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND || error == ERROR_DIRECTORY ? ENOENT
         : error == ERROR_ACCESS_DENIED                                                          ? EACCES
         : error == ERROR_BAD_EXE_FORMAT                                                         ? ENOEXEC
         : error == ERROR_FILENAME_EXCED_RANGE                                                   ? E2BIG
                                                                                                 : EIO;
}

typedef struct {
  HANDLE pipe;
  CaptureBuffer *sink;
} CaptureReader;

static void *capture_read_pipe(void *arg) {
  CaptureReader *reader = arg;
  char chunk[8192];
  DWORD got = 0;
  while (ReadFile(reader->pipe, chunk, sizeof chunk, &got, NULL) && got > 0) {
    capture_append(reader->sink, chunk, got);
  }
  return NULL;
}

// Two inheritable pipes for the child's stdout and stderr; 0 or the errno.
static int capture_pipes(HANDLE out[2], HANDLE err[2]) {
  SECURITY_ATTRIBUTES sa = {sizeof sa, NULL, TRUE};
  if (!CreatePipe(&out[0], &out[1], &sa, 0)) {
    return EIO;
  }
  if (!CreatePipe(&err[0], &err[1], &sa, 0)) {
    CloseHandle(out[0]);
    CloseHandle(out[1]);
    return EIO;
  }
  SetHandleInformation(out[0], HANDLE_FLAG_INHERIT, 0);
  SetHandleInformation(err[0], HANDLE_FLAG_INHERIT, 0);
  return 0;
}

static wchar_t *capture_utf8_to_wide(const char *utf8) {
  int need = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, -1, NULL, 0);
  if (need <= 0) {
    return NULL;
  }
  wchar_t *wide = (wchar_t *)malloc((size_t)need * sizeof *wide);
  if (wide && MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, -1, wide, need) != need) {
    free(wide);
    return NULL;
  }
  return wide;
}

static int capture_spawn(char *cmdline, const char *cwd, HANDLE out, HANDLE err, PROCESS_INFORMATION *pi) {
  wchar_t *wcmd = capture_utf8_to_wide(cmdline);
  wchar_t *wcwd = cwd[0] == '\0' ? NULL : capture_utf8_to_wide(cwd);
  if (wcmd == NULL || (cwd[0] != '\0' && wcwd == NULL)) {
    free(wcmd);
    free(wcwd);
    return EINVAL;
  }
  STARTUPINFOW si;
  memset(&si, 0, sizeof si);
  si.cb = sizeof si;
  si.dwFlags = STARTF_USESTDHANDLES;
  si.hStdInput = CreateFileW(L"NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
  si.hStdOutput = out;
  si.hStdError = err;
  if (si.hStdInput != INVALID_HANDLE_VALUE) SetHandleInformation(si.hStdInput, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
  BOOL ok = CreateProcessW(NULL, wcmd, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, wcwd, &si, pi);
  int failure = ok ? 0 : capture_win_errno(GetLastError());
  if (si.hStdInput != INVALID_HANDLE_VALUE) CloseHandle(si.hStdInput);
  free(wcmd);
  free(wcwd);
  return failure;
}

// Reads both pipes to end of file (stderr on a helper thread), then the status.
static int capture_collect(HANDLE process, HANDLE out, HANDLE err, CaptureBuffer *o, CaptureBuffer *e,
                           int64_t *status) {
  CaptureReader reader = {err, e};
  pthread_t thread;
  int threaded = pthread_create(&thread, NULL, capture_read_pipe, &reader) == 0;
  CaptureReader main_reader = {out, o};
  (void)capture_read_pipe(&main_reader);
  if (threaded) {
    pthread_join(thread, NULL);
  } else {
    (void)capture_read_pipe(&reader);
  }
  WaitForSingleObject(process, INFINITE);
  DWORD code = 0;
  if (!GetExitCodeProcess(process, &code)) return capture_win_errno(GetLastError());
  *status = (int64_t)code;
  return 0;
}

static void capture_close_handle(HANDLE h) {
  if (h != NULL && h != INVALID_HANDLE_VALUE) {
    CloseHandle(h);
  }
}

static void capture_close4(HANDLE a, HANDLE b, HANDLE c, HANDLE d) {
  capture_close_handle(a);
  capture_close_handle(b);
  capture_close_handle(c);
  capture_close_handle(d);
}

// The command line CreateProcess re-splits into exactly argv, or NULL.
static char *capture_line(char *const argv[]) {
  CaptureBuffer line = {0};
  for (size_t i = 0; argv[i] != NULL; i++) {
    if (i > 0) {
      capture_append(&line, " ", 1);
    }
    capture_quote(&line, argv[i]);
  }
  if (line.overflow) {
    free(line.data);
    return NULL;
  }
  return line.data;
}

static int capture_run(char *const argv[], const char *cwd, CaptureBuffer *out, CaptureBuffer *err,
                       int64_t *status) {
  char *cmdline = capture_line(argv);
  HANDLE o[2], e[2];
  int failure = cmdline == NULL ? E2BIG : capture_pipes(o, e);
  if (failure != 0) {
    free(cmdline);
    return failure;
  }
  PROCESS_INFORMATION pi;
  failure = capture_spawn(cmdline, cwd, o[1], e[1], &pi);
  free(cmdline);
  CloseHandle(o[1]);
  CloseHandle(e[1]);
  BOOL spawned = failure == 0;
  if (spawned) {
    CloseHandle(pi.hThread);
    failure = capture_collect(pi.hProcess, o[0], e[0], out, err, status);
  }
  capture_close4(o[0], e[0], spawned ? pi.hProcess : NULL, NULL);
  return failure;
}
#endif

// Stores a finished run in a free slot: its handle, or -1 when all are taken.
static int64_t capture_store(int64_t status, CaptureBuffer *out, CaptureBuffer *err) {
  pthread_mutex_lock(&capture_mutex);
  int64_t slot = -1;
  for (int64_t i = 0; slot < 0 && i < CAPTURE_SLOTS; i++) {
    slot = captures[i].used ? -1 : i;
  }
  int64_t handle = -1;
  if (slot >= 0) {
    int64_t runs = captures[slot].runs;
    captures[slot] = (Capture){1, runs, status, out->data, err->data};
    handle = runs * CAPTURE_SLOTS + slot;
  }
  pthread_mutex_unlock(&capture_mutex);
  return handle;
}

static int64_t capture_failed(const char *program, int failure, CaptureBuffer *out, CaptureBuffer *err) {
  free(out->data);
  free(err->data);
  osp_io_error_set(OP_RUN_ARGV, program, failure);
  return -1;
}

// The lower-cased ASCII letter, so the suffix check needs no locale.
static char capture_lower(char c) { return c >= 'A' && c <= 'Z' ? (char)(c - 'A' + 'a') : c; }

// [BUILTIN-PROCESS-ARGV-BATCH] Whether `program` names a batch script: it ends in .bat or
// .cmd, in any case, once the trailing dots and spaces Windows strips from a name are gone.
static int capture_is_batch(const char *program) {
  size_t n = strlen(program);
  while (n > 0 && (program[n - 1] == '.' || program[n - 1] == ' ')) {
    n--;
  }
  if (n < 4 || program[n - 4] != '.') {
    return 0;
  }
  char ext[4] = {capture_lower(program[n - 3]), capture_lower(program[n - 2]), capture_lower(program[n - 1]), '\0'};
  return strcmp(ext, "bat") == 0 || strcmp(ext, "cmd") == 0;
}

static const char CAPTURE_BATCH_REFUSED[] =
    "batch scripts run through cmd.exe, which re-parses their arguments; run cmd.exe /c with trusted text instead";

// [BUILTIN-PROCESS-ARGV] Runs `program` (found on PATH) with `args` in `cwd`
// ("" = here) to completion; a handle for runStatus/runStdout/runStderr.
// [BUILTIN-PROCESS-ARGV-BATCH] A batch script is refused on every host before anything runs.
int64_t osprey_run_argv(const char *program, OspreyList *args, const char *cwd) {
  osp_io_error_clear();
  if (program != NULL && capture_is_batch(program)) {
    osp_io_error_text(OP_RUN_ARGV, program, CAPTURE_BATCH_REFUSED);
    return -1;
  }
  char **argv = program == NULL || program[0] == '\0' ? NULL : capture_argv(program, args);
  if (argv == NULL) {
    osp_io_error_set(OP_RUN_ARGV, program, program == NULL || program[0] == '\0' ? EINVAL : ENOMEM);
    return -1;
  }
  CaptureBuffer out = {0}, err = {0};
  int64_t status = -1;
  int failure = capture_run(argv, cwd == NULL ? "" : cwd, &out, &err, &status);
  free(argv);
  failure = failure != 0 ? failure : out.overflow || err.overflow ? EFBIG : 0;
  if (failure != 0) {
    return capture_failed(program, failure, &out, &err);
  }
  int64_t handle = capture_store(status, &out, &err);
  return handle >= 0 ? handle : capture_failed(program, EMFILE, &out, &err);
}

// The live capture behind `handle`, or NULL with `op`'s reason recorded. Caller
// holds capture_mutex.
static Capture *capture_at(const char *op, int64_t handle) {
  osp_io_error_clear();
  Capture *capture = handle < 0 ? NULL : &captures[handle % CAPTURE_SLOTS];
  if (capture != NULL && capture->used && capture->runs == handle / CAPTURE_SLOTS) {
    return capture;
  }
  osp_io_error_text(op, "handle", "unknown handle");
  return NULL;
}

int64_t osprey_run_status(int64_t handle) {
  pthread_mutex_lock(&capture_mutex);
  Capture *capture = capture_at("runStatus", handle);
  int64_t status = capture == NULL ? -1 : capture->status;
  pthread_mutex_unlock(&capture_mutex);
  return status;
}

// A copy of one captured stream ("" when the program wrote nothing), or NULL.
static char *capture_text(const char *op, int64_t handle, int errors) {
  pthread_mutex_lock(&capture_mutex);
  Capture *capture = capture_at(op, handle);
  const char *text = capture == NULL ? NULL : errors ? capture->err : capture->out;
  char *snapshot = capture == NULL ? NULL : strdup(text == NULL ? "" : text);
  pthread_mutex_unlock(&capture_mutex);
  if (capture == NULL) return NULL;
  char *copy = snapshot == NULL ? NULL : osp_host_string_copy(snapshot);
  free(snapshot);
  if (copy == NULL) osp_io_error_set(op, "handle", ENOMEM);
  return copy;
}

char *osprey_run_stdout(int64_t handle) { return capture_text("runStdout", handle, 0); }

char *osprey_run_stderr(int64_t handle) { return capture_text("runStderr", handle, 1); }

int64_t osprey_run_free(int64_t handle) {
  pthread_mutex_lock(&capture_mutex);
  Capture *capture = capture_at("runFree", handle);
  if (capture != NULL) {
    free(capture->out);
    free(capture->err);
    *capture = (Capture){.runs = capture->runs + 1};
  }
  pthread_mutex_unlock(&capture_mutex);
  return capture == NULL ? -1 : 0;
}

#endif // OSPREY_PROCESS_CAPTURE_H
