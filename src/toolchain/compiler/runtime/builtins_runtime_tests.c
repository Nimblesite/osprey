// Assertion-driven tests for four small builtin runtimes in one binary:
//   ffi_runtime.c    — pointer cells for C out-parameters (Osprey `Ptr`)
//   random_runtime.c — [BUILTIN-RANDOM], [BUILTIN-RANDOM-BELOW], [BUILTIN-INPUT]
//   term_runtime.c   — [BUILTIN-TERM] raw mode, key decoding, ANSI writes;
//                      the real-terminal scenarios are in term_tty_tests.c
//   test_runtime.c   — [TESTING-RUNTIME], [TESTING-TAP], [TESTING-EXIT],
//                      [TESTING-FILTER] TAP state machine
// random_runtime.c's entropy source is in the sibling random_entropy_tests.c,
// which installs interposers this half must not run under.
// Linked by the Makefile's _test_c_runtime. POSIX harness: scenarios that own
// process-global state (TAP counters, stdin, the terminal) each run in a fork
// with stdin fed from a buffer and stdout captured, then compared BYTE-EXACT.
#include <assert.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#include "builtins_tests_shared.h"
#include "test_alloc.h"
#include "test_gcov.h"

void *osprey_ffi_cell(void);
void *osprey_ffi_deref(void *cell);
int64_t osprey_ffi_free(void *cell);
void *osprey_ffi_null(void);
void *osprey_ffi_transient(void);
int64_t osprey_ffi_is_null(void *ptr);
char *osp_input(void);

long g_checks = 0;

#define DRAWS 10000
#define BELOW_N 7
#define OUT_CAP ((size_t)8192)
#define LONG_LINE ((size_t)300) // > the 128-byte initial input buffer

// --- fork harness ------------------------------------------------------------

// Write `input` to the child's stdin pipe and close the parent's ends. The
// read end stays open until the bytes are written: a child that exits without
// reading leaves no other reader, and a write to a readerless pipe raises
// SIGPIPE -- on macOS even for zero bytes -- which killed the whole suite with
// status 141 whenever such a child won the race.
// Write the whole of `bytes` to `fd`; a NULL writes nothing at all.
static void write_bytes(int fd, const char *bytes) {
  if (bytes != NULL) {
    size_t len = strlen(bytes);
    CHECK(write(fd, bytes, len) == (ssize_t)len);
  }
}

static void feed_child_stdin(int in_pipe[2], const char *input) {
  write_bytes(in_pipe[1], input);
  close(in_pipe[0]);
  close(in_pipe[1]);
}

// Run `fn` in a child with stdin fed `input` and stdout captured; assert the
// exit code and (when `want_out` is non-NULL) the exact output bytes.
void run_child_expect(int (*fn)(void), const char *input,
                      const char *want_out, int want_exit) {
  int in_pipe[2];
  int out_pipe[2];
  CHECK(pipe(in_pipe) == 0 && pipe(out_pipe) == 0);
  pid_t pid = fork();
  CHECK(pid >= 0);
  if (pid == 0) {
    dup2(in_pipe[0], STDIN_FILENO);
    dup2(out_pipe[1], STDOUT_FILENO);
    close(in_pipe[0]);
    close(in_pipe[1]);
    close(out_pipe[0]);
    close(out_pipe[1]);
    int code = fn();
    fflush(stdout);
    // `_exit` skips atexit, so without this the child's counters are lost and
    // term_runtime.c and test_runtime.c -- whose every scenario runs HERE --
    // measure 0% against thousands of passing assertions [test_gcov.h].
    OSP_GCOV_DUMP();
    _exit(code);
  }
  close(out_pipe[1]);
  feed_child_stdin(in_pipe, input);
  static char out[OUT_CAP];
  size_t got = 0;
  ssize_t n;
  while ((n = read(out_pipe[0], out + got, OUT_CAP - 1 - got)) > 0) {
    got += (size_t)n;
  }
  out[got] = '\0';
  close(out_pipe[0]);
  int status = 0;
  CHECK(waitpid(pid, &status, 0) == pid);
  CHECK(WIFEXITED(status) && WEXITSTATUS(status) == want_exit);
  if (want_out != NULL) {
    CHECK(strcmp(out, want_out) == 0);
  }
}

