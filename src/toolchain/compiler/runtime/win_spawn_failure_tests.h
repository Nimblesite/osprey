// Win32 parity suite for [BUILTIN-PROCESS-FAILURE], [BUILTIN-PROCESS-RECYCLE],
// [BUILTIN-PROCESS-KILL]
// (#228) and the Win32 drain_pipe >1023-byte buffered output regression.
// Built only in windows_runtime_tests with -DOSP_WIN_SPAWN_SEAMS=1; the shipped
// archives never compile these seams.
#ifndef OSPREY_WIN_SPAWN_FAILURE_TESTS_H
#define OSPREY_WIN_SPAWN_FAILURE_TESTS_H

#ifdef _WIN32
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

#include "io_error.h"
#include "osprey_thread.h"

extern int64_t spawn_process_with_handler(const char *command,
                                          void (*handler)(int64_t, int64_t, char *));
extern int64_t await_process(int64_t process_id);
extern void cleanup_process(int64_t process_id);
extern int64_t kill_process(int64_t process_id);
extern HANDLE osp_win_create_job(void);

// Seam counters: negative = disarmed; 0 = fail this call; N > 0 = decrement.
static int ws_fail_malloc = -1;
static int ws_fail_strdup = -1;
static int ws_fail_mutex = -1;
static int ws_fail_pipe = -1;
static int ws_fail_inherit = -1;
static int ws_fail_process = -1;
static int ws_fail_thread = -1;
static int ws_fail_job = -1;
static int ws_fail_assign = -1;
static HANDLE ws_observed_job;
static int ws_capture_child;
static HANDLE ws_observed_child;

static int ws_trip(int *counter) {
  if (*counter < 0) return 0;
  if (*counter == 0) {
    *counter = -1;
    return 1;
  }
  (*counter)--;
  return 0;
}

void *osp_win_seam_malloc(size_t size) {
  if (ws_trip(&ws_fail_malloc)) {
    errno = ENOMEM;
    return NULL;
  }
  return malloc(size);
}

char *osp_win_seam_strdup(const char *s) {
  if (ws_trip(&ws_fail_strdup)) {
    errno = ENOMEM;
    return NULL;
  }
  return strdup(s);
}

int osp_win_seam_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *a) {
  return ws_trip(&ws_fail_mutex) ? ENOMEM : pthread_mutex_init(m, a);
}

BOOL osp_win_seam_create_pipe(PHANDLE rd, PHANDLE wr, LPSECURITY_ATTRIBUTES sa, DWORD sz) {
  if (ws_trip(&ws_fail_pipe)) {
    SetLastError(ERROR_TOO_MANY_OPEN_FILES);
    return FALSE;
  }
  return CreatePipe(rd, wr, sa, sz);
}

BOOL osp_win_seam_set_handle_info(HANDLE h, DWORD mask, DWORD flags) {
  if (ws_trip(&ws_fail_inherit)) {
    SetLastError(ERROR_INVALID_HANDLE);
    return FALSE;
  }
  return SetHandleInformation(h, mask, flags);
}

BOOL osp_win_seam_create_process(LPCSTR app, LPSTR cmd, LPSECURITY_ATTRIBUTES pa,
                                 LPSECURITY_ATTRIBUTES ta, BOOL inherit, DWORD flags, LPVOID env,
                                 LPCSTR dir, LPSTARTUPINFOA si, LPPROCESS_INFORMATION pi) {
  if (ws_trip(&ws_fail_process)) {
    SetLastError(ERROR_NOT_ENOUGH_MEMORY);
    return FALSE;
  }
  BOOL ok = CreateProcessA(app, cmd, pa, ta, inherit, flags, env, dir, si, pi);
  if (ok && ws_capture_child) {
    assert(DuplicateHandle(GetCurrentProcess(), pi->hProcess, GetCurrentProcess(),
                           &ws_observed_child, 0, FALSE, DUPLICATE_SAME_ACCESS) != 0);
  }
  return ok;
}

HANDLE osp_win_seam_create_job(void) {
  if (ws_trip(&ws_fail_job)) {
    SetLastError(ERROR_NOT_ENOUGH_MEMORY);
    return NULL;
  }
  HANDLE job = osp_win_create_job();
  if (job && ws_capture_child) {
    assert(DuplicateHandle(GetCurrentProcess(), job, GetCurrentProcess(), &ws_observed_job, 0,
                           FALSE, DUPLICATE_SAME_ACCESS) != 0);
  }
  return job;
}

BOOL osp_win_seam_assign_job(HANDLE job, HANDLE process) {
  if (ws_trip(&ws_fail_assign)) {
    SetLastError(ERROR_ACCESS_DENIED);
    return FALSE;
  }
  return AssignProcessToJobObject(job, process);
}

