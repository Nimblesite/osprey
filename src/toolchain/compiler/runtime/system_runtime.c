#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "effects_runtime.h"
#include "memory_hooks.h"
#include "osprey_thread.h"
#include "io_error.h"
#include "process_rules.h"

// The process runtime spawns children and streams their output. POSIX uses
// fork/exec/pipe/select; Windows uses the Win32 process APIs from <windows.h>
// (via the compat header). pthreads work on both (winpthreads on Windows).
// The file/JSON/string helpers at the bottom are portable and built everywhere.
//
// wasm32-wasip1 has neither fork/exec nor usable pthreads, so the process half
// is compiled only for native targets — the same split effects_runtime.c makes
// for thread-based continuations. This unit stays in the wasm archive for its
// stdio line-buffering constructor; the portable file half moved to
// file_runtime.c, which is in every archive. [WASM-TARGET]
#ifndef __wasm__
#include <pthread.h>
#ifdef _WIN32
#include "osprey_win_compat.h"
#else
#include <fcntl.h>
#include <signal.h>
#include <sys/select.h>
#include <sys/wait.h>
#include <unistd.h>
#endif
#endif // !__wasm__

#ifndef __wasm__
// Process event handler function type - Osprey provides this callback
typedef void (*ProcessEventHandler)(int64_t process_id, int64_t event_type,
                                    char *data);

// Event types for process callbacks
#define PROCESS_STDOUT_DATA 1
#define PROCESS_STDERR_DATA 2
#define PROCESS_EXIT 3

// Max concurrently tracked processes (shared by both platform implementations).
#define MAX_PROCESSES 1000

// Who may still touch a record, shared by both platform records
// [BUILTIN-PROCESS-RELEASE]. All three fields are guarded by process_mutex.
typedef struct {
  int64_t users;  // awaits and cleanups currently holding the record
  int monitor;    // MONITOR_RUNNING, MONITOR_JOINING or MONITOR_JOINED
  bool released;  // out of the table: the last user frees it
} ProcessLifecycle;

// What a spawned child runs and what replaces its stdio
// [BUILTIN-PROCESS-SPAWN-ARGV]. `argv` NULL runs `command` through the shell;
// a `stdio` entry of -1 keeps the default (stdin inherited, stdout and stderr
// piped to the callback). Borrowed: valid only while the spawn call runs,
// which waits for the child's exec.
typedef struct {
  char *const *argv;
  const char *cwd;
  intptr_t stdio[3]; // a POSIX descriptor or a Win32 HANDLE
} ChildPlan;

static const ChildPlan SHELL_PLAN = {NULL, NULL, {-1, -1, -1}};

#ifndef _WIN32
// Process result structure
typedef struct {
  int64_t process_id;          // Process ID for tracking
  char *command;               // Command being executed
  int64_t exit_code;           // Process exit code
  bool is_running;             // Process status
  pthread_t monitor_thread;    // Thread monitoring the process
  pthread_mutex_t mutex;       // Mutex for thread safety
  int stdout_pipe[2];          // Pipes for capturing stdout
  int stderr_pipe[2];          // Pipes for capturing stderr
  pid_t pid;                   // Actual process PID
  ProcessEventHandler handler; // Callback for events
  HandlerSnapshot *effects;    // The spawner's effect handlers, until the monitor starts
  ProcessLifecycle life;       // Who may still touch this record
  const ChildPlan *plan;       // What the child runs; only during the spawn
} ProcessResult;

// A POSIX record holds no handle once its monitor has closed the pipes.
static void close_process_handles(ProcessResult *proc) { (void)proc; }

#include "system_process_records.h"
#include "process_guard.h"
#include "process_tree_posix.h"
#include "system_process_posix.h"

#else // _WIN32 — Win32 process runtime

// Windows process result: same shape as the POSIX one but with Win32 handles
// instead of pipe fds + pid. The monitor thread (winpthreads) reads the child's
// stdout/stderr pipes and reports exit, mirroring the POSIX implementation.
typedef struct {
  int64_t process_id;
  char *command;
  int64_t exit_code;
  bool is_running;
  pthread_t monitor_thread;
  pthread_mutex_t mutex;
  HANDLE stdout_rd; // read end of child's stdout
  HANDLE stderr_rd; // read end of child's stderr
  HANDLE process;   // child process handle
  HANDLE job;       // Job Object holding the child and every descendant
  bool killed;      // kill_process ended it: report -9, as SIGKILL does on POSIX
  ProcessEventHandler handler;
  HandlerSnapshot *effects; // The spawner's effect handlers, until the monitor starts
  ProcessLifecycle life;    // Who may still touch this record
} ProcessResult;