// A child that never reads stdin can exit before the parent feeds it. Reaping
// it first makes that order certain, so the feed runs against a pipe whose
// only other reader is gone.
static void t_feed_survives_a_child_that_exited_first(void) {
  int in_pipe[2];
  CHECK(pipe(in_pipe) == 0);
  pid_t pid = fork();
  CHECK(pid >= 0);
  if (pid == 0) {
    close(in_pipe[0]);
    close(in_pipe[1]);
    _exit(0);
  }
  int status = 0;
  CHECK(waitpid(pid, &status, 0) == pid);
  feed_child_stdin(in_pipe, "");
}

// --- ffi_runtime -------------------------------------------------------------

static void t_ffi_cells(void) {
  void *cell = osprey_ffi_cell();
  CHECK(cell != NULL);
  CHECK(osprey_ffi_deref(cell) == NULL); // the cell starts zeroed
  int target = 7;
  void *addr = &target;
  memcpy(cell, &addr, sizeof addr); // what a C out-parameter call does
  CHECK(osprey_ffi_deref(cell) == &target);
  CHECK(osprey_ffi_free(cell) == 0);
  CHECK(osprey_ffi_free(NULL) == 0);
  CHECK(osprey_ffi_deref(NULL) == NULL);
  CHECK(osprey_ffi_null() == NULL);
  CHECK(osprey_ffi_transient() == (void *)(intptr_t)-1);
  CHECK(osprey_ffi_is_null(NULL) == 1);
  CHECK(osprey_ffi_is_null(&target) == 0);
  CHECK(osprey_ffi_is_null(osprey_ffi_transient()) == 0);
}

// --- random_runtime ----------------------------------------------------------

static void t_random_bounds(void) {
  int64_t first = osp_random();
  CHECK(first >= 0); // [BUILTIN-RANDOM] the first draw is in range too
  int all_same = 1;
  for (int i = 0; i < 64; i++) {
    int64_t v = osp_random();
    CHECK(v >= 0); // sign bit is always cleared
    all_same &= (v == first);
  }
  CHECK(!all_same); // 65 identical CSPRNG draws means the entropy source died
}

static void t_random_below(void) {
  CHECK(osp_random_below(0) == -1);
  CHECK(osp_random_below(-5) == -1);
  CHECK(osp_random_below(INT64_MIN) == -1);
  for (int i = 0; i < 100; i++) {
    CHECK(osp_random_below(1) == 0); // one residue class only
  }
  int seen[BELOW_N] = {0};
  for (int i = 0; i < DRAWS; i++) {
    int64_t v = osp_random_below(BELOW_N);
    CHECK(v >= 0 && v < BELOW_N);
    seen[v] = 1;
  }
  for (int r = 0; r < BELOW_N; r++) {
    CHECK(seen[r] == 1); // every residue reachable (10k draws over 7 classes)
  }
  int64_t big = osp_random_below(INT64_MAX);
  CHECK(big >= 0 && big < INT64_MAX);
}

// Reads four calls: a short line, a realloc-grown line, an empty line (`""`),
// then EOF (`NULL` -> `<eof>`).
static int child_input_lines(void) {
  for (int i = 0; i < 4; i++) {
    char *line = osp_input();
    if (line == NULL) {
      printf("[<eof>]");
    } else {
      printf("[%s]", line);
      free(line);
    }
  }
  return 0;
}

static void t_input_lines(void) {
  static char input[LONG_LINE + 16];
  static char want[LONG_LINE + 32];
  memset(want, 0, sizeof want);
  strcpy(input, "alpha\n");
  size_t base = strlen(input);
  memset(input + base, 'z', LONG_LINE);
  input[base + LONG_LINE] = '\n';
  input[base + LONG_LINE + 1] = '\n';
  input[base + LONG_LINE + 2] = '\0';
  strcpy(want, "[alpha][");
  memset(want + strlen(want), 'z', LONG_LINE);
  strcat(want, "][][<eof>]");
  run_child_expect(child_input_lines, input, want, 0);
}

