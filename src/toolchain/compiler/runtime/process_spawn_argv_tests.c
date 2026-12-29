// spawnArgv on POSIX [BUILTIN-PROCESS-SPAWN-ARGV] (#786): a program from an
// argv list with no shell, in `cwd`, its stdin, stdout and stderr each a
// pipe to the callback, /dev/null or a file, behind a handle that
// awaitProcess, killProcess and cleanupProcess take; and killProcess ending a
// descendant that left its shell's group with setsid() [BUILTIN-PROCESS-TREE].
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <limits.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

#include "io_error.h"
#include "test_process_args.h"
#include "memory_hooks.h"
#include "test_system_shared.h"

typedef void (*SpawnHandler)(int64_t, int64_t, char *);

extern int64_t spawn_argv_with_handler(const char *program, OspreyList *args, const char *cwd,
                                       OspreyList *stdio, SpawnHandler handler);
extern int64_t spawn_argv_with_closure(const char *program, OspreyList *args, const char *cwd,
                                       OspreyList *stdio, void *closure);
extern int64_t spawn_process_with_handler(const char *command, SpawnHandler handler);
extern int64_t await_process(int64_t process_id);
extern void cleanup_process(int64_t process_id);
extern int64_t kill_process(int64_t process_id);

// A stalled await parks for the full sleep: SIGALRM's default action turns that
// hang into a reported death.
enum { STALL_BUDGET_SECONDS = 20, QUICK_SECONDS = 5, GONE_WITHIN_MS = 1000 };

// A private directory under the temp root; `dir` is its absolute, symlink-free
// path, so a child's `pwd` compares with it byte for byte.
typedef struct {
  char dir[PATH_MAX];
} SpawnDir;

static void dir_open(SpawnDir *d) {
  const char *root = getenv("TMPDIR");
  char template[PATH_MAX];
  assert((size_t)snprintf(template, sizeof template, "%s/osprey_spawn_argv_XXXXXX",
                          root != NULL && root[0] != '\0' ? root : "/tmp") < sizeof template);
  char *made = mkdtemp(template);
  assert(made != NULL && realpath(made, d->dir) != NULL);
}

// `<`, `>` or "" then `name` under `d`: a stdio mode, whose path is `out + 1`.
static void dir_path(const SpawnDir *d, const char *prefix, const char *name, char *out,
                     size_t cap) {
  assert((size_t)snprintf(out, cap, "%s%s/%s", prefix, d->dir, name) < cap);
}

static void write_file(const char *path, const char *text) {
  FILE *f = fopen(path, "wb");
  assert(f != NULL && fputs(text, f) >= 0 && fclose(f) == 0);
}

// The whole of `path`, NUL-terminated; "" while it does not exist (yet).
static void read_file(const char *path, char *out, size_t cap) {
  FILE *f = fopen(path, "rb");
  out[0] = '\0';
  if (f == NULL)
    return;
  size_t got = fread(out, 1, cap - 1, f);
  out[got] = '\0';
  assert(feof(f) && fclose(f) == 0);
}

// Removes what the tests wrote under `d`, then `d`: anything left fails the rmdir.
static void dir_close(SpawnDir *d) {
  static const char *const files[] = {"out.txt", "err.txt", "in.txt", "pid.txt", NULL};
  char path[PATH_MAX];
  for (size_t i = 0; files[i] != NULL; i++) {
    dir_path(d, "", files[i], path, sizeof path);
    (void)remove(path);
  }
  assert(rmdir(d->dir) == 0 && "a test left a file behind");
}

// The stdio list: the modes of stdin, stdout and stderr.
static OspreyList *stdio_modes(const char *in, const char *out, const char *err) {
  const char *const items[] = {in, out, err, NULL};
  return pc_args_list(items);
}