// The handles a monitored record holds; its monitor has finished.
static void close_process_handles(ProcessResult *proc) {
  CloseHandle(proc->process);
  CloseHandle(proc->job);
}

#include "system_process_records.h"

// A Job Object that ends every process in it when its last handle closes,
// which includes this process dying by TerminateProcess: no child outlives
// its Osprey parent [BUILTIN-PROCESS-ORPHANS]. NULL with the last error set.
HANDLE osp_win_create_job(void) {
  HANDLE job = CreateJobObjectA(NULL, NULL);
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits;
  memset(&limits, 0, sizeof(limits));
  limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
  if (job && !SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits,
                                      sizeof(limits))) {
    CloseHandle(job);
    return NULL;
  }
  return job;
}

#ifdef OSP_WIN_SPAWN_SEAMS
extern void *osp_win_seam_malloc(size_t size);
extern char *osp_win_seam_strdup(const char *s);
extern int osp_win_seam_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *a);
extern BOOL osp_win_seam_create_pipe(PHANDLE rd, PHANDLE wr, LPSECURITY_ATTRIBUTES sa, DWORD sz);
extern BOOL osp_win_seam_set_handle_info(HANDLE h, DWORD mask, DWORD flags);
extern BOOL osp_win_seam_create_process(LPCSTR app, LPSTR cmd, LPSECURITY_ATTRIBUTES pa,
                                        LPSECURITY_ATTRIBUTES ta, BOOL inherit, DWORD flags,
                                        LPVOID env, LPCSTR dir, LPSTARTUPINFOA si,
                                        LPPROCESS_INFORMATION pi);
extern int osp_win_seam_thread_start(pthread_t *t, void *(*fn)(void *), void *arg, bool detached);
extern HANDLE osp_win_seam_create_job(void);
extern BOOL osp_win_seam_assign_job(HANDLE job, HANDLE process);
#define OSP_WIN_MALLOC(sz) osp_win_seam_malloc(sz)
#define OSP_WIN_STRDUP(s) osp_win_seam_strdup(s)
#define OSP_WIN_MUTEX_INIT(m, a) osp_win_seam_mutex_init(m, a)
#define OSP_WIN_CREATE_PIPE(r, w, sa, sz) osp_win_seam_create_pipe(r, w, sa, sz)
#define OSP_WIN_SET_HANDLE_INFO(h, m, f) osp_win_seam_set_handle_info(h, m, f)
#define OSP_WIN_CREATE_PROCESS(a, c, pa, ta, i, fl, e, d, si, pi) \
  osp_win_seam_create_process(a, c, pa, ta, i, fl, e, d, si, pi)
#define OSP_WIN_THREAD_START(t, fn, arg, det) osp_win_seam_thread_start(t, fn, arg, det)
#define OSP_WIN_CREATE_JOB() osp_win_seam_create_job()
#define OSP_WIN_ASSIGN_JOB(job, process) osp_win_seam_assign_job(job, process)
#else
#define OSP_WIN_MALLOC(sz) malloc(sz)
#define OSP_WIN_STRDUP(s) strdup(s)
#define OSP_WIN_MUTEX_INIT(m, a) pthread_mutex_init(m, a)
#define OSP_WIN_CREATE_PIPE(r, w, sa, sz) CreatePipe(r, w, sa, sz)
#define OSP_WIN_SET_HANDLE_INFO(h, m, f) SetHandleInformation(h, m, f)
#define OSP_WIN_CREATE_PROCESS(a, c, pa, ta, i, fl, e, d, si, pi) \
  CreateProcessA(a, c, pa, ta, i, fl, e, d, si, pi)
#define OSP_WIN_THREAD_START(t, fn, arg, det) osp_thread_start(t, fn, arg, det)
#define OSP_WIN_CREATE_JOB() osp_win_create_job()
#define OSP_WIN_ASSIGN_JOB(job, process) AssignProcessToJobObject(job, process)
#endif

// Close both ends of a handle pair created for a process that will not run.
static void close_handle_pair(HANDLE first, HANDLE second) {
  CloseHandle(first);
  CloseHandle(second);
}

