// process_spawn_argv.h — spawnArgv: a program from an argv list with no shell,
// in `cwd`, its stdin, stdout and stderr each a pipe to the callback, /dev/null
// or a file, behind a handle that awaitProcess, killProcess and cleanupProcess
// take [BUILTIN-PROCESS-SPAWN-ARGV] (#786). Included once by system_runtime.c
// after process_capture.h, whose argv building and batch refusal it shares.
#ifndef OSPREY_PROCESS_SPAWN_ARGV_H
#define OSPREY_PROCESS_SPAWN_ARGV_H

static const char OP_SPAWN_ARGV[] = "spawnArgv";
static const char STDIO_MODES[] =
    "stdin takes \"null\" or \"<path\"; stdout and stderr take \"pipe\", \"null\" or \">path\"";

// A stdio entry that keeps the default stream (a pipe to the callback).
#define STDIO_KEEP (-1)
// A stdio entry that names no mode its stream accepts.
#define STDIO_BAD (-2)

// The kind of one stdio entry for `stream`, from the mode's words, its lead
// character and whether a path follows it. `mode[1]` is read only past a
// non-NUL lead: "" ends at `mode[0]`.
static int64_t stdio_kind(const char *mode, int stream) {
  bool has_path = mode[0] != '\0' && mode[1] != '\0';
  return osp_stdio_mode_kind(stream, strcmp(mode, "pipe") == 0, strcmp(mode, "null") == 0,
                             mode[0] == '<', mode[0] == '>', has_path);
}

#ifndef _WIN32
// The descriptor one stdio entry opens for stream 0, 1 or 2, STDIO_KEEP, or
// STDIO_BAD; -1 from open() leaves errno set. A file for output is created
// new: an existing one is an Error, never truncated.
static intptr_t stdio_open(const char *mode, int stream) {
  int64_t kind = stdio_kind(mode, stream);
  if (kind == OSP_STDIO_BAD)
    return STDIO_BAD;
  if (kind == OSP_STDIO_KEEP)
    return STDIO_KEEP;
  if (kind == OSP_STDIO_NUL)
    return open("/dev/null", (stream == 0 ? O_RDONLY : O_WRONLY) | O_CLOEXEC);
  if (kind == OSP_STDIO_READ_FILE)
    return open(mode + 1, O_RDONLY | O_CLOEXEC);
  return open(mode + 1, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0666);
}

static void stdio_close(intptr_t stdio[3]) {
  for (int i = 0; i < 3; i++) {
    if (stdio[i] >= 0)
      close((int)stdio[i]);
    stdio[i] = STDIO_KEEP;
  }
}
#else
// The inheritable handle one stdio entry opens for stream 0, 1 or 2,
// STDIO_KEEP, or STDIO_BAD; -1 (INVALID_HANDLE_VALUE) from CreateFileA sets
// errno. A file for output is created new: an existing one is an Error.
static intptr_t stdio_open(const char *mode, int stream) {
  int64_t kind = stdio_kind(mode, stream);
  if (kind == OSP_STDIO_BAD)
    return STDIO_BAD;
  if (kind == OSP_STDIO_KEEP)
    return STDIO_KEEP;
  SECURITY_ATTRIBUTES sa = {sizeof(sa), NULL, TRUE};
  HANDLE h = CreateFileA(kind == OSP_STDIO_NUL ? "NUL" : mode + 1,
                         stream == 0 ? GENERIC_READ : GENERIC_WRITE,
                         FILE_SHARE_READ | FILE_SHARE_WRITE, &sa,
                         kind == OSP_STDIO_WRITE_FILE ? CREATE_NEW : OPEN_EXISTING,
                         FILE_ATTRIBUTE_NORMAL, NULL);
  if (h == INVALID_HANDLE_VALUE)
    errno = capture_win_errno(GetLastError());
  return (intptr_t)h;
}

static void stdio_close(intptr_t stdio[3]) {
  for (int i = 0; i < 3; i++) {
    if (stdio[i] != STDIO_KEEP)
      CloseHandle((HANDLE)stdio[i]);
    stdio[i] = STDIO_KEEP;
  }
}
#endif

// Opens the three entries of `modes` into `stdio`; 0, or -1 with the reason
// recorded and nothing left open.
static int64_t stdio_plan(OspreyList *modes, intptr_t stdio[3]) {
  if (modes == NULL || osprey_list_length(modes) != 3) {
    osp_io_error_text(OP_SPAWN_ARGV, "stdio", "list three modes, for stdin, stdout and stderr");
    return -1;
  }
  for (int i = 0; i < 3; i++) {
    const char *mode = (const char *)(intptr_t)osprey_list_get(modes, i);
    intptr_t opened = stdio_open(mode == NULL ? "" : mode, i);
    if (opened == STDIO_BAD || (opened == -1 && strcmp(mode, "pipe") != 0)) {
      if (opened == STDIO_BAD)
        osp_io_error_text(OP_SPAWN_ARGV, mode == NULL ? "" : mode, STDIO_MODES);
      else
        osp_io_error_set(OP_SPAWN_ARGV, mode + 1, errno);
      stdio_close(stdio);
      return -1;
    }
    stdio[i] = opened;
  }
  return 0;
}

// [BUILTIN-PROCESS-SPAWN-ARGV] Starts `program` (found on PATH) with `args`
// in `cwd` ("" = here) under the plan `modes` describes; its handle, or a
// negative code with the reason recorded. [BUILTIN-PROCESS-ARGV-BATCH] A
// batch script is refused on every host before anything runs.
static int64_t spawn_argv(const char *program, OspreyList *args, const char *cwd,
                          OspreyList *modes, ProcessCallback callback) {
  osp_io_error_clear();
  if (program == NULL || program[0] == '\0' || capture_is_batch(program)) {
    if (program == NULL || program[0] == '\0')
      osp_io_error_set(OP_SPAWN_ARGV, "program", EINVAL);
    else
      osp_io_error_text(OP_SPAWN_ARGV, program, CAPTURE_BATCH_REFUSED);
    return -1;
  }
  ChildPlan plan = {NULL, cwd, {STDIO_KEEP, STDIO_KEEP, STDIO_KEEP}};
  if (stdio_plan(modes, plan.stdio) != 0)
    return -1;
  char **argv = capture_argv(program, args);
  plan.argv = argv;
  int64_t handle = argv ? spawn_process(program, callback, &plan) : -3;
  if (!argv)
    osp_io_error_set(OP_SPAWN_ARGV, program, ENOMEM);
  free(argv);
  stdio_close(plan.stdio);
  return handle;
}

// A raw C function: a named Osprey function lowered to its code pointer.
int64_t spawn_argv_with_handler(const char *program, OspreyList *args, const char *cwd,
                                OspreyList *modes, ProcessEventHandler handler) {
  return spawn_argv(program, args, cwd, modes, (ProcessCallback){handler, NULL});
}

// An Osprey function value, such as a capturing lambda [BUILTIN-PROCESS-CLOSURE].
int64_t spawn_argv_with_closure(const char *program, OspreyList *args, const char *cwd,
                                OspreyList *modes, void *closure) {
  return spawn_argv(program, args, cwd, modes, (ProcessCallback){NULL, closure});
}

#endif // OSPREY_PROCESS_SPAWN_ARGV_H