// The descriptors this process holds: the entries of /dev/fd.
static int open_descriptors(void) {
  DIR *fds = opendir("/dev/fd");
  int count = 0;
  assert(fds != NULL);
  for (const struct dirent *entry = readdir(fds); entry != NULL; entry = readdir(fds))
    count += entry->d_name[0] != '.';
  assert(closedir(fds) == 0);
  return count;
}

// One spawnArgv run and what the callback must see (`args` NULL: none; `cwd`
// NULL: none, "": here).
typedef struct {
  const char *program;
  const char *const *args;
  const char *cwd;
  const char *in, *out, *err;
  int64_t exit_code;
  const char *want_out, *want_err;
} SpawnCase;

// The callback saw exactly `out` and `err`, then one exit event carrying `code`.
static void assert_captured(const char *out, const char *err, int64_t code) {
  pthread_mutex_lock(&g_capture.mutex);
  assert(strcmp(g_capture.out, out) == 0 && strcmp(g_capture.err, err) == 0);
  assert(g_capture.exit_events == 1 && g_capture.exit_code == code);
  pthread_mutex_unlock(&g_capture.mutex);
}

// Spawns `c` to completion: a handle with no Error, await's result, the
// callback's streams and exit event, then a released, refused handle.
static void run_spawn_case(const SpawnCase *c) {
  OspreyList *args = c->args != NULL ? pc_args_list(c->args) : NULL;
  OspreyList *stdio = stdio_modes(c->in, c->out, c->err);
  capture_reset();
  int64_t id = spawn_argv_with_handler(c->program, args, c->cwd, stdio, capture_handler);
  assert(id > 0 && osp_io_error() == NULL);
  assert(await_process(id) == c->exit_code);
  assert_captured(c->want_out, c->want_err, c->exit_code);
  cleanup_process(id);
  assert(await_process(id) == OSP_NO_STATUS && "a released handle is refused");
  osp_release(stdio);
  if (args != NULL)
    osp_release(args);
}

// `program` in `cwd` under `stdio` is an Error: no handle, a reason naming
// spawnArgv, `subject` and `detail`, and nothing ran.
static void assert_spawn_refused(const char *program, const char *cwd, OspreyList *stdio,
                                 const char *subject, const char *detail) {
  capture_reset();
  int64_t id = spawn_argv_with_handler(program, NULL, cwd, stdio, capture_handler);
  const char *reason = osp_io_error();
  assert(id < 0 && reason != NULL && strstr(reason, "spawnArgv") != NULL);
  assert(strstr(reason, subject) != NULL && strstr(reason, detail) != NULL);
  assert(g_capture.exit_events == 0 && "nothing ran");
  osp_io_error_clear();
}

// The pid the shell wrote to `path`, once it has: polls for a few seconds.
static pid_t await_pid_file(const char *path) {
  char text[32];
  for (int waited = 0; waited < QUICK_SECONDS * 1000; waited += 5) {
    read_file(path, text, sizeof text);
    pid_t pid = (pid_t)atol(text);
    if (pid > 0)
      return pid;
    usleep(5000);
  }
  assert(!"the shell never wrote its sleeper's pid");
  return 0;
}

// `pid` is gone within GONE_WITHIN_MS: no longer exists, or only a zombie
// (`ps` reports Z) its new parent, init, has not reaped yet.
static void assert_ends_within(pid_t pid) {
  for (int waited = 0; waited < GONE_WITHIN_MS; waited += 5) {
    if (kill(pid, 0) != 0 && errno == ESRCH)
      return;
    usleep(5000);
  }
  char command[64], state[16] = "";
  assert(snprintf(command, sizeof command, "ps -o stat= -p %ld 2>/dev/null", (long)pid) > 0);
  FILE *ps = popen(command, "r");
  assert(ps != NULL && fgets(state, sizeof state, ps) != NULL && pclose(ps) != -1);
  assert(state[0] == 'Z' && "a descendant outlived the end of its tree");
}

