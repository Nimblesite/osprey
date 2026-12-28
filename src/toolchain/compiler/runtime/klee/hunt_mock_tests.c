// Native unit tests for the mock C library [SYMEX-MOCK-STREAM]
// [SYMEX-MOCK-STATELESS] [SYMEX-MOCK-UNSUPPORTED]. The doubles are compiled
// against their own headers and linked here beside the host libc; this file
// is compiled against the host headers and reports through `dprintf`, a
// host function the mock does not define (its own `write` goes to the sink).
// A shim stands in for KLEE: symbolic
// bytes come from a queue the test fills, so each test is one concrete path.
//
// The runtime units under test (`osp_input`, `readFile`) are linked too, so
// the suite proves the runtime reaches the double, not only that the double
// works [SYMEX-MOCK-CLOSED].
#include "hunt_mock_tests.h"

#include <math.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define OSP_SYMBOLIC 1
#include "../string_parse_int.h"
#undef OSP_SYMBOLIC

int64_t hunt_parse_int(const char *text, int64_t *out) {
  return osp_parse_int_cstr(text, out);
}


// ---- host-side reporting -------------------------------------------------

int dprintf(int fd, const char *format, ...);

static int failures;
static int checks;

static void say(const char *text) { (void)dprintf(2, "%s", text); }

void hunt_check(int condition, const char *what) {
  checks++;
  if (!condition) {
    failures++;
    say("FAIL: ");
    say(what);
    say("\n");
  }
}

// ---- KLEE shim --------------------------------------------------------------

enum { RANGE_MAX = 64 };

static unsigned char queue[OSP_HUNT_STREAM_MAX];
static size_t queue_head;
static size_t queue_tail;
static int range_values[RANGE_MAX];
static size_t range_head;
static size_t range_tail;
static char range_names[RANGE_MAX][OSP_HUNT_NAME_MAX];
static size_t range_calls;
static char last_symbolic[OSP_HUNT_NAME_MAX];
static char last_error[OSP_HUNT_NAME_MAX];
static jmp_buf on_error;

void hunt_queue_bytes(const char *bytes, size_t count) {
  size_t room = sizeof(queue) - queue_tail;
  size_t taken = count < room ? count : room;
  memcpy(queue + queue_tail, bytes, taken);
  queue_tail += taken;
}

void hunt_queue_range(int value) {
  if (range_tail < RANGE_MAX) {
    range_values[range_tail++] = value;
  }
}

const char *hunt_range_name(size_t at) { return at < range_calls && at < RANGE_MAX ? range_names[at] : ""; }

size_t hunt_range_count(void) { return range_calls; }

const char *hunt_last_symbolic(void) { return last_symbolic; }

static void concrete_line_end(void *address) {
  long end = 0;
  while (end < osp_hunt_stdin->len && osp_hunt_stdin->data[end] != '\n') end++;
  memcpy(address, &end, sizeof(end));
}

void klee_make_symbolic(void *address, size_t count, const char *name) {
  // Derived metadata uses the concrete oracle rather than consuming an input draw.
  if (strncmp(name, "stdin.line.", sizeof("stdin.line.") - 1) == 0) {
    hunt_check(count == sizeof(long), "line-end metadata has the target long width");
    if (count == sizeof(long)) concrete_line_end(address);
    return;
  }
  strncpy(last_symbolic, name, sizeof(last_symbolic) - 1);
  // The runtime constrains this metadata to its initialized version, not queued input.
  if (strcmp(name, OSP_HUNT_FILE_PROTOCOL_NAME) == 0) return;
  for (size_t i = 0; i < count; i++) {
    ((unsigned char *)address)[i] = queue_head < queue_tail ? queue[queue_head++] : 0;
  }
}

int klee_range(int begin, int end, const char *name) {
  if (range_calls < RANGE_MAX) {
    strncpy(range_names[range_calls], name, OSP_HUNT_NAME_MAX - 1);
  }
  range_calls++;
  int value = range_head < range_tail ? range_values[range_head++] : begin;
  return value < begin ? begin : value >= end ? end - 1 : value;
}

