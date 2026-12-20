// Portable POSIX + Windows tests for runArgv, runStatus, runStdout, runStderr
// and runFree (process_capture.h, #519). Uses self-re-exec so argv quoting is
// tested against the real OS loader/CRT (CommandLineToArgvW on Windows, execvp
// on POSIX) with zero shell involvement. Implements [BUILTIN-PROCESS-ARGV].
#ifndef OSPREY_PROCESS_CAPTURE_TESTS_H
#define OSPREY_PROCESS_CAPTURE_TESTS_H

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <direct.h>
#include <fcntl.h>
#include <io.h>
#include <process.h>
#include <windows.h>
#else
#include <limits.h>
#include <pthread.h>
#include <signal.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#endif

#include "collection_runtime.h"
#include "io_error.h"
#include "test_process_args.h"
#include "memory_hooks.h"
#include "string_runtime.h"

int64_t osprey_run_argv(const char *program, OspreyList *args, const char *cwd);
int64_t osprey_run_status(int64_t handle);
int64_t osprey_run_signal(int64_t handle);
char *osprey_run_stdout(int64_t handle);
char *osprey_run_stderr(int64_t handle);
int64_t osprey_run_free(int64_t handle);

// Child helper mode: handles `--capture-helper <mode> [args...]` and exits.
static int pc_helper_streams(void) {
#ifdef _WIN32
  (void)_setmode(_fileno(stdout), _O_BINARY);
  (void)_setmode(_fileno(stderr), _O_BINARY);
#endif
  for (int i = 0; i < 6000; i++) {
    fputc('O', stdout);
  }
  fputs("err-line-1\nerr-line-2\n", stderr);
  fflush(stdout);
  fflush(stderr);
  return 7;
}

static int pc_helper_cwd(void) {
  FILE *f = fopen("marker.txt", "rb");
  if (f == NULL) {
    fputs("missing-marker", stderr);
    return 2;
  }
  char buf[64];
  size_t n = fread(buf, 1, sizeof buf - 1, f);
  buf[n] = '\0';
  fclose(f);
  fputs(buf, stdout);
  return 0;
}

// Helper: leaves a grandchild holding the pipes open for 5 s (on POSIX in a
// session of its own, on Windows an inheriting copy of this program), writes
// `parent-out`, and exits at once.
static int pc_helper_escaped_sleeper(void) {
#ifdef _WIN32
  char exe[MAX_PATH];
  char line[MAX_PATH + 64];
  STARTUPINFOA si = {0};
  PROCESS_INFORMATION pi;
  si.cb = sizeof si;
  si.dwFlags = STARTF_USESTDHANDLES;
  si.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
  si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
  DWORD n = GetModuleFileNameA(NULL, exe, sizeof exe);
  snprintf(line, sizeof line, "\"%s\" --capture-helper sleep-long", exe);
  if (n == 0 || !CreateProcessA(NULL, line, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi))
    return 3;
  CloseHandle(pi.hThread);
  CloseHandle(pi.hProcess);
#else
  if (fork() == 0) {
    setsid();
    sleep(5);
    _exit(0);
  }
#endif
  fputs("parent-out", stdout);
  fflush(stdout);
  return 0;
}