// [BUILTIN-PROCESS-SPAWN-ARGV] "pipe" hands a stream to the callback on its
// own event and "null" hands it to /dev/null, so nothing arrives; "" and no
// cwd both mean here; the exit code is exact; a stale I/O error is cleared,
// never reported as the spawn's.
static void test_stream_modes(void) {
  static const char *const script[] = {"-c", "echo out; echo err >&2; exit 7", NULL};
  static const SpawnCase cases[] = {
      {"sh", script, "", "null", "pipe", "pipe", 7, "out\n", "err\n"},
      {"sh", script, "", "null", "null", "pipe", 7, "", "err\n"},
      {"sh", script, "", "null", "pipe", "null", 7, "out\n", ""},
      {"sh", script, "", "null", "null", "null", 7, "", ""},
      {"sh", script, NULL, "null", "pipe", "pipe", 7, "out\n", "err\n"},
      {"true", NULL, "", "null", "pipe", "pipe", 0, "", ""},
  };
  osp_io_error_text("readFile", "stale.txt", "permission denied");
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++)
    run_spawn_case(&cases[i]);
}

// [BUILTIN-PROCESS-SPAWN-ARGV] awaitProcess reports the program's own exit
// code, 139 included, and -N for a signal death, as for spawnProcess
// [BUILTIN-PROCESS-STATUS].
static void test_exit_codes(void) {
  static const struct {
    const char *script;
    int64_t code;
  } cases[] = {{"exit 0", 0}, {"exit 1", 1}, {"exit 139", 139}, {"exit 255", 255},
               {"kill -9 $$", -SIGKILL}, {"kill -15 $$", -SIGTERM}, {"kill -11 $$", -SIGSEGV}};
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    const char *const args[] = {"-c", cases[i].script, NULL};
    SpawnCase c = {"sh", args, "", "null", "pipe", "pipe", cases[i].code, "", ""};
    run_spawn_case(&c);
  }
}

// [BUILTIN-PROCESS-SPAWN-ARGV] A mode its stream does not take, an empty one
// and a bare `<` or `>` are each an Error naming spawnArgv, the offending entry
// and what the stream takes, before anything runs.
static void test_bad_modes_refused(void) {
  static const struct {
    const char *in, *out, *err, *bad, *takes;
  } cases[] = {
      {"pipe", "pipe", "pipe", "pipe", "stdin takes"},
      {"null", "<x", "pipe", "<x", "stdout and stderr take"},
      {"null", "pipe", "<x", "<x", "stdout and stderr take"},
      {"null", "", "pipe", "", "stdout and stderr take"},
      {"<", "pipe", "pipe", "<", "stdin takes"},
      {"null", "pipe", ">", ">", "stdout and stderr take"},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    OspreyList *stdio = stdio_modes(cases[i].in, cases[i].out, cases[i].err);
    assert_spawn_refused("true", "", stdio, cases[i].bad, cases[i].takes);
    osp_release(stdio);
  }
}

// [BUILTIN-PROCESS-SPAWN-ARGV] A stdio list that is not three entries, or none at
// all, is an Error naming spawnArgv, "stdio" and the rule.
static void test_wrong_length_refused(void) {
  static const char *const two[] = {"null", "pipe", NULL};
  static const char *const four[] = {"null", "pipe", "pipe", "pipe", NULL};
  OspreyList *lists[] = {pc_args_list(two), pc_args_list(four), NULL};
  for (size_t i = 0; i < sizeof lists / sizeof lists[0]; i++) {
    assert_spawn_refused("true", "", lists[i], "stdio", "list three modes");
    if (lists[i] != NULL)
      osp_release(lists[i]);
  }
}