void klee_assume(uintptr_t condition) { (void)condition; }

void klee_report_error(const char *file, int line, const char *message, const char *suffix) {
  (void)file;
  (void)line;
  (void)suffix;
  strncpy(last_error, message, sizeof(last_error) - 1);
  longjmp(on_error, 1);
}

void __assert_fail(const char *expression, const char *file, unsigned line, const char *function) {
  (void)expression;
  (void)file;
  (void)line;
  (void)function;
  longjmp(on_error, 2);
}

static size_t object_size;
void hunt_set_object_size(size_t size) { object_size = size; }
size_t klee_get_obj_size(const void *object) {
  (void)object;
  return object_size;
}

void hunt_reset(void) {
  queue_head = queue_tail = 0;
  range_head = range_tail = 0;
  range_calls = 0;
  memset(range_names, 0, sizeof(range_names));
  last_symbolic[0] = '\0';
  last_error[0] = '\0';
  osp_hunt_reset();
  object_size = 0;
}

// The runtime units that must reach the doubles.

// ---- captured output -------------------------------------------------------

static char captured[4096];
static size_t captured_length;

static void capture(const char *data, size_t count) {
  if (captured_length + count < sizeof(captured)) {
    memcpy(captured + captured_length, data, count);
    captured_length += count;
    captured[captured_length] = '\0';
  }
}

void hunt_capture_start(void) {
  captured_length = 0;
  captured[0] = '\0';
  osp_hunt_sink = capture;
}

const char *hunt_captured(void) { return captured; }

// ---- tests -----------------------------------------------------------------

static void stdin_stream_feeds_the_runtime_line_reader(void) {
  hunt_reset();
  osp_hunt_input_bytes = 16;
  hunt_queue_bytes("hello\nrest", 10);
  hunt_queue_range(10);
  char *line = osp_input();
  hunt_check(line != NULL && strcmp(line, "hello") == 0, "osp_input returns the first line");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_READ] == 6, "osp_input read one byte per call through the double");
  hunt_check(strcmp(hunt_last_symbolic(), "stdin") == 0, "the stdin bytes are the symbolic object named stdin");
  char *second = osp_input();
  hunt_check(second != NULL && strcmp(second, "rest") == 0, "the cursor continues after the newline");
  hunt_check(getchar() == -1, "end of the symbolic length is EOF");
}

static void stdin_stream_honours_a_short_symbolic_length(void) {
  hunt_reset();
  osp_hunt_input_bytes = 8;
  hunt_queue_bytes("abcdefgh", 8);
  hunt_queue_range(3);
  char *line = osp_input();
  hunt_check(line != NULL && strcmp(line, "abc") == 0, "stdin.len cuts the stream short");
}

static void read_file_opens_a_symbolic_stream_named_by_path(void) {
  hunt_reset();
  osp_hunt_input_bytes = 8;
  hunt_queue_range(1);
  hunt_queue_bytes("payload!", 8);
  hunt_queue_range(7);
  char path[] = "data.txt";
  char *text = read_file(path);
  hunt_check(text != NULL && strcmp(text, "payload") == 0, "readFile returns the symbolic bytes up to the length");
  hunt_check(strcmp(hunt_last_symbolic(), "file.data:data.txt") == 0, "the file bytes are named by their path");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_FOPEN] == 1 && osp_hunt_calls[OSP_HUNT_CALL_FREAD] >= 1, "readFile went through fopen and fread");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_FCLOSE] == 1, "readFile closed the stream");
}

static void fopen_explores_the_failure_branch(void) {
  hunt_reset();
  hunt_queue_range(0);
  FILE_ *stream = fopen("missing.txt", "r");
  hunt_check(stream == NULL, "a zero on <path>.ok is an open failure");
  hunt_check(osp_hunt_errno == 2, "the failure sets ENOENT");
}