// Returns 1 and writes exit code to `*out_code` if argv invoked helper mode.
static int pc_maybe_run_helper(int argc, char **argv, int *out_code) {
  if (argc < 3 || strcmp(argv[1], "--capture-helper") != 0) return 0;
  if (strcmp(argv[2], "echo-args") == 0) {
    for (int i = 3; i < argc; i++) {
      printf("[%s]", argv[i]);
    }
    *out_code = 0;
    return 1;
  }
  if (strcmp(argv[2], "streams") == 0) {
    *out_code = pc_helper_streams();
    return 1;
  }
  if (strcmp(argv[2], "cwd") == 0) {
    *out_code = pc_helper_cwd();
    return 1;
  }
  if (strcmp(argv[2], "exit-code") == 0) {
    *out_code = argc >= 4 ? atoi(argv[3]) : 0;
    return 1;
  }
#ifndef _WIN32
  if (strcmp(argv[2], "sleep-brief") == 0) {
    usleep(120000);
    fputs("slept", stdout);
    *out_code = 0;
    return 1;
  }
  if (strcmp(argv[2], "self-signal") == 0) {
    int sig = argc >= 4 ? atoi(argv[3]) : SIGKILL;
    signal(sig, SIG_DFL);
    raise(sig);
    *out_code = 1;
    return 1;
  }
  if (strcmp(argv[2], "self-kill") == 0) {
    raise(SIGKILL);
    *out_code = 1;
    return 1;
  }
#endif
  if (strcmp(argv[2], "escaped-sleeper") == 0) {
    *out_code = pc_helper_escaped_sleeper();
    return 1;
  }
  if (strcmp(argv[2], "sleep-long") == 0) {
#ifdef _WIN32
    Sleep(5000);
#else
    sleep(5);
#endif
    *out_code = 0;
    return 1;
  }
  *out_code = 99;
  return 1;
}

// Resolves this test binary's absolute path so changing `cwd` still finds it.
static void pc_self_exe(const char *argv0, char *out, size_t cap) {
#ifdef _WIN32
  (void)argv0;
  DWORD len = GetModuleFileNameA(NULL, out, (DWORD)cap);
  assert(len > 0 && len < (DWORD)cap);
#else
  char resolved[PATH_MAX];
  assert(realpath(argv0, resolved) != NULL);
  int wrote = snprintf(out, cap, "%s", resolved);
  assert(wrote > 0 && (size_t)wrote < cap);
#endif
}

// Checks a captured stream string matches `want` and releases it.
static void pc_expect_stream(char *got, const char *want) {
  assert(got != NULL && strcmp(got, want) == 0);
  osp_release(got);
}

static void pc_expect_out(int64_t handle, const char *want) {
  pc_expect_stream(osprey_run_stdout(handle), want);
}

static void pc_expect_err(int64_t handle, const char *want) {
  pc_expect_stream(osprey_run_stderr(handle), want);
}

// [BUILTIN-PROCESS-ARGV] Spaces, quotes, backslashes, empty arg, and shell
// metacharacters survive verbatim with no shell expansion on POSIX or Windows.
static void pc_test_argv_quoting(const char *exe) {
  static const char *const items[] = {
      "--capture-helper", "echo-args", "plain", "two words", "",
      "quote\"here", "trail\\", "slash\\\"quote", "$(echo NO);echo NO|cat&%PATH%", NULL,
  };
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(exe, args, "");
  assert(h >= 0 && osp_io_error() == NULL && osprey_run_status(h) == 0);
  pc_expect_out(h, "[plain][two words][][quote\"here][trail\\][slash\\\"quote][$(echo NO);echo NO|cat&%PATH%]");
  pc_expect_err(h, "");
  assert(osprey_run_free(h) == 0);
  osp_release(args);
}

// [BUILTIN-PROCESS-ARGV] Every hostile argument reaches the child byte for byte:
// quotes, backslash runs before quotes and at the end, whitespace of every kind,
// and the characters cmd.exe and /bin/sh would act on, which runArgv never hands to either.
static void pc_test_argv_permutations(const char *exe) {
  static const char *const hostile[] = {
      "\"", "\"\"", "\\", "\\\\", "\\\"", "\\\\\"", "a\\\\\"b", "\\\\server\\share\\", " ", "\t",
      "tab\there", "two  spaces", "trailing ", " leading", "^caret^", "!bang!", "%PATH%", "*?[glob]",
      "~tilde", "a&b|c<d>e", "(paren)", "'single'", "`tick`", "$HOME", "a\"&echo INJECTED&\"", NULL,
  };
  for (size_t i = 0; hostile[i] != NULL; i++) {
    const char *items[] = {"--capture-helper", "echo-args", hostile[i], "after", NULL};
    OspreyList *args = pc_args_list(items);
    int64_t h = osprey_run_argv(exe, args, "");
    assert(h >= 0 && osp_io_error() == NULL && osprey_run_status(h) == 0);
    char want[128];
    assert((size_t)snprintf(want, sizeof want, "[%s][after]", hostile[i]) < sizeof want);
    pc_expect_out(h, want);
    pc_expect_err(h, "");
    assert(osprey_run_free(h) == 0);
    osp_release(args);
  }
}