int osp_win_seam_thread_start(pthread_t *t, void *(*fn)(void *), void *arg, bool detached) {
  return ws_trip(&ws_fail_thread) ? EAGAIN : osp_thread_start(t, fn, arg, detached);
}

static size_t ws_out_len;
static size_t ws_err_len;
static int64_t ws_exit_code;
static int ws_exit_events;

static void ws_handler(int64_t pid, int64_t event, char *data) {
  (void)pid;
  if (event == 1) ws_out_len += strlen(data);
  if (event == 2) ws_err_len += strlen(data);
  if (event == 3) {
    ws_exit_events++;
    ws_exit_code = atoll(data);
  }
}

static DWORD ws_handle_count(void) {
  DWORD count = 0;
  assert(GetProcessHandleCount(GetCurrentProcess(), &count) != 0);
  return count;
}

static int64_t ws_next_handle(void) {
  int64_t id = spawn_process_with_handler("exit /b 0", ws_handler);
  assert(id > 0 && await_process(id) == 0);
  cleanup_process(id);
  return id + 1;
}

// Verifies one injected failure (`*seam = arm_count`, if `seam != NULL`)
// returns `want_code`, leaks zero Win32 handles, spends `spend_id` handle
// numbers (never a slot), and leaves spawn healthy.
static void ws_check_failure(const char *cmd, int *seam, int arm_count, int64_t want_code,
                             int spend_id) {
  int64_t expected_id = ws_next_handle();
  DWORD before = ws_handle_count();
  if (seam != NULL) *seam = arm_count;
  assert(spawn_process_with_handler(cmd, ws_handler) == want_code);
  assert(ws_handle_count() == before);
  assert(await_process(expected_id) == OSP_NO_STATUS);
  int64_t after = spawn_process_with_handler("exit /b 0", ws_handler);
  assert(after == expected_id + spend_id && await_process(after) == 0);
  cleanup_process(after);
  assert(ws_handle_count() == before);
}

// Win32 drain_pipe must drain every byte (>1023) before emitting PROCESS_EXIT.
static void t_win_drain_pipe_buffered_output(const char *exe) {
  char cmd[1200];
  snprintf(cmd, sizeof cmd, "\"%s\" --capture-helper streams", exe);
  ws_out_len = 0;
  ws_err_len = 0;
  ws_exit_events = 0;
  ws_exit_code = -1;
  int64_t id = spawn_process_with_handler(cmd, ws_handler);
  assert(id > 0 && await_process(id) == 7);
  cleanup_process(id);
  assert(ws_exit_events == 1 && ws_exit_code == 7);
  assert(ws_out_len == 6000 && ws_err_len == strlen("err-line-1\nerr-line-2\n"));
}

// [BUILTIN-PROCESS-FAILURE] -1 arg/length checks, -3 alloc/mutex/strdup, -4 pipes, -6 spawn.
static void t_win_spawn_unwind_arms(void) {
  static char overlong[8300];
  memset(overlong, 'a', sizeof overlong - 1);
  assert(spawn_process_with_handler(NULL, ws_handler) == -1);
  assert(spawn_process_with_handler("exit /b 0", NULL) == -1);
  ws_check_failure(overlong, NULL, -1, -1, 0);
  ws_check_failure("exit /b 0", &ws_fail_malloc, 0, -3, 1);
  ws_check_failure("exit /b 0", &ws_fail_mutex, 0, -3, 1);
  ws_check_failure("exit /b 0", &ws_fail_strdup, 0, -3, 1);
  ws_check_failure("exit /b 0", &ws_fail_pipe, 0, -4, 1);
  ws_check_failure("exit /b 0", &ws_fail_pipe, 1, -4, 1);
  ws_check_failure("exit /b 0", &ws_fail_inherit, 0, -4, 1);
  ws_check_failure("exit /b 0", &ws_fail_inherit, 1, -4, 1);
  ws_check_failure("exit /b 0", &ws_fail_process, 0, -6, 1);
  ws_check_failure("exit /b 0", &ws_fail_job, 0, -6, 1);
  ws_check_failure("exit /b 0", &ws_fail_assign, 0, -6, 1);
}

// Processes still alive in the job the runtime gave its child.
static DWORD ws_job_active(HANDLE job) {
  JOBOBJECT_BASIC_ACCOUNTING_INFORMATION info;
  assert(QueryInformationJobObject(job, JobObjectBasicAccountingInformation, &info,
                                   sizeof info, NULL) != 0);
  return info.ActiveProcesses;
}

