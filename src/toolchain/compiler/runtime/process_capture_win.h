// process_capture_win.h — runArgv's Win32 half [BUILTIN-PROCESS-ARGV]:
// CreateProcessW with CommandLineToArgvW quoting and no shell. Included once
// by process_capture.h.
#ifndef OSPREY_PROCESS_CAPTURE_WIN_H
#define OSPREY_PROCESS_CAPTURE_WIN_H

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
  BOOL ok = CreateProcessW(NULL, wcmd, NULL, NULL, TRUE, CREATE_NO_WINDOW | CREATE_SUSPENDED, NULL,
                           wcwd, &si, pi);
  int failure = ok ? 0 : capture_win_errno(GetLastError());
  if (si.hStdInput != INVALID_HANDLE_VALUE) CloseHandle(si.hStdInput);
  free(wcmd);
  free(wcwd);
  return failure;
}

// Reads both pipes on helper threads while waiting for the program, then ends
// its job, so a descendant still holding the pipes cannot keep the run open
// (#786) [BUILTIN-PROCESS-ARGV]; then the status. A pipe no thread could take
// is read here to end of file first, as before.
static int capture_collect(HANDLE process, HANDLE job, HANDLE out, HANDLE err, CaptureBuffer *o,
                           CaptureBuffer *e, int64_t *status) {
  CaptureReader readers[2] = {{out, o}, {err, e}};
  pthread_t threads[2];
  bool threaded[2];
  for (int i = 0; i < 2; i++)
    threaded[i] = pthread_create(&threads[i], NULL, capture_read_pipe, &readers[i]) == 0;
  for (int i = 0; i < 2; i++) {
    if (!threaded[i])
      (void)capture_read_pipe(&readers[i]);
  }
  WaitForSingleObject(process, INFINITE);
  (void)TerminateJobObject(job, 1);
  for (int i = 0; i < 2; i++) {
    if (threaded[i])
      pthread_join(threads[i], NULL);
  }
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

// The suspended program joins a kill-on-close job before it runs, so nothing
// it starts outlives this process or, once the job closes, the run
// [BUILTIN-PROCESS-ORPHANS]. 0, or the errno after the program is ended.
static int capture_adopt(HANDLE job, PROCESS_INFORMATION *pi) {
  if (AssignProcessToJobObject(job, pi->hProcess)) {
    ResumeThread(pi->hThread);
    CloseHandle(pi->hThread);
    return 0;
  }
  int failure = capture_win_errno(GetLastError());
  (void)TerminateProcess(pi->hProcess, 1);
  WaitForSingleObject(pi->hProcess, INFINITE);
  capture_close4(pi->hProcess, pi->hThread, NULL, NULL);
  return failure;
}

static int capture_run(char *const argv[], const char *cwd, CaptureBuffer *out, CaptureBuffer *err,
                       int64_t *status, int64_t *signal) {
  *signal = 0;
  char *cmdline = capture_line(argv);
  HANDLE o[2], e[2];
  int failure = cmdline == NULL ? E2BIG : capture_pipes(o, e);
  if (failure != 0) {
    free(cmdline);
    return failure;
  }
  HANDLE job = osp_win_create_job();
  PROCESS_INFORMATION pi;
  failure = job ? capture_spawn(cmdline, cwd, o[1], e[1], &pi) : capture_win_errno(GetLastError());
  free(cmdline);
  capture_close4(o[1], e[1], NULL, NULL);
  failure = failure ? failure : capture_adopt(job, &pi);
  bool spawned = failure == 0;
  if (spawned)
    failure = capture_collect(pi.hProcess, job, o[0], e[0], out, err, status);
  // Closing the job ends anything the program left running.
  capture_close4(o[0], e[0], spawned ? pi.hProcess : NULL, job);
  return failure;
}

#endif // OSPREY_PROCESS_CAPTURE_WIN_H