// [BUILTIN-PROCESS-ARGV-BATCH] A batch script runs only through cmd.exe, which re-parses its
// arguments (`&`, `|`, `%`, `!`, `"`), so no quoting makes it safe: runArgv refuses any
// program named *.bat or *.cmd, in any case and with the trailing dots and spaces Windows
// strips, on every host, before anything runs, and the injected command never executes.
static void pc_test_batch_refused(void) {
  FILE *script = fopen("pc_batch_probe.cmd", "wb");
  assert(script != NULL);
  assert(fputs("@echo off\r\necho [%~1]\r\n", script) >= 0 && fclose(script) == 0);
  static const char *const names[] = {
      "pc_batch_probe.cmd", "pc_batch_probe.CMD", "pc_batch_probe.bat", "pc_batch_probe.BaT",
      "pc_batch_probe.cmd.", "pc_batch_probe.cmd ", "pc_batch_probe.bat. . ", "./pc_batch_probe.cmd",
      "dir\\pc_batch_probe.Cmd", NULL,
  };
  const char *items[] = {"a\"&echo INJECTED>pc_batch_marker&\"", NULL};
  OspreyList *args = pc_args_list(items);
  for (size_t i = 0; names[i] != NULL; i++) {
    assert(osprey_run_argv(names[i], args, "") == -1);
    assert(osp_io_error() != NULL && strstr(osp_io_error(), "runArgv") != NULL);
    assert(strstr(osp_io_error(), "batch") != NULL && strstr(osp_io_error(), "cmd.exe") != NULL);
  }
  // Names that only resemble a batch script are not refused as one: they fail as missing programs.
  static const char *const programs[] = {"pc_probe.cmdx", "pc_probe.bash", "pc_cmd", "pc_probebat", "pc_probe.bat.exe", NULL};
  for (size_t i = 0; programs[i] != NULL; i++) {
    assert(osprey_run_argv(programs[i], args, "") == -1);
    assert(osp_io_error() != NULL && strstr(osp_io_error(), "batch") == NULL);
  }
  FILE *marker = fopen("pc_batch_marker", "rb");
  assert(marker == NULL);
  assert(remove("pc_batch_probe.cmd") == 0);
  osp_release(args);
  osp_io_error_clear();
}

// [BUILTIN-PROCESS-ARGV] Captures multi-chunk stdout (>4 KiB), stderr, and status.
static void pc_test_streams_and_status(const char *exe) {
  static const char *const items[] = {"--capture-helper", "streams", NULL};
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(exe, args, NULL);
  assert(h >= 0 && osp_io_error() == NULL);
  assert(osprey_run_status(h) == 7);
  char *out = osprey_run_stdout(h);
  assert(out != NULL && strlen(out) == 6000 && out[0] == 'O' && out[5999] == 'O');
  osp_release(out);
  pc_expect_err(h, "err-line-1\nerr-line-2\n");
  assert(osprey_run_free(h) == 0);
  osp_release(args);
}

static void pc_expect_unknown(const char *op) {
  const char *reason = osp_io_error();
  assert(reason != NULL && strstr(reason, op) != NULL && strstr(reason, "unknown handle") != NULL);
  assert(strstr(reason, "secret.key") == NULL);
  osp_io_error_text("readFile", "secret.key", "permission denied");
}

// All five functions refuse `handle`, each naming itself and no earlier failure.
static void pc_expect_dead(int64_t handle) {
  osp_io_error_text("readFile", "secret.key", "permission denied");
  assert(osprey_run_status(handle) == -1);
  pc_expect_unknown("runStatus");
  assert(osprey_run_signal(handle) == -1);
  pc_expect_unknown("runSignal");
  assert(osprey_run_stdout(handle) == NULL);
  pc_expect_unknown("runStdout");
  assert(osprey_run_stderr(handle) == NULL);
  pc_expect_unknown("runStderr");
  assert(osprey_run_free(handle) == -1);
  pc_expect_unknown("runFree");
  osp_io_error_clear();
}