// The job a cmd.exe -> cmd.exe -> 30 s sleeper tree runs in, once all three
// are running. Its limits end the tree when the job's last handle closes, so
// a parent killed with TerminateProcess leaves no orphan [BUILTIN-PROCESS-ORPHANS].
static int64_t ws_spawn_sleeper_tree(const char *exe) {
  char cmd[1200];
  snprintf(cmd, sizeof cmd, "cmd /c \"\"%s\" --win-sleep-helper\"", exe);
  ws_exit_events = 0;
  ws_capture_child = 1;
  ws_observed_child = NULL;
  ws_observed_job = NULL;
  int64_t id = spawn_process_with_handler(cmd, ws_handler);
  ws_capture_child = 0;
  assert(id > 0 && ws_observed_job != NULL);
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits;
  assert(QueryInformationJobObject(ws_observed_job, JobObjectExtendedLimitInformation, &limits,
                                   sizeof limits, NULL) != 0);
  assert(limits.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE);
  while (ws_job_active(ws_observed_job) < 3) {
    Sleep(10);
  }
  return id;
}

// [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-STATUS] one kill, or
// [BUILTIN-PROCESS-RELEASE] releasing the running tree, ends all three well
// inside the sleep and reports -9 once. A killed handle stays Success to kill
// again and keeps -9; a released one is dead (-1).
static void t_win_end_the_whole_tree(const char *exe, int release) {
  int64_t id = ws_spawn_sleeper_tree(exe);
  ULONGLONG started = GetTickCount64();
  if (release)
    cleanup_process(id);
  else
    assert(kill_process(id) == 0 && await_process(id) == -9);
  assert(GetTickCount64() - started < 10000);
  assert(ws_job_active(ws_observed_job) == 0);
  assert(ws_exit_events == 1 && ws_exit_code == -9);
  assert(kill_process(id) == (release ? -1 : 0) && await_process(id) == (release ? OSP_NO_STATUS : -9));
  cleanup_process(id);
  assert(kill_process(id) == -1);
  CloseHandle(ws_observed_job);
  CloseHandle(ws_observed_child);
}

// [BUILTIN-PROCESS-KILL] a finished process keeps its own status; unknown
// handles are refused.
static void t_win_kill_after_exit_and_unknown(void) {
  int64_t id = spawn_process_with_handler("exit /b 3", ws_handler);
  assert(id > 0 && await_process(id) == 3);
  assert(kill_process(id) == 0 && await_process(id) == 3);
  cleanup_process(id);
  assert(kill_process(id) == -1);
  assert(kill_process(0) == -1 && kill_process(-3) == -1 && kill_process(999999) == -1);
}

// [BUILTIN-PROCESS-FAILURE] -5 terminates and waits on the live child before returning.
static void t_win_spawn_thread_failure(const char *exe) {
  char cmd[1200];
  snprintf(cmd, sizeof cmd, "\"%s\" --win-sleep-helper", exe);
  int64_t spent = ws_next_handle();
  DWORD before = ws_handle_count();
  ws_capture_child = 1;
  ws_observed_child = NULL;
  ws_observed_job = NULL;
  ws_fail_thread = 0;
  assert(spawn_process_with_handler(cmd, ws_handler) == -5);
  ws_capture_child = 0;
  assert(ws_observed_child != NULL);
  assert(WaitForSingleObject(ws_observed_child, 0) == WAIT_OBJECT_0);
  DWORD code = 0;
  assert(GetExitCodeProcess(ws_observed_child, &code) != 0 && code == 1);
  CloseHandle(ws_observed_child);
  ws_observed_child = NULL;
  // The seam's duplicate of the job is the test's own handle, not a leak.
  assert(ws_observed_job != NULL && CloseHandle(ws_observed_job));
  ws_observed_job = NULL;
  assert(ws_handle_count() == before && await_process(spent) == OSP_NO_STATUS);
}

// [BUILTIN-PROCESS-RECYCLE] 1200 failed spawns never exhaust the 1000-slot table.
static void t_win_spawn_failures_never_exhaust_table(void) {
  DWORD before = ws_handle_count();
  for (int i = 0; i < 1200; i++) {
    ws_fail_pipe = 0;
    assert(spawn_process_with_handler("exit /b 0", ws_handler) == -4);
  }
  assert(ws_handle_count() == before);
  int64_t id = spawn_process_with_handler("exit /b 0", ws_handler);
  assert(id > 0 && await_process(id) == 0);
  cleanup_process(id);
  assert(await_process(id) == OSP_NO_STATUS && ws_handle_count() == before);
}

static void run_win_spawn_failure_tests(const char *exe) {
  t_win_drain_pipe_buffered_output(exe);
  t_win_spawn_unwind_arms();
  t_win_spawn_thread_failure(exe);
  t_win_spawn_failures_never_exhaust_table();
  t_win_end_the_whole_tree(exe, 0);
  t_win_end_the_whole_tree(exe, 1);
  t_win_kill_after_exit_and_unknown();
}
#endif // _WIN32

#endif // OSPREY_WIN_SPAWN_FAILURE_TESTS_H