// Long enough that the reader is certainly parked inside `read` before the
// writer speaks: that is the whole point of the delayed-writer cases.
#define INPUT_WRITER_DELAY_US ((useconds_t)400000)

// Point STDIN at `read_fd` (consumed), answering the saved original descriptor.
static int stdin_redirect(int read_fd) {
  int saved = dup(STDIN_FILENO);
  CHECK(saved >= 0);
  CHECK(dup2(read_fd, STDIN_FILENO) >= 0);
  close(read_fd);
  return saved;
}

// Put back the descriptor `stdin_redirect` displaced.
static void stdin_restore(int saved) {
  CHECK(dup2(saved, STDIN_FILENO) >= 0);
  close(saved);
}

// A line of LONG_LINE 'z' bytes ended by a newline: longer than the initial
// input buffer, so reading it takes the realloc growth path.
static const char *long_z_line(void) {
  static char big[LONG_LINE + 2];
  memset(big, 'z', LONG_LINE);
  big[LONG_LINE] = '\n';
  big[LONG_LINE + 1] = '\0';
  return big;
}

// Answer a pipe read end whose writer already delivered `bytes` (NULL for an
// empty feed) and closed, so the descriptor sits at end-of-file once drained.
static int fed_pipe(const char *bytes) {
  int pipe_fds[2];
  CHECK(pipe(pipe_fds) == 0);
  write_bytes(pipe_fds[1], bytes);
  close(pipe_fds[1]);
  return pipe_fds[0];
}

// Read one line through `osp_input` with STDIN redirected to `read_fd`.
static char *input_from_fd(int read_fd) {
  int saved = stdin_redirect(read_fd);
  char *line = osp_input();
  stdin_restore(saved);
  return line;
}

// Read one line through `osp_input` with STDIN redirected IN THIS PROCESS, and
// answer it. Unlike `run_child_expect` this keeps the call in the parent, whose
// gcov counters are actually flushed at exit -- a forked child `_exit`s, so the
// coverage of everything it ran is discarded ([BUILTIN-INPUT] was measured at
// zero for exactly that reason). The write end is closed before the read, so
// the descriptor is at end-of-file the moment `feed` runs out.
static char *input_through_pipe(const char *feed) {
  return input_from_fd(fed_pipe(feed));
}

// Read one line while a FORKED writer stays SILENT for a while and only then
// speaks. Silence is not end-of-file: an open pipe whose producer has not
// spoken yet is connected, and whatever it eventually sends must arrive whole.
// `before` is written immediately (NULL for nothing at all) and `after` once
// the delay has passed (NULL to close in silence instead) [BUILTIN-INPUT].
static char *input_from_delayed_writer(const char *before, const char *after) {
  int pipe_fds[2];
  CHECK(pipe(pipe_fds) == 0);
  pid_t writer = fork();
  CHECK(writer >= 0);
  if (writer == 0) {
    close(pipe_fds[0]);
    int ok = 1;
    if (before != NULL) {
      ok = write(pipe_fds[1], before, strlen(before)) > 0;
    }
    usleep(INPUT_WRITER_DELAY_US);
    if (ok && after != NULL) {
      ok = write(pipe_fds[1], after, strlen(after)) > 0;
    }
    close(pipe_fds[1]);
    _exit(ok ? 0 : 1);
  }
  close(pipe_fds[1]);
  char *line = input_from_fd(pipe_fds[0]);
  int status = 0;
  CHECK(waitpid(writer, &status, 0) == writer);
  CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0);
  return line;
}

// One fed-pipe scenario: `osp_input` must answer `want`, or NULL for EOF.
static void pipe_read_expect(const char *feed, const char *want) {
  char *line = input_through_pipe(feed);
  if (want == NULL) {
    CHECK(line == NULL);
  } else {
    CHECK(line != NULL && strcmp(line, want) == 0);
  }
  free(line);
}