// Drain all bytes currently readable on a pipe, dispatching each chunk to the handler.
static void drain_pipe(ProcessResult *proc, HANDLE pipe, int64_t event_type) {
  DWORD avail = 0;
  while (PeekNamedPipe(pipe, NULL, 0, NULL, &avail, NULL) && avail > 0) {
    char buffer[1024];
    DWORD to_read = avail < sizeof(buffer) - 1 ? avail : (DWORD)(sizeof(buffer) - 1);
    DWORD got = 0;
    if (!ReadFile(pipe, buffer, to_read, &got, NULL) || got == 0) {
      return;
    }
    buffer[got] = '\0';
    process_event(proc, event_type, buffer);
  }
}

static void *process_monitor_thread(void *arg) {
  ProcessResult *proc = (ProcessResult *)arg;

  enter_process_effects(proc);
  while (proc->is_running) {
    drain_pipe(proc, proc->stdout_rd, PROCESS_STDOUT_DATA);
    drain_pipe(proc, proc->stderr_rd, PROCESS_STDERR_DATA);

    DWORD wait = WaitForSingleObject(proc->process, 100); // 100ms poll
    if (wait == WAIT_OBJECT_0) {
      // Process exited — drain any final output, then report exit.
      drain_pipe(proc, proc->stdout_rd, PROCESS_STDOUT_DATA);
      drain_pipe(proc, proc->stderr_rd, PROCESS_STDERR_DATA);

      DWORD code = 0;
      GetExitCodeProcess(proc->process, &code);
      // The shell's leftovers end with it [BUILTIN-PROCESS-ORPHANS].
      (void)TerminateJobObject(proc->job, 1);
      pthread_mutex_lock(&proc->mutex);
      proc->is_running = false;
      proc->exit_code = osp_process_exit_status(!proc->killed, (int64_t)code, proc->killed, 9, -1);
      pthread_mutex_unlock(&proc->mutex);

      char exit_code_str[32];
      snprintf(exit_code_str, sizeof(exit_code_str), "%lld",
               (long long)proc->exit_code);
      process_event(proc, PROCESS_EXIT, exit_code_str);
      break;
    }
  }

  CloseHandle(proc->stdout_rd);
  CloseHandle(proc->stderr_rd);
  // The callbacks ran Osprey code here; release this thread's handler stack.
  __osprey_handler_stack_cleanup();
  return NULL;
}

// cmd.exe's own line limit (8191 characters) plus the terminator.
#define WIN_COMMAND_LINE_MAX 8192

// The Win32 twin. [BUILTIN-PROCESS-FAILURE] is platform-neutral, so this must
// unwind exactly as the POSIX path does: pipes checked separately so a failed
// second one does not strand the first, the record's mutex destroyed on every
// teardown, and the unmonitorable child both ended and WAITED FOR before its
// handle is released.
// Defined with runArgv in process_capture_win.h, included below.
static char *capture_line(char *const argv[]);
static int capture_win_errno(DWORD error);

// The command line: spawnArgv's argv quoted for CommandLineToArgvW, or the
// shell command after `cmd.exe /c`; -1 when it does not fit.
static int spawn_command_line(char *cmdline, size_t room, const char *command,
                              const ChildPlan *plan) {
  if (!plan->argv)
    return snprintf(cmdline, room, "cmd.exe /c %s", command);
  char *line = capture_line(plan->argv);
  int written = line ? snprintf(cmdline, room, "%s", line) : -1;
  free(line);
  return written;
}

// The handle the child takes for one stream: the plan's file, or `fallback`.
static HANDLE plan_handle(const ChildPlan *plan, int stream, HANDLE fallback) {
  return plan->stdio[stream] == -1 ? fallback : (HANDLE)plan->stdio[stream];
}