// [BUILTIN-PROCESS-SPAWN-ARGV] ">path" sends a stream to a file created new,
// so the callback sees nothing of it and the file holds the bytes; "<path"
// feeds stdin from a file, so `cat` copies it to the stdout pipe.
static void test_file_streams(void) {
  SpawnDir d;
  dir_open(&d);
  char in[PATH_MAX + 2], out[PATH_MAX + 2], err[PATH_MAX + 2], text[64];
  dir_path(&d, "<", "in.txt", in, sizeof in);
  dir_path(&d, ">", "out.txt", out, sizeof out);
  dir_path(&d, ">", "err.txt", err, sizeof err);
  write_file(in + 1, "from stdin\n");
  static const char *const script[] = {"-c", "echo out; echo err >&2", NULL};
  SpawnCase to_files = {"sh", script, d.dir, in, out, err, 0, "", ""};
  run_spawn_case(&to_files);
  read_file(out + 1, text, sizeof text);
  assert(strcmp(text, "out\n") == 0);
  read_file(err + 1, text, sizeof text);
  assert(strcmp(text, "err\n") == 0);
  SpawnCase from_file = {"cat", NULL, d.dir, in, "pipe", "null", 0, "from stdin\n", ""};
  run_spawn_case(&from_file);
  // With stdin closed the file opens as fd 0. It must survive exec even
  // though no dup2 is needed to move it onto the child's stdin.
  int saved = dup(STDIN_FILENO);
  assert(saved >= 0 && close(STDIN_FILENO) == 0);
  run_spawn_case(&from_file);
  assert(dup2(saved, STDIN_FILENO) == STDIN_FILENO && close(saved) == 0);
  dir_close(&d);
}

// [BUILTIN-PROCESS-SPAWN-ARGV] ">path" never truncates: a second run to the
// same file is an Error naming it and the file keeps its first content; a file
// in a directory that does not exist is an Error too. Nothing runs.
static void test_existing_output_file_refused(void) {
  SpawnDir d;
  dir_open(&d);
  char out[PATH_MAX + 2], missing[PATH_MAX + 2], text[64];
  dir_path(&d, ">", "out.txt", out, sizeof out);
  dir_path(&d, ">", "missing/x.txt", missing, sizeof missing);
  write_file(out + 1, "first\n");
  OspreyList *stdio = stdio_modes("null", out, "pipe");
  assert_spawn_refused("sh", "", stdio, out + 1, "File exists");
  osp_release(stdio);
  read_file(out + 1, text, sizeof text);
  assert(strcmp(text, "first\n") == 0 && "the existing file was truncated");
  stdio = stdio_modes("null", "pipe", missing);
  assert_spawn_refused("sh", "", stdio, missing + 1, "No such file");
  osp_release(stdio);
  dir_close(&d);
}

// [BUILTIN-PROCESS-ARGV-BATCH] A batch script is refused on every host before
// anything runs, naming spawnArgv and cmd.exe; a missing or empty program name
// is an Error naming "program".
static void test_program_refused(void) {
  static const struct {
    const char *program, *subject, *detail;
  } cases[] = {{"probe.bat", "probe.bat", "cmd.exe"},
               {"probe.CMD", "probe.CMD", "cmd.exe"},
               {"probe.cmd.", "probe.cmd.", "cmd.exe"},
               {"./dir/probe.BaT", "probe.BaT", "cmd.exe"},
               {NULL, "program", "Invalid argument"},
               {"", "program", "Invalid argument"}};
  OspreyList *stdio = stdio_modes("null", "pipe", "pipe");
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++)
    assert_spawn_refused(cases[i].program, "", stdio, cases[i].subject, cases[i].detail);
  osp_release(stdio);
}

// [BUILTIN-PROCESS-SPAWN-ARGV] A missing program and a cwd that does not exist
// fail inside the child, at exec and chdir; the runtime waits for that, so each
// is an Error naming the program and the errno's text, with no handle, and a
// failed spawn leaves no descriptor behind.
static void test_exec_failures(void) {
  OspreyList *stdio = stdio_modes("null", "pipe", "pipe");
  int before = open_descriptors();
  for (int round = 0; round < 8; round++) {
    assert_spawn_refused("osprey_no_such_program_99999", "", stdio,
                         "osprey_no_such_program_99999", "No such file");
    assert_spawn_refused("pwd", "/osprey/nonexistent/cwd/99999", stdio, "pwd", "No such file");
  }
  assert(open_descriptors() == before && "a failed spawn leaked a descriptor");
  osp_release(stdio);
}