// One delayed-writer scenario: whatever the producer eventually sends must
// arrive whole; a writer that closes in silence answers NULL (EOF -> None).
static void delayed_writer_expect(const char *before, const char *after,
                                  const char *want) {
  char *line = input_from_delayed_writer(before, after);
  if (want == NULL) {
    CHECK(line == NULL);
  } else {
    CHECK(line != NULL && strcmp(line, want) == 0);
  }
  free(line);
}

// [BUILTIN-INPUT] end to end, in-process. Seven descriptor states: a short
// line, a line longer than the initial buffer (the realloc growth path), a
// closed-and-empty descriptor, a line whose only terminator is EOF, and three
// delayed-writer cases -- a late FIRST byte, a mid-line pause, and a writer
// that closes in silence.
//
// The delayed cases are the contract that a wall-clock reader breaks. Treating
// elapsed silence as end-of-file answers NULL for the late first byte and "he"
// for the mid-line pause: a value the program then computes with. Only a real
// end-of-file ends a line.
static void t_input_descriptor_states(void) {
  pipe_read_expect("alpha\n", "alpha");
  // [BUILTIN-INPUT] A newline with nothing before it is an empty line (Some ""), not EOF (None).
  pipe_read_expect("\n", "");

  char *line = input_through_pipe(long_z_line());
  CHECK(line != NULL && strlen(line) == LONG_LINE);
  free(line);

  // EOF with nothing read: NULL so input() produces None, distinct from "".
  pipe_read_expect(NULL, NULL);

  // End-of-file terminates a line just as a newline would.
  pipe_read_expect("no-newline", "no-newline");

  // Only the second line's worth is consumed per call: the reader stops at the
  // newline and leaves the rest of the descriptor alone.
  int saved = stdin_redirect(fed_pipe("one\ntwo\n"));
  char *first = osp_input();
  char *second = osp_input();
  char *third = osp_input();
  stdin_restore(saved);
  CHECK(first != NULL && strcmp(first, "one") == 0);
  CHECK(second != NULL && strcmp(second, "two") == 0);
  CHECK(third == NULL);
  free(first);
  free(second);

  // A producer silent well past any plausible grace, then speaking, is NOT
  // end-of-file: its whole line arrives.
  delayed_writer_expect(NULL, "late\n", "late");

  // The same producer pausing MID-LINE must not truncate it either.
  delayed_writer_expect("he", "llo\n", "hello");

  // A writer that closes in silence IS end-of-file, and answers NULL (None).
  delayed_writer_expect(NULL, NULL, NULL);
}

// [BUILTIN-INPUT]: a read that cannot allocate reports NULL and OWNS NOTHING.
//
// Both arms are real contracts and neither can be reached by asking the kernel
// nicely -- a 128-byte malloc does not fail on demand -- so the allocator is
// interposed and told exactly which call to refuse. What is asserted is not
// that the arm ran but what it left behind: the RETURN VALUE (NULL, never a
// pointer into a buffer that was never grown) and the OWNERSHIP (the live-block
// count back where it started, which is the only way to see that the growth
// failure freed the buffer it was growing). A leak here costs one buffer per
// failed line and shows up in no return value at all.
static void t_input_allocation_failure(void) {
  long live = osp_alloc_live();

  // Arm 1: the initial line buffer. Nothing has been allocated yet, so nothing
  // may be retained.
  int saved = stdin_redirect(fed_pipe("alpha\n"));
  osp_alloc_fail_next();
  char *line = osp_input();
  stdin_restore(saved);
  CHECK(line == NULL);
  CHECK(osp_alloc_live() == live);

  // Arm 2: the growth realloc, reached only by a line longer than the initial
  // buffer. The buffer EXISTS by then, so returning NULL without freeing it is
  // a leak the return value cannot show.
  saved = stdin_redirect(fed_pipe(long_z_line()));
  osp_alloc_fail_after(1); // the initial malloc succeeds; the growth does not
  line = osp_input();
  stdin_restore(saved);
  CHECK(line == NULL);
  CHECK(osp_alloc_live() == live);

  // Disarmed again, the very same read succeeds: the injector under test is
  // the injector, not a permanent change to the allocator.
  osp_alloc_fail_off();
  pipe_read_expect("alpha\n", "alpha");
  CHECK(osp_alloc_live() == live);
}