static int64_t pc_echo(const char *exe, const char *text) {
  const char *const items[] = {"--capture-helper", "echo-args", text, NULL};
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(exe, args, "");
  osp_release(args);
  assert(h >= 0 && osp_io_error() == NULL);
  return h;
}

// [BUILTIN-PROCESS-ARGV] A freed handle stays dead while later runs use its
// slot (#612): it never reads or frees their results.
static void pc_test_dead_handles(const char *exe) {
  static const int64_t never[] = {-1, INT64_MIN, 999, INT64_MAX};
  for (size_t i = 0; i < sizeof never / sizeof never[0]; i++) {
    pc_expect_dead(never[i]);
  }
  int64_t kept = pc_echo(exe, "kept");
  int64_t freed = -1;
  for (int round = 0; round < 8; round++) {
    int64_t h = pc_echo(exe, "");
    assert(h != freed && h != kept);
    if (freed >= 0) pc_expect_dead(freed);
    osp_io_error_text("readFile", "stale.txt", "denied");
    assert(osprey_run_status(h) == 0 && osp_io_error() == NULL);
    pc_expect_out(h, "[]");
    pc_expect_err(h, "");
    assert(osprey_run_free(h) == 0);
    pc_expect_dead(h);
    freed = h;
  }
  pc_expect_out(kept, "[kept]");
  assert(osprey_run_free(kept) == 0);
  pc_expect_dead(kept);
}

// Creates a temporary folder containing `marker.txt` for the `cwd` test.
static void pc_make_cwd_fixture(char *dir, size_t cap, char *marker, size_t mcap) {
#ifdef _WIN32
  char base[MAX_PATH + 1];
  DWORD len = GetTempPathA(sizeof base, base);
  assert(len > 0 && len < sizeof base);
  while (len > 1 && (base[len - 1] == '\\' || base[len - 1] == '/')) base[--len] = '\0';
  snprintf(dir, cap, "%s/osprey_capture_cwd_%d", base, _getpid());
  (void)_mkdir(dir);
#else
  snprintf(dir, cap, "/tmp/osprey_capture_cwd_%ld", (long)getpid());
  (void)mkdir(dir, 0700);
#endif
  snprintf(marker, mcap, "%s/marker.txt", dir);
  FILE *f = fopen(marker, "wb");
  assert(f != NULL && fputs("from-cwd", f) >= 0 && fclose(f) == 0);
}

// [BUILTIN-PROCESS-ARGV] Runs the child in `cwd` and cleans up the fixture.
static void pc_test_cwd(const char *exe) {
  char dir[384], marker[416];
  pc_make_cwd_fixture(dir, sizeof dir, marker, sizeof marker);
  static const char *const items[] = {"--capture-helper", "cwd", NULL};
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(exe, args, dir);
  assert(h >= 0 && osp_io_error() == NULL && osprey_run_status(h) == 0);
  pc_expect_out(h, "from-cwd");
  assert(osprey_run_free(h) == 0);
  osp_release(args);
  assert(remove(marker) == 0);
#ifdef _WIN32
  assert(_rmdir(dir) == 0);
#else
  assert(rmdir(dir) == 0);
#endif
}

// [BUILTIN-PROCESS-ARGV] Refuses NULL/empty program, missing program, and bad cwd.
static void pc_test_failures(const char *exe) {
  const struct {
    const char *program;
    const char *cwd;
  } cases[] = {
      {NULL, ""},
      {"", ""},
      {"osprey_no_such_program_99999", ""},
      {exe, "/osprey/nonexistent/cwd/99999"},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    assert(osprey_run_argv(cases[i].program, NULL, cases[i].cwd) == -1 &&
           osp_io_error() != NULL && strstr(osp_io_error(), "runArgv") != NULL);
  }
  osp_io_error_clear();
}