// [BUILTIN-PROCESS-SPAWN-ARGV] Three modes to /dev/null take exactly the three
// descriptors a budget of three leaves, so the exec report pipe is what runs
// out: no handle, an Error naming spawnArgv and the program, nothing run, and
// every descriptor comes back.
static void probe_report_pipe_denied(void) {
  OspreyList *stdio = stdio_modes("null", "null", "null");
  capture_reset();
  assert(spawn_argv_with_handler("true", NULL, "", stdio, capture_handler) < 0);
  const char *reason = osp_io_error();
  assert(reason != NULL && strstr(reason, "spawnArgv") != NULL && strstr(reason, "true") != NULL);
  assert(g_capture.exit_events == 0 && "nothing ran");
  osp_io_error_clear();
  osp_release(stdio);
}

static void test_report_pipe_denied(void) {
  int before = open_descriptors();
  with_descriptor_budget(3, probe_report_pipe_denied);
  assert(open_descriptors() == before && "the refusal returns every descriptor");
}

// A handler with no SA_RESTART: the syscalls it interrupts return EINTR.
static volatile sig_atomic_t storm_signals;
static void note_signal(int sig) { (void)sig; storm_signals++; }

// [BUILTIN-PROCESS-SPAWN-ARGV] A signal whose handler restarts nothing fires
// thousands of times a second across whole spawns: the parent's wait for the
// child's exec, its waits and its reads all restart, and every spawn still
// succeeds with its output intact.
static void test_spawn_under_a_signal_storm(void) {
  struct sigaction storm = {.sa_handler = note_signal}, saved;
  struct itimerval every = {{0, 200}, {0, 200}}, off = {{0, 0}, {0, 0}};
  static const char *const args[] = {"-c", "echo storm", NULL};
  SpawnCase c = {"sh", args, "", "null", "pipe", "pipe", 0, "storm\n", ""};
  assert(sigaction(SIGALRM, &storm, &saved) == 0);
  assert(setitimer(ITIMER_REAL, &every, NULL) == 0);
  for (int round = 0; round < 20; round++)
    run_spawn_case(&c);
  assert(setitimer(ITIMER_REAL, &off, NULL) == 0);
  assert(sigaction(SIGALRM, &saved, NULL) == 0);
  assert(storm_signals > 0 && "the storm fired");
}

// [BUILTIN-PROCESS-SPAWN-ARGV] The program runs in `cwd`: `pwd` prints it.
static void test_cwd(void) {
  SpawnDir d;
  dir_open(&d);
  char want[PATH_MAX + 2];
  assert((size_t)snprintf(want, sizeof want, "%s\n", d.dir) < sizeof want);
  SpawnCase c = {"pwd", NULL, d.dir, "null", "pipe", "pipe", 0, want, ""};
  run_spawn_case(&c);
  dir_close(&d);
}

// An Osprey function value as the callback [BUILTIN-PROCESS-CLOSURE]: the cell
// goes back to its code, which receives the events a handler would.
typedef struct {
  void (*code)(void *cell, int64_t id, int64_t event, char *data);
  int events;
} ClosureCell;

static void closure_callback(void *cell, int64_t id, int64_t event, char *data) {
  ClosureCell *c = cell;
  assert(c->code == closure_callback);
  c->events++;
  capture_handler(id, event, data);
}

static ClosureCell closure_cell = {closure_callback, 0};