static void fseek_and_fgets_walk_the_stream(void) {
  hunt_reset();
  osp_hunt_input_bytes = 12;
  hunt_queue_range(1);
  hunt_queue_bytes("one\ntwo\n3333", 12);
  hunt_queue_range(12);
  FILE_ *stream = fopen("lines", "r");
  char line[8];
  hunt_check(fgets(line, sizeof(line), stream) != NULL && strcmp(line, "one\n") == 0, "fgets stops at the newline");
  hunt_check(fseeko(stream, 0, 2) == 0 && ftello(stream) == 12, "SEEK_END lands on the symbolic length");
  hunt_check(fseeko(stream, 4, 0) == 0 && fgets(line, sizeof(line), stream) != NULL && strcmp(line, "two\n") == 0, "SEEK_SET then fgets reads the second line");
  hunt_check(fseeko(stream, 99, 0) == -1, "seeking past the length fails");
  fclose(stream);
}

static void written_bytes_reach_the_sink(void) {
  hunt_reset();
  hunt_capture_start();
  printf("n=%d s=%s c=%c", 42, "ok", 'x');
  puts("!");
  fprintf(osp_hunt_stdout, "%5.2f|%-4d|%03d|%x|%lld", 3.14159, 7, 5, 255, -9000000000LL);
  hunt_check(strcmp(captured, "n=42 s=ok c=x!\n 3.14|7   |005|ff|-9000000000") == 0, captured);
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_PRINTF] == 3, "each print went through the double");
}

static void snprintf_formats_like_the_host(void) {
  char out[64];
  hunt_check(snprintf(out, sizeof(out), "%.16e", 1234.5) == 22 && strcmp(out, "1.2345000000000000e+03") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%.17g", 0.1) == 19 && strcmp(out, "0.10000000000000001") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%g", 100000.0) == 6 && strcmp(out, "100000") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%g", 1000000.0) == 5 && strcmp(out, "1e+06") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%g", 0.0001) == 6 && strcmp(out, "0.0001") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%.3f", -2.0005) == 6 && strcmp(out, "-2.001") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%s", "truncated") == 9 && snprintf(out, 4, "%s", "truncated") == 9 && strcmp(out, "tru") == 0, "snprintf reports the full length and clips");
  hunt_check(snprintf(out, sizeof(out), "%zu %ld %u %%", (size_t)5, -3L, 9u) == 8 && strcmp(out, "5 -3 9 %") == 0, out);
  hunt_check(snprintf(out, sizeof(out), "%f", 1.0 / 0.0) == 3 && strcmp(out, "inf") == 0, out);
}

static void string_and_number_doubles_match_libc(void) {
  char *end;
  hunt_check(strtod("  -12.5e2xyz", &end) == -1250.0 && strcmp(end, "xyz") == 0, "strtod parses sign, fraction and exponent");
  hunt_check(strtod("nope", &end) == 0.0 && strcmp(end, "nope") == 0, "strtod leaves end on no digits");
  hunt_check(strcmp(strstr("haystack", "st"), "stack") == 0 && strstr("hay", "z") == NULL, "strstr finds and misses");
  hunt_check(strcspn("key=value", "=") == 3, "strcspn counts to the first reject");
  hunt_check(getenv("HOME") == NULL && osp_hunt_calls[OSP_HUNT_CALL_GETENV] == 1, "the environment is empty");
}

static int by_value(const void *a, const void *b) { return *(const int *)a - *(const int *)b; }

static void qsort_sorts(void) {
  int values[] = {5, -1, 3, 3, 0, 9};
  qsort(values, 6, sizeof(int), by_value);
  int sorted = values[0] == -1 && values[1] == 0 && values[2] == 3 && values[3] == 3 && values[4] == 5 && values[5] == 9;
  hunt_check(sorted && osp_hunt_calls[OSP_HUNT_CALL_QSORT] == 1, "qsort orders the elements");
}

static void entropy_is_a_named_symbolic_object(void) {
  hunt_reset();
  hunt_queue_bytes("\x01\x02\x03\x04", 4);
  unsigned char bytes[4];
  arc4random_buf(bytes, 4);
  hunt_check(bytes[0] == 1 && bytes[3] == 4, "entropy comes from the symbolic draw");
  hunt_check(strncmp(hunt_last_symbolic(), "entropy.", 8) == 0, last_symbolic);
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_ENTROPY] == 1, "the entropy double counted the draw");
}

