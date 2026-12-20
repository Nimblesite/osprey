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
  int64_t signal;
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
#include "process_capture_posix.h"
#else
#include "process_capture_win.h"
#endif

// Stores a finished run in a free slot: its handle, or -1 when all are taken.
static int64_t capture_store(int64_t status, int64_t signal, CaptureBuffer *out,
                             CaptureBuffer *err) {
  pthread_mutex_lock(&capture_mutex);
  int64_t slot = -1;
  for (int64_t i = 0; slot < 0 && i < CAPTURE_SLOTS; i++) {
    slot = captures[i].used ? -1 : i;
  }
  int64_t handle = -1;
  if (slot >= 0) {
    int64_t runs = captures[slot].runs;
    captures[slot] = (Capture){1, runs, status, signal, out->data, err->data};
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
  int64_t signal = 0;
  int failure = capture_run(argv, cwd == NULL ? "" : cwd, &out, &err, &status, &signal);
  free(argv);
  failure = failure != 0 ? failure : out.overflow || err.overflow ? EFBIG : 0;
  if (failure != 0) {
    return capture_failed(program, failure, &out, &err);
  }
  int64_t handle = capture_store(status, signal, &out, &err);
  return handle >= 0 ? handle : capture_failed(program, EMFILE, &out, &err);
}

// The short POSIX name of a terminating signal, or NULL for unlisted numbers.
static const char *capture_signal_name(int64_t sig) {
#ifndef _WIN32
  static const struct {
    int sig;
    const char *name;
  } names[] = {
      {SIGHUP, "SIGHUP"},   {SIGINT, "SIGINT"},   {SIGQUIT, "SIGQUIT"}, {SIGILL, "SIGILL"},
      {SIGTRAP, "SIGTRAP"}, {SIGABRT, "SIGABRT"}, {SIGBUS, "SIGBUS"},   {SIGFPE, "SIGFPE"},
      {SIGKILL, "SIGKILL"}, {SIGSEGV, "SIGSEGV"}, {SIGPIPE, "SIGPIPE"}, {SIGALRM, "SIGALRM"},
      {SIGTERM, "SIGTERM"},
  };
  for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
    if (names[i].sig == sig)
      return names[i].name;
  }
#else
  (void)sig;
#endif
  return NULL;
}

// Records the signal error for runStatus when a signal ended the run
// [BUILTIN-PROCESS-STATUS].
static void capture_report_signal(int64_t handle, int64_t sig) {
  char subject[32];
  char reason[64];
  const char *name = capture_signal_name(sig);
  snprintf(subject, sizeof subject, "process %lld", (long long)handle);
  if (name != NULL)
    snprintf(reason, sizeof reason, "ended by signal %lld (%s)", (long long)sig, name);
  else
    snprintf(reason, sizeof reason, "ended by signal %lld", (long long)sig);
  osp_io_error_text("runStatus", subject, reason);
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
  int64_t sig = capture == NULL ? 0 : capture->signal;
  int64_t outcome = osp_capture_status_outcome(capture != NULL, status, sig);
  if (outcome == -2)
    capture_report_signal(handle, sig);
  pthread_mutex_unlock(&capture_mutex);
  return outcome;
}

int64_t osprey_run_signal(int64_t handle) {
  pthread_mutex_lock(&capture_mutex);
  Capture *capture = capture_at("runSignal", handle);
  int64_t sig = capture == NULL ? 0 : capture->signal;
  int64_t outcome = osp_capture_signal_outcome(capture != NULL, sig);
  pthread_mutex_unlock(&capture_mutex);
  return outcome;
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