static void test_closure_callback(void) {
  OspreyList *stdio = stdio_modes("null", "pipe", "pipe");
  capture_reset();
  int64_t id = spawn_argv_with_closure("echo", NULL, "", stdio, &closure_cell);
  assert(id > 0 && osp_io_error() == NULL && await_process(id) == 0);
  assert_captured("\n", "", 0);
  assert(closure_cell.events == 2 && "the stdout data, then the exit");
  cleanup_process(id);
  osp_release(stdio);
}

// [BUILTIN-PROCESS-SPAWN-ARGV] The handle takes killProcess: a running
// `sleep 30` ends at once, awaitProcess reports -9 and the exit event fires
// once [BUILTIN-PROCESS-KILL]; a second kill is still Success.
static void test_kill_a_running_program(void) {
  OspreyList *args = pc_args_list((const char *const []){"30", NULL});
  OspreyList *stdio = stdio_modes("null", "pipe", "pipe");
  capture_reset();
  int64_t id = spawn_argv_with_handler("sleep", args, "", stdio, capture_handler);
  time_t started = time(NULL);
  assert(id > 0 && osp_io_error() == NULL);
  alarm(STALL_BUDGET_SECONDS);
  assert(kill_process(id) == 0 && await_process(id) == -9);
  alarm(0);
  assert(difftime(time(NULL), started) < QUICK_SECONDS);
  assert_captured("", "", -9);
  assert(kill_process(id) == 0 && await_process(id) == -9);
  cleanup_process(id);
  osp_release(stdio);
  osp_release(args);
}

// [BUILTIN-PROCESS] A child that closes its stdout and keeps running: the
// monitor reads end of file, closes that pipe once instead of spinning on it,
// and the exit event still arrives exactly once with the status.
static void test_stdout_closed_early(void) {
  capture_reset();
  int64_t id = spawn_process_with_handler("sh -c 'exec >&-; sleep 0.3'", capture_handler);
  time_t started = time(NULL);
  assert(id > 0 && await_process(id) == 0);
  assert(difftime(time(NULL), started) < QUICK_SECONDS);
  assert_captured("", "", 0);
  cleanup_process(id);
}

// The shell that leaves a sleeper in a session of its own and waits for it,
// writing its pid to `pid_file`.
static void sleeper_command(const char *pid_file, char *out, size_t cap) {
  assert((size_t)snprintf(out, cap,
                          "perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV' sleep 30 & "
                          "echo $! > '%s'; wait",
                          pid_file) < cap);
}

// [BUILTIN-PROCESS-TREE] A descendant that left its shell's group with setsid()
// is out of reach of kill(-group): killProcess freezes the tree, finds it by
// its parent and ends it too, within a second of the kill.
static void test_kill_ends_a_session_of_its_own(void) {
  SpawnDir d;
  dir_open(&d);
  char pid_file[PATH_MAX], command[PATH_MAX + 128];
  dir_path(&d, "", "pid.txt", pid_file, sizeof pid_file);
  sleeper_command(pid_file, command, sizeof command);
  capture_reset();
  int64_t id = spawn_process_with_handler(command, capture_handler);
  assert(id > 0);
  pid_t sleeper = await_pid_file(pid_file);
  assert(kill(sleeper, 0) == 0 && "the sleeper runs before the kill");
  alarm(STALL_BUDGET_SECONDS);
  assert(kill_process(id) == 0 && await_process(id) == -9);
  alarm(0);
  assert_ends_within(sleeper);
  assert_captured("", "", -9);
  cleanup_process(id);
  dir_close(&d);
}

void run_process_spawn_argv_tests(void) {
  test_stream_modes();
  test_exit_codes();
  test_bad_modes_refused();
  test_wrong_length_refused();
  test_existing_output_file_refused();
  test_file_streams();
  test_program_refused();
  test_exec_failures();
  test_report_pipe_denied();
  test_spawn_under_a_signal_storm();
  test_cwd();
  test_closure_callback();
  test_kill_a_running_program();
  test_stdout_closed_early();
  test_kill_ends_a_session_of_its_own();
}