static int close_to(double a, double b) { return a - b < 1e-9 && b - a < 1e-9; }

static void float_math_matches_gpu_operands(void) {
  hunt_check(fabsf(-0.0f) == 0.0f && !signbit(fabsf(-0.0f)) && fabsf(-INFINITY) == INFINITY, "fabsf signed zero and infinity");
  hunt_check(sqrtf(2.0f) == 0x1.6a09e6p0f && sqrtf(0x1p-148f) == 0x1p-74f, "sqrtf binary32 and subnormal");
  hunt_check(signbit(sqrtf(-0.0f)) && isnan(sqrtf(-1.0f)), "sqrtf signed zero and domain");
  hunt_check(logf(2.0f) == 0x1.62e43p-1f && logf(0.0f) == -INFINITY && isnan(logf(-1.0f)), "logf value and domain");
  hunt_check(fmodf(-7.5f, 2.0f) == -1.5f && fmodf(0x1p120f, 3.0f) == 1.0f, "fmodf sign and large quotient");
  hunt_check(fmodf(-4.0f, 2.0f) == 0.0f && signbit(fmodf(-4.0f, 2.0f)), "fmodf signed exact zero");
  hunt_check(fmodf(2.0f, INFINITY) == 2.0f && isnan(fmodf(INFINITY, 2.0f)) && isnan(fmodf(2.0f, 0.0f)), "fmodf infinities and zero divisor");
}

static void math_doubles_are_accurate(void) {
  hunt_check(close_to(sqrt(2.0), 1.4142135623730951), "sqrt");
  hunt_check(close_to(exp(1.0), 2.718281828459045), "exp");
  hunt_check(expf(0.0f) == 1.0f && expf(-0.0f) == 1.0f, "expf signed zero");
  hunt_check(expf(1.0f) == 2.7182817f && expf(-1.0f) == 0.36787945f, "expf rounds to binary32");
  hunt_check(expf(-103.0f) == 0x1p-149f && expf(-104.0f) == 0.0f, "expf subnormal and underflow");
  hunt_check(expf(89.0f) == INFINITY && expf(INFINITY) == INFINITY, "expf overflow and positive infinity");
  hunt_check(expf(-INFINITY) == 0.0f && isnan(expf(NAN)), "expf negative infinity and nan");
  hunt_check(exp2(0.0) == 1.0 && exp2(15.0) == 32768.0 && exp2(-10.0) == 0.0009765625, "exp2 exact integer powers");
  hunt_check(close_to(exp2(0.5), 1.4142135623730951), "exp2 fractional");
  hunt_check(exp2(1025.0) == INFINITY && exp2(INFINITY) == INFINITY, "exp2 overflow and positive infinity");
  hunt_check(exp2(-1076.0) == 0.0 && exp2(-INFINITY) == 0.0 && isnan(exp2(NAN)), "exp2 underflow and nan");
  hunt_check(exp2f(0.0f) == 1.0f && exp2f(10.0f) == 1024.0f && isnan(exp2f(NAN)), "exp2f basic and nan");
  hunt_check(close_to(log(10.0), 2.302585092994046), "log");
  hunt_check(close_to(tanh(0.5), 0.46211715726000974), "tanh");
  hunt_check(close_to(pow(2.0, 10.0), 1024.0) && close_to(pow(2.0, 0.5), 1.4142135623730951), "pow");
  hunt_check(floor(-1.5) == -2.0 && close_to(fmod(7.5, 2.0), 1.5), "floor and fmod");
  hunt_check(sqrt(-1.0) != sqrt(-1.0), "sqrt of a negative is nan");
}