// An injected refusal is a refusal libc's own callers can read. glibc's thread
// setup allocates a new thread's TLS with this malloc and then asserts
// `errno == ENOMEM` on NULL, so a refusal that leaves errno alone aborts the
// whole binary from inside pthread_create instead of failing that one spawn.
// Each result lands in a volatile slot: GCC deletes a malloc whose result is
// only compared with NULL and folds the comparison to false, so the refusal
// under test would never be asked for.
static void t_injected_refusals_report_enomem(void) {
  void *volatile got;
  errno = 0;
  osp_alloc_fail_next();
  got = malloc(64);
  CHECK(got == NULL && errno == ENOMEM);
  errno = 0;
  osp_alloc_fail_next();
  got = calloc(4, 16);
  CHECK(got == NULL && errno == ENOMEM);
  errno = 0;
  volatile size_t huge = (size_t)-1; // read at run time: an overflow, not a constant
  got = calloc(huge, 16);
  CHECK(got == NULL && errno == ENOMEM);
  void *held = malloc(8);
  errno = 0;
  osp_alloc_fail_next();
  void *grown = realloc(held, 128);
  CHECK(grown == NULL && errno == ENOMEM);
  free(grown == NULL ? held : grown);
  errno = 0;
  osp_alloc_fail_size(48);
  got = malloc(48);
  CHECK(got == NULL && errno == ENOMEM);
  osp_alloc_fail_off();
}

// The bootstrap arena inside test_alloc.h serves the dlsym recursion that
// resolves the real allocator, so an address it hands out that is NOT its own
// corrupts whatever runs next rather than the test that caused it. Draining it
// here is safe and deliberate: the resolver runs once, at the first allocation
// of the process, and never touches the arena again.
static void t_bootstrap_arena_hands_out_only_its_own_bytes(void) {
  // Refused, not rounded into a size that fits: `(size_t)-4 + 7` wraps to 3,
  // and 3 bytes fit any arena.
  CHECK(osp_bootstrap_alloc((size_t)-1) == NULL);
  CHECK(osp_bootstrap_alloc((size_t)-4) == NULL);
  CHECK(osp_bootstrap_alloc((size_t)OSP_BOOTSTRAP_BYTES + 1u) == NULL);

  // Drain it with the request that reserves the least. Every address must be
  // inside the arena and distinct from the one before it.
  const void *previous = NULL;
  long served = 0;
  for (void *at = osp_bootstrap_alloc(0); at != NULL;
       at = osp_bootstrap_alloc(0)) {
    CHECK(osp_from_bootstrap(at));
    CHECK(at != previous);
    previous = at;
    served += 1;
  }
  CHECK(served <= OSP_BOOTSTRAP_BYTES / 8);

  // A spent arena refuses EVERY size, including the one that would reserve
  // nothing and answer one-past-the-end.
  CHECK(osp_bootstrap_alloc(0) == NULL);
  CHECK(osp_bootstrap_alloc(1) == NULL);
  CHECK(osp_bootstrap_alloc(OSP_BOOTSTRAP_BYTES) == NULL);
}

int main(void) {
  t_feed_survives_a_child_that_exited_first();
  t_ffi_cells();
  t_random_bounds();
  t_random_below();
  // Installs the getrandom/fopen interposers; runs before the stdin and TAP
  // scenarios so none of them execute under a replaced entropy source.
  t_entropy_source();
  t_input_lines();
  t_input_descriptor_states();
  t_input_allocation_failure();
  t_injected_refusals_report_enomem();
  // Last: it spends the bootstrap arena, and nothing after it may need one.
  t_bootstrap_arena_hands_out_only_its_own_bytes();
  t_term();
  t_term_tty();
  t_tap();
  printf("[ok] builtins_runtime: %ld assertions\n", g_checks);
  return 0;
}