static int64_t spawn_process(const char *command, ProcessCallback callback,
                             const ChildPlan *plan) {
  // A command longer than the command line is refused before anything is
  // created: truncating it would run a different, cut-off command.
  char cmdline[WIN_COMMAND_LINE_MAX];
  int written = command && process_callback_present(callback)
                    ? spawn_command_line(cmdline, sizeof(cmdline), command, plan)
                    : -1;
  if (written < 0 || (size_t)written >= sizeof(cmdline)) {
    return -1;
  }

  pthread_mutex_lock(&process_mutex);
  int64_t process_id = claim_process_id();
  if (process_id < 0) {
    pthread_mutex_unlock(&process_mutex);
    return process_id;
  }

  ProcessResult *proc = OSP_WIN_MALLOC(sizeof(ProcessResult));
  if (!proc) {
    pthread_mutex_unlock(&process_mutex);
    return -3;
  }

  proc->process_id = process_id;
  proc->exit_code = -999;
  proc->is_running = true;
  if (OSP_WIN_MUTEX_INIT(&proc->mutex, NULL) != 0) {
    free(proc);
    pthread_mutex_unlock(&process_mutex);
    return -3;
  }
  if (!adopt_process_callback(proc, callback)) {
    pthread_mutex_destroy(&proc->mutex);
    free(proc);
    pthread_mutex_unlock(&process_mutex);
    return -3;
  }
  proc->command = OSP_WIN_STRDUP(command);
  if (proc->command == NULL) {
    return abandon_process(proc, -3);
  }

  // Inheritable pipes for the child's stdout/stderr. Checked separately for
  // the same reason as the POSIX pipes: one combined condition leaks the pair
  // that succeeded when the second one fails.
  SECURITY_ATTRIBUTES sa = {sizeof(sa), NULL, TRUE};
  HANDLE out_rd = NULL, out_wr = NULL, err_rd = NULL, err_wr = NULL;
  if (!OSP_WIN_CREATE_PIPE(&out_rd, &out_wr, &sa, 0)) {
    return abandon_process(proc, -4);
  }
  if (!OSP_WIN_CREATE_PIPE(&err_rd, &err_wr, &sa, 0)) {
    close_handle_pair(out_rd, out_wr);
    return abandon_process(proc, -4);
  }
  // The read ends stay in this process. If they cannot be marked
  // non-inheritable the child would hold a copy of each, and the reads here
  // would never see EOF because the write end is not the only one left open.
  // That is a spawn that can never finish, so it is a spawn that must fail.
  if (!OSP_WIN_SET_HANDLE_INFO(out_rd, HANDLE_FLAG_INHERIT, 0) ||
      !OSP_WIN_SET_HANDLE_INFO(err_rd, HANDLE_FLAG_INHERIT, 0)) {
    close_handle_pair(out_rd, out_wr);
    close_handle_pair(err_rd, err_wr);
    return abandon_process(proc, -4);
  }

  STARTUPINFOA si = {0};
  si.cb = sizeof(si);
  si.dwFlags = STARTF_USESTDHANDLES;
  si.hStdOutput = plan_handle(plan, 1, out_wr);
  si.hStdError = plan_handle(plan, 2, err_wr);
  si.hStdInput = plan_handle(plan, 0, GetStdHandle(STD_INPUT_HANDLE));
  const char *cwd = plan->cwd && plan->cwd[0] != '\0' ? plan->cwd : NULL;

  // The child starts suspended and joins its Job Object before it runs, so
  // nothing it starts can escape kill_process [BUILTIN-PROCESS-KILL].
  HANDLE job = OSP_WIN_CREATE_JOB();
  PROCESS_INFORMATION pi = {0};
  BOOL ok = job && OSP_WIN_CREATE_PROCESS(NULL, cmdline, NULL, NULL, TRUE, CREATE_SUSPENDED,
                                          NULL, cwd, &si, &pi);
  if (!ok && plan->argv)
    osp_io_error_set("spawnArgv", command, capture_win_errno(GetLastError()));

  // The write ends belong to the child now; close our copies so reads see EOF.
  CloseHandle(out_wr);
  CloseHandle(err_wr);

  if (ok && !OSP_WIN_ASSIGN_JOB(job, pi.hProcess)) {
    // Never resumed, so it ran nothing: end it and wait before letting go.
    (void)TerminateProcess(pi.hProcess, 1);
    WaitForSingleObject(pi.hProcess, INFINITE);
    close_handle_pair(pi.hProcess, pi.hThread);
    ok = FALSE;
  }
  if (!ok) {
    if (job) {
      CloseHandle(job);
    }
    close_handle_pair(out_rd, err_rd);
    return abandon_process(proc, -6);
  }

  ResumeThread(pi.hThread);
  CloseHandle(pi.hThread);
  proc->process = pi.hProcess;
  proc->job = job;
  proc->killed = false;
  proc->stdout_rd = out_rd;
  proc->stderr_rd = err_rd;
  processes[process_slot(process_id)] = proc;

  // Monitor thread fires user callbacks concurrently with the caller.
  osp_mem_notify_multithreaded();
  if (OSP_WIN_THREAD_START(&proc->monitor_thread, process_monitor_thread, proc, false) != 0) {
    // Same contract as the POSIX -5 arm: end the unmonitorable child and WAIT
    // for it before releasing the handle. The WAIT is what proves nothing is
    // left, not the request: TerminateProcess is asynchronous, so its success
    // only says the kernel accepted it, and its one realistic failure is that
    // the process has already exited -- which is the same outcome. So both
    // branches wait. This cannot park the way a SIGTERM can: the handle came
    // from CreateProcess with full access and termination is not something the
    // target may decline.
    (void)TerminateJobObject(proc->job, 1);
    WaitForSingleObject(proc->process, INFINITE);
    close_handle_pair(proc->process, proc->job);
    close_handle_pair(out_rd, err_rd);
    processes[process_slot(process_id)] = NULL;
    return abandon_process(proc, -5);
  }

  pthread_mutex_unlock(&process_mutex);
  return process_id;
}