static void power_special_cases_match_libm(void) {
  const double cases[][3] = {
      {-1, 0x1p53, 1}, {-1, -0x1p53, 1}, {-1, 0x1p53 - 1, -1}, {-1, 0x1p63, 1},
      {-2, 0x1p53, INFINITY}, {-0.5, 0x1p53, 0}, {-2, -0x1p53, 0}, {-0.5, -0x1p53, INFINITY},
      {-INFINITY, 0.5, INFINITY}, {-INFINITY, -0.5, 0}, {-INFINITY, 3, -INFINITY}, {-INFINITY, -3, -0.0},
      {-INFINITY, INFINITY, INFINITY}, {-INFINITY, -INFINITY, 0}, {-0.0, 0.5, 0}, {-0.0, -0.5, INFINITY},
      {-0.0, 3, -0.0}, {-0.0, -3, -INFINITY}, {0, 0, 1}, {NAN, 0, 1}, {1, NAN, 1}, {-1, NAN, NAN},
      {NAN, 2, NAN}, {-2, 0.5, NAN}, {-1, INFINITY, 1}, {-1, -INFINITY, 1}, {0.5, INFINITY, 0},
      {2, -INFINITY, 0}, {2, -1074, 0x1p-1074}, {2, -1024, 0x1p-1024},
  };
  for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
    double got = pow(cases[i][0], cases[i][1]), want = cases[i][2];
    int same = isnan(want) ? isnan(got) : got == want && !!signbit(got) == !!signbit(want);
    char description[96];
    (void)snprintf(description, sizeof(description), "pow special case %zu", i);
    hunt_check(same, description);
  }
}

static void unsupported_calls_stop_the_path(void) {
  hunt_reset();
  if (setjmp(on_error) == 0) {
    (void)fork();
    hunt_check(0, "fork must not return");
  }
  hunt_check(strcmp(last_error, "unmodelled: fork") == 0, last_error);
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_UNSUPPORTED] == 1, "the stub counted the call");
}

long lseek(int fd, long offset, int whence);
long tee(int from, int to, size_t count, unsigned int flags);
int fstat(int fd, void *out);

// Reading a line asks what standard input is. The symbolic one is neither a
// file nor a pipe, so the calls that serve those must stay out of reach.
static void symbolic_input_has_no_descriptor_behind_it(void) {
  hunt_reset();
  hunt_check(fstat(0, NULL) == -1, "fstat knows nothing about symbolic input");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_UNSUPPORTED] == 0, "fstat answers rather than stopping the path");
  hunt_queue_range(0);
  char *line = osp_input();
  hunt_check(line == NULL && osp_hunt_calls[OSP_HUNT_CALL_READ] == 1, "a line is read with read alone");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_UNSUPPORTED] == 0, "reading a line neither seeks nor copies");
  if (setjmp(on_error) == 0) {
    (void)lseek(0, 0, 0);
    hunt_check(0, "lseek must not return");
  }
  hunt_check(strcmp(last_error, "unmodelled: lseek") == 0, last_error);
  if (setjmp(on_error) == 0) {
    (void)tee(0, 1, 1, 0U);
    hunt_check(0, "tee must not return");
  }
  hunt_check(strcmp(last_error, "unmodelled: tee") == 0, last_error);
}

// The doubles one thread needs to run the fiber runtime [SYMEX-MOCK-THREADS].
int pthread_cond_init(int *condition, const void *attributes);
int pthread_cond_destroy(int *condition);
int pthread_cond_signal(int *condition);
int pthread_cond_broadcast(int *condition);
int pthread_cond_wait(int *condition, int *mutex);
int pthread_cond_timedwait(int *condition, int *mutex, const void *deadline);
int pthread_mutex_lock(int *mutex);
int pthread_mutex_trylock(int *mutex);
int pthread_mutex_unlock(int *mutex);
int sched_yield(void);
int nanosleep(const void *span, void *left);