// [BUILTIN-PROCESS-ARGV] runFree clears stale thread-local I/O errors on both
// success and unknown handles so an earlier failure never leaks through.
static void pc_test_run_free_error_isolation(const char *exe) {
  osp_io_error_text("readFile", "secret.key", "permission denied");
  assert(osprey_run_free(999) == -1);
  assert(osp_io_error() != NULL && strstr(osp_io_error(), "runFree") != NULL);
  assert(strstr(osp_io_error(), "secret.key") == NULL);
  osp_io_error_clear();
  static const char *const items[] = {"--capture-helper", "echo-args", "ok", NULL};
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(exe, args, "");
  assert(h >= 0);
  osp_io_error_text("readFile", "stale.txt", "denied");
  assert(osprey_run_free(h) == 0 && osp_io_error() == NULL);
  osp_release(args);
}

// [BUILTIN-PROCESS-STATUS] (#788) Normal exit codes (including 139) return
// Success(code) from runStatus and 0 from runSignal; signal death returns an
// Error naming the signal from runStatus and the signal number from runSignal.
static void pc_test_status_and_signal(const char *exe) {
  static const struct {
    const char *text;
    int64_t code;
  } exits[] = {{"0", 0}, {"1", 1}, {"139", 139}, {"255", 255}};
  for (size_t i = 0; i < sizeof exits / sizeof exits[0]; i++) {
    const char *items[] = {"--capture-helper", "exit-code", exits[i].text, NULL};
    OspreyList *args = pc_args_list(items);
    int64_t h = osprey_run_argv(exe, args, "");
    assert(h >= 0 && osp_io_error() == NULL);
    assert(osprey_run_status(h) == exits[i].code && osp_io_error() == NULL);
    assert(osprey_run_signal(h) == 0 && osp_io_error() == NULL);
    assert(osprey_run_free(h) == 0);
    osp_release(args);
  }
#ifndef _WIN32
  const struct {
    int sig;
    const char *name;
  } signals[] = {
      {SIGSEGV, "SIGSEGV"}, {SIGABRT, "SIGABRT"}, {SIGKILL, "SIGKILL"},
      {SIGTERM, "SIGTERM"}, {SIGUSR1, NULL},
  };
  for (size_t i = 0; i < sizeof signals / sizeof signals[0]; i++) {
    char num[16];
    snprintf(num, sizeof num, "%d", signals[i].sig);
    const char *items[] = {"--capture-helper", "self-signal", num, NULL};
    OspreyList *args = pc_args_list(items);
    int64_t h = osprey_run_argv(exe, args, "");
    assert(h >= 0 && osp_io_error() == NULL);
    assert(osprey_run_status(h) < 0);
    const char *err = osp_io_error();
    char expected_num[32];
    snprintf(expected_num, sizeof expected_num, "signal %d", signals[i].sig);
    assert(err != NULL && strstr(err, "runStatus") != NULL && strstr(err, expected_num) != NULL);
    if (signals[i].name != NULL)
      assert(strstr(err, signals[i].name) != NULL);
    assert(osprey_run_signal(h) == signals[i].sig && osp_io_error() == NULL);
    assert(osprey_run_free(h) == 0);
    osp_release(args);
  }
#endif
}

#ifndef _WIN32
typedef struct {
  const char *exe;
  int ok;
} PcSleeper;

static void *pc_sleeper_thread(void *arg) {
  PcSleeper *job = (PcSleeper *)arg;
  static const char *const items[] = {"--capture-helper", "sleep-brief", NULL};
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(job->exe, args, "");
  job->ok = h >= 0 && osprey_run_status(h) == 0 && osprey_run_signal(h) == 0;
  if (h >= 0) {
    char *out = osprey_run_stdout(h);
    job->ok = job->ok && out != NULL && strcmp(out, "slept") == 0;
    osp_release(out);
    job->ok = job->ok && osprey_run_free(h) == 0;
  }
  osp_release(args);
  return NULL;
}