// Ends the whole job of a running process, so descendants go with the shell,
// reporting whether Windows refused. A shell that already exited has nothing
// left to end and keeps its own status. Caller holds proc->mutex.
static bool signal_process_tree(ProcessResult *proc) {
  if (WaitForSingleObject(proc->process, 0) != WAIT_TIMEOUT)
    return false;
  if (!TerminateJobObject(proc->job, 1))
    return true;
  proc->killed = true;
  return false;
}

#endif // _WIN32

// A raw C function: a named Osprey function lowered to its code pointer.
int64_t spawn_process_with_handler(const char *command, ProcessEventHandler handler) {
  return spawn_process(command, (ProcessCallback){handler, NULL}, &SHELL_PLAN);
}

// An Osprey function value, such as a capturing lambda [BUILTIN-PROCESS-CLOSURE].
int64_t spawn_process_with_closure(const char *command, void *closure) {
  return spawn_process(command, (ProcessCallback){NULL, closure}, &SHELL_PLAN);
}

bool osp_process_handle_live(int64_t occupant, int64_t handle) {
  return handle >= 1 && occupant == handle;
}

int64_t osp_process_kill_outcome(bool live, bool running, bool refused) {
  if (!live)
    return -1;
  return running && refused ? -2 : 0;
}

bool osp_process_record_freed(int64_t users_left, bool released) {
  return released && users_left == 0;
}

bool osp_guard_replace(bool connected, bool peer_gone) {
  return !connected || peer_gone;
}

bool osp_guard_has_room(int64_t count, int64_t capacity) {
  return count < capacity;
}

int64_t osp_process_exit_status(bool exited, int64_t exit_code, bool signaled,
                                int64_t term_signal, int64_t fallback) {
  if (exited)
    return exit_code;
  return signaled && term_signal > 0 ? -term_signal : fallback;
}

int64_t osp_capture_status_outcome(bool live, int64_t exit_code, int64_t term_signal) {
  if (!live)
    return -1;
  return term_signal > 0 ? -2 : exit_code;
}

int64_t osp_capture_signal_outcome(bool live, int64_t term_signal) {
  return live && term_signal >= 0 ? term_signal : -1;
}

int64_t osp_stdio_mode_kind(int64_t stream, bool is_pipe, bool is_null, bool reads, bool writes,
                            bool has_path) {
  int64_t output = is_pipe ? OSP_STDIO_KEEP
                           : (writes && has_path ? OSP_STDIO_WRITE_FILE : OSP_STDIO_BAD);
  int64_t input = reads && has_path ? OSP_STDIO_READ_FILE : OSP_STDIO_BAD;
  int64_t kind = stream == 0 ? input : output;
  return stream < 0 || stream > 2 ? OSP_STDIO_BAD : (is_null ? OSP_STDIO_NUL : kind);
}

bool osp_capture_tail_more(int64_t taken, int64_t cap, bool ready) {
  return ready && taken < cap;
}

bool osp_tree_should_add(bool group_in_set, bool parent_in_set, bool is_self, bool already_in_set) {
  return (group_in_set || parent_in_set) && !is_self && !already_in_set;
}

bool osp_tree_freeze_more(bool grew, int64_t round, int64_t max_rounds) {
  return grew && round < max_rounds;
}

int64_t osp_process_reap_action(int64_t look) {
  if (look == 1)
    return OSP_REAP_KILL_AND_WAIT;
  return look < 0 ? OSP_REAP_WAIT_ONLY : OSP_REAP_NONE;
}