// A condition can be signalled, but nobody else exists to signal it: a bounded
// wait times out with the lock still held, and an unbounded one stops the path.
static void one_thread_waits_time_out_or_stop(void) {
  enum { MOCK_ETIMEDOUT = 110, MOCK_EBUSY = 16 };
  int condition = 7, mutex = 0;
  long deadline[2] = {1, 0};
  hunt_reset();
  hunt_check(pthread_cond_init(&condition, NULL) == 0 && condition == 0, "cond init");
  hunt_check(pthread_cond_signal(&condition) == 0 && pthread_cond_broadcast(&condition) == 0, "signals wake nobody");
  hunt_check(pthread_mutex_trylock(&mutex) == 0 && mutex == 1, "a free lock is tried and taken");
  hunt_check(pthread_mutex_trylock(&mutex) == MOCK_EBUSY && mutex == 1, "a held lock is busy and stays held once");
  hunt_check(pthread_mutex_unlock(&mutex) == 0 && mutex == 0, "the tried lock is balanced");
  hunt_check(pthread_mutex_lock(&mutex) == 0 && mutex == 1, "the lock is taken");
  hunt_check(pthread_cond_timedwait(&condition, &mutex, deadline) == MOCK_ETIMEDOUT && mutex == 1, "a bounded wait times out holding the lock");
  hunt_check(pthread_mutex_unlock(&mutex) == 0 && mutex == 0, "the lock is balanced");
  hunt_check(sched_yield() == 0 && nanosleep(deadline, NULL) == 0, "yield and sleep return at once");
  hunt_check(pthread_cond_destroy(&condition) == 0, "cond destroy");
  hunt_check(osp_hunt_calls[OSP_HUNT_CALL_UNSUPPORTED] == 0, "none of those is unmodelled");
  if (setjmp(on_error) == 0) {
    (void)pthread_cond_wait(&condition, &mutex);
    hunt_check(0, "an unbounded wait must not return");
  }
  hunt_check(strcmp(last_error, "unmodelled: pthread_cond_wait") == 0, last_error);
}

static void check_initial_int(const char *bytes, size_t length) {
  hunt_reset();
  osp_hunt_input_bytes = (long)length;
  hunt_queue_bytes(bytes, length);
  hunt_queue_range((int)length);
  char *line = osp_input();
  if (length == 0) {
    hunt_check(line == NULL, "empty EOF stdin returns NULL (None)");
    return;
  }
  hunt_check(line != NULL, "non-empty stdin allocates its initial line");
  if (line == NULL) {
    return;
  }
  size_t line_len = 0;
  while (line_len < length && bytes[line_len] != '\n') line_len++;
  char *ordinary = malloc(line_len + 1);
  memcpy(ordinary, line, line_len);
  ordinary[line_len] = '\0';
  int64_t want = 0, got = 0;
  int expected = osp_parse_int_cstr(ordinary, &want);
  int actual = (int)osp_parse_int_cstr(line, &got);
  hunt_check(actual == expected && (expected != 0 || want == got), "initial input parse matches generic strict parsing");
  free(ordinary);
  free(line);
}

static void initial_input_parsing_matches_every_strict_boundary(void) {
  static const char *cases[] = {"0", "-0", "+42", "00000000000000000000000042", "9223372036854775807", "-9223372036854775808", "", "\n", "+", "-", " 1", "1 ", "12x", "9223372036854775808", "-9223372036854775809", "9999999999999999999999999"};
  for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) check_initial_int(cases[i], strlen(cases[i]));
  check_initial_int("1\0x", 3);
}

int main(void) {
  initial_input_parsing_matches_every_strict_boundary();
  stdin_stream_feeds_the_runtime_line_reader();
  stdin_stream_honours_a_short_symbolic_length();
  read_file_opens_a_symbolic_stream_named_by_path();
  fopen_explores_the_failure_branch();
  fseek_and_fgets_walk_the_stream();
  written_bytes_reach_the_sink();
  snprintf_formats_like_the_host();
  string_and_number_doubles_match_libc();
  qsort_sorts();
  entropy_is_a_named_symbolic_object();
  math_doubles_are_accurate();
  float_math_matches_gpu_operands();
  power_special_cases_match_libm();
  unsupported_calls_stop_the_path();
  symbolic_input_has_no_descriptor_behind_it();
  one_thread_waits_time_out_or_stop();
  hunt_mock_format_tests();
  hunt_mock_stream_tests();
  hunt_mock_parse_tests();
  char summary[64];
  int length = snprintf(summary, sizeof(summary), "hunt_mock_tests: %d checks, %d failures\n", checks, failures);
  (void)length;
  say(summary);
  return failures == 0 ? 0 : 1;
}