// [BUILTIN-PROCESS-ARGV] [BUILTIN-PROCESS-STATUS] Signal death is reported
// through runSignal and errors from runStatus, and concurrent runArgv calls
// never inherit each other's pipe write ends across fork/exec.
static void pc_test_posix_signal_and_concurrent(const char *exe) {
  static const char *const kill_items[] = {"--capture-helper", "self-kill", NULL};
  OspreyList *kill_args = pc_args_list(kill_items);
  int64_t kh = osprey_run_argv(exe, kill_args, "");
  assert(kh >= 0 && osprey_run_status(kh) < 0 && osprey_run_signal(kh) == SIGKILL &&
         osprey_run_free(kh) == 0);
  osp_release(kill_args);
  PcSleeper sleeper = {exe, 0};
  pthread_t thread;
  assert(pthread_create(&thread, NULL, pc_sleeper_thread, &sleeper) == 0);
  static const char *const fast_items[] = {"--capture-helper", "echo-args", "fast", NULL};
  OspreyList *fast_args = pc_args_list(fast_items);
  for (int i = 0; i < 6; i++) {
    int64_t fh = osprey_run_argv(exe, fast_args, "");
    assert(fh >= 0 && osprey_run_status(fh) == 0);
    pc_expect_out(fh, "[fast]");
    assert(osprey_run_free(fh) == 0);
  }
  osp_release(fast_args);
  assert(pthread_join(thread, NULL) == 0 && sleeper.ok);
}

// [BUILTIN-PROCESS-ORPHANS] A program that leaves a sleeper running in the
// background takes it down when it exits: the run's tree never outlives it.
static void pc_test_posix_leftovers_end(void) {
  static const char *const items[] = {"-c", "sleep 60 >/dev/null 2>&1 & echo $!", NULL};
  OspreyList *args = pc_args_list(items);
  for (int round = 0; round < 3; round++) {
    int64_t h = osprey_run_argv("/bin/sh", args, "");
    assert(h >= 0 && osprey_run_status(h) == 0);
    char *out = osprey_run_stdout(h);
    pid_t sleeper = (pid_t)atol(out);
    osp_release(out);
    assert(sleeper > 0 && osprey_run_free(h) == 0);
    int waited = 0;
    while (kill(sleeper, 0) == 0 && waited++ < 400)
      usleep(5000);
    assert(waited <= 400 && "a leftover outlived runArgv");
  }
  osp_release(args);
}

#endif

// Monotonic milliseconds, for the wall-clock bound on the hang regression.
static int64_t pc_now_ms(void) {
#ifdef _WIN32
  return (int64_t)GetTickCount64();
#else
  struct timespec ts;
  assert(clock_gettime(CLOCK_MONOTONIC, &ts) == 0);
  return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
#endif
}

// [BUILTIN-PROCESS-ARGV] (#786) A grandchild that escapes into its own session
// (on Windows, any inheriting grandchild) keeps the pipes open after the
// program exits; runArgv must still return once the program has, with
// everything the program wrote, instead of waiting for end of file.
static void pc_test_inherited_pipes(const char *exe) {
  static const char *const items[] = {"--capture-helper", "escaped-sleeper", NULL};
  OspreyList *args = pc_args_list(items);
  int64_t started = pc_now_ms();
  int64_t h = osprey_run_argv(exe, args, "");
  int64_t elapsed = pc_now_ms() - started;
  assert(h >= 0 && osp_io_error() == NULL && osprey_run_status(h) == 0);
  assert(elapsed < 2000 && "runArgv waited for the grandchild's pipes");
  pc_expect_out(h, "parent-out");
  pc_expect_err(h, "");
  assert(osprey_run_free(h) == 0);
  osp_release(args);
}

static void run_process_capture_tests(const char *argv0) {
  char exe[1024];
  pc_self_exe(argv0, exe, sizeof exe);
  pc_test_argv_quoting(exe);
  pc_test_argv_permutations(exe);
  pc_test_batch_refused();
  pc_test_streams_and_status(exe);
  pc_test_dead_handles(exe);
  pc_test_cwd(exe);
  pc_test_failures(exe);
  pc_test_run_free_error_isolation(exe);
  pc_test_status_and_signal(exe);
#ifndef _WIN32
  pc_test_posix_signal_and_concurrent(exe);
  pc_test_posix_leftovers_end();
#endif
  pc_test_inherited_pipes(exe);
}

#endif // OSPREY_PROCESS_CAPTURE_TESTS_H