// The reason an Osprey `Error` carries for a failed kill [BUILTIN-FILE-ERRMSG].
static int64_t report_kill_outcome(int64_t process_id, int64_t outcome) {
  char subject[32];
  snprintf(subject, sizeof(subject), "process %lld", (long long)process_id);
  if (outcome == -1)
    osp_io_error_text("killProcess", subject, "no such handle: never issued or already released");
  if (outcome == -2)
    osp_io_error_text("killProcess", subject, "the operating system refused to end it");
  return outcome;
}

// Ends a running tree for cleanup_process. Caller holds process_mutex.
static void end_running_tree(ProcessResult *proc) {
  pthread_mutex_lock(&proc->mutex);
  if (proc->is_running)
    (void)signal_process_tree(proc);
  pthread_mutex_unlock(&proc->mutex);
}

// Implements [BUILTIN-PROCESS-KILL]. process_mutex keeps the record from being
// freed; its own mutex keeps the monitor from reaping the shell mid-kill.
int64_t kill_process(int64_t process_id) {
  osp_io_error_clear();
  pthread_mutex_lock(&process_mutex);
  ProcessResult *proc = process_at(process_id);
  bool running = false;
  bool refused = false;
  if (proc) {
    pthread_mutex_lock(&proc->mutex);
    running = proc->is_running;
    refused = running && signal_process_tree(proc);
    pthread_mutex_unlock(&proc->mutex);
  }
  pthread_mutex_unlock(&process_mutex);
  return report_kill_outcome(process_id, osp_process_kill_outcome(proc != NULL, running, refused));
}

// Ends a running tree, joins its monitor, then takes the record out of the
// table [BUILTIN-PROCESS-RELEASE]. The slot and its callback stay until the
// monitor has finished, so a later handle in the slot never gets this one's
// events. From the record's own callback the monitor cannot be joined, so the
// handle stays live until released from elsewhere.
void cleanup_process(int64_t process_id) {
  pthread_mutex_lock(&process_mutex);
  ProcessResult *proc = process_use(process_id);
  if (proc && !on_own_monitor(proc)) {
    end_running_tree(proc);
    join_monitor(proc);
    release_slot(proc);
  }
  process_unuse(proc);
  pthread_mutex_unlock(&process_mutex);
}

// The exit status; -1 for a dead handle or from the record's own callback.
int64_t await_process(int64_t process_id) {
  pthread_mutex_lock(&process_mutex);
  ProcessResult *proc = process_use(process_id);
  int64_t code = -1;
  if (proc && !on_own_monitor(proc)) {
    join_monitor(proc);
    code = proc->exit_code;
  }
  process_unuse(proc);
  pthread_mutex_unlock(&process_mutex);
  return code;
}

#ifndef OSP_SYMBOLIC
// runArgv: argv with no shell, captured to completion (#519).
#include "process_capture.h"
// spawnArgv: argv with no shell, killable, stdio to files (#786).
#include "process_spawn_argv.h"
#else
#include "collection_runtime.h"

int64_t osprey_run_argv(const char *program, OspreyList *args, const char *cwd) {
  (void)program;
  (void)args;
  (void)cwd;
  return -1;
}

int64_t osprey_run_status(int64_t handle) {
  (void)handle;
  return -1;
}

int64_t osprey_run_signal(int64_t handle) {
  (void)handle;
  return -1;
}

char *osprey_run_stdout(int64_t handle) {
  (void)handle;
  return NULL;
}

char *osprey_run_stderr(int64_t handle) {
  (void)handle;
  return NULL;
}

int64_t osprey_run_free(int64_t handle) {
  (void)handle;
  return -1;
}

int64_t spawn_argv_with_handler(const char *program, OspreyList *args, const char *cwd,
                                OspreyList *modes, ProcessEventHandler handler) {
  (void)program;
  (void)args;
  (void)cwd;
  (void)modes;
  (void)handler;
  return -1;
}

int64_t spawn_argv_with_closure(const char *program, OspreyList *args, const char *cwd,
                                OspreyList *modes, void *closure) {
  (void)program;
  (void)args;
  (void)cwd;
  (void)modes;
  (void)closure;
  return -1;
}
#endif
#endif // !__wasm__ — fork/exec/pthreads are absent on wasm32-wasip1

// read_file / write_file live in file_runtime.c: they are portable, they share
// the failure channel in io_error.h, and keeping them here left this unit's
// only wasm-relevant content buried under the process runtime.

