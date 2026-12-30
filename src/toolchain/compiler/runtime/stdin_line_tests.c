// `input()` takes one line and leaves every byte behind it where it was, for a
// key read or a child process that comes next, and does not pay one system
// call for each byte of a file or a pipe. Tests [BUILTIN-INPUT-PIECES] (#927).
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include "builtins_tests_shared.h"

char *osp_input(void);

// Fits a pipe whole, so one process can fill it and then read it.
#define TEXT_CAP ((size_t)60000)
#define ROUNDS 60

typedef struct {
  char bytes[TEXT_CAP];
  size_t length;
} Text;

static uint32_t next_random(uint32_t *state) {
  *state = *state * 1664525U + 1013904223U;
  return *state >> 16;
}

// Lengths around the reader's first buffer (128) and its growth, and the short
// lines that real input is made of.
static size_t line_length(uint32_t *state) {
  static const size_t edges[] = {0, 1, 126, 127, 128, 129, 254, 255, 256, 257, 511, 4096};
  uint32_t kind = next_random(state) % 3;
  if (kind == 0) return edges[next_random(state) % (sizeof edges / sizeof edges[0])];
  return next_random(state) % (kind == 1 ? 12 : 900);
}

// Random lines; every other text ends without a newline.
static void write_text(Text *text, uint32_t seed) {
  uint32_t state = seed;
  text->length = 0;
  for (;;) {
    size_t length = line_length(&state);
    if (text->length + length + 1 > TEXT_CAP || next_random(&state) % 200 == 0) break;
    for (size_t i = 0; i < length; i++) {
      text->bytes[text->length++] = (char)('!' + next_random(&state) % 90);
    }
    text->bytes[text->length++] = '\n';
  }
  if (seed % 2 == 0 && text->length > 0) text->length--;
}

static int file_of(const Text *text) {
  FILE *file = tmpfile();
  CHECK(file != NULL);
  CHECK(fwrite(text->bytes, 1, text->length, file) == text->length);
  CHECK(fflush(file) == 0);
  int fd = dup(fileno(file));
  CHECK(fd >= 0 && fclose(file) == 0);
  CHECK(lseek(fd, 0, SEEK_SET) == 0);
  return fd;
}

static int pipe_of(const Text *text) {
  int ends[2];
  CHECK(pipe(ends) == 0);
  CHECK(write(ends[1], text->bytes, text->length) == (ssize_t)text->length);
  CHECK(close(ends[1]) == 0);
  return ends[0];
}

// The bytes of standard input that the next reader would still get.
static size_t bytes_left(int is_pipe, size_t length) {
  if (!is_pipe) return length - (size_t)lseek(STDIN_FILENO, 0, SEEK_CUR);
  int waiting = -1;
  CHECK(ioctl(STDIN_FILENO, FIONREAD, &waiting) == 0);
  return (size_t)waiting;
}

static void take_over_stdin(int fd) {
  CHECK(dup2(fd, STDIN_FILENO) == STDIN_FILENO);
  CHECK(close(fd) == 0);
}

// Every line of `text`, each checked against the text itself together with
// what is left behind it.
static void check_lines(const Text *text, int is_pipe) {
  size_t at = 0;
  while (at < text->length) {
    const char *start = text->bytes + at;
    const char *end = memchr(start, '\n', text->length - at);
    size_t length = end ? (size_t)(end - start) : text->length - at;
    char *line = osp_input();
    CHECK(line != NULL);
    CHECK(strlen(line) == length && memcmp(line, start, length) == 0);
    free(line);
    at += length + (end ? 1 : 0);
    CHECK(bytes_left(is_pipe, text->length) == text->length - at);
  }
  CHECK(osp_input() == NULL);
  CHECK(osp_input() == NULL);
}

#define READERS 4
#define SHARED_LINES 3000
#define SHARED_WIDTH 12

// How often each line was read, and in the last place how often one was read that no line is.
static atomic_int times_read[SHARED_LINES + 1];

static void *take_lines(void *unused) {
  (void)unused;
  for (char *line = osp_input(); line != NULL; line = osp_input()) {
    char *rest = NULL;
    long number = strtol(line, &rest, 10);
    bool whole = rest == line + 5 && strcmp(rest, "-shared") == 0 && number >= 0 && number < SHARED_LINES;
    atomic_fetch_add(&times_read[whole ? number : SHARED_LINES], 1);
    free(line);
  }
  return NULL;
}

// Fibers are threads: each line goes to one of them, whole, and none is lost [BUILTIN-INPUT-SHARED].
static void t_readers_at_once_take_whole_lines(void) {
  static Text text;
  char row[32];
  text.length = 0;
  for (int i = 0; i < SHARED_LINES; i++) {
    CHECK(snprintf(row, sizeof row, "%05d-shared\n", i) == SHARED_WIDTH + 1);
    memcpy(text.bytes + text.length, row, SHARED_WIDTH + 1);
    text.length += SHARED_WIDTH + 1;
  }
  for (int is_pipe = 0; is_pipe < 2; is_pipe++) {
    pthread_t readers[READERS];
    for (int i = 0; i <= SHARED_LINES; i++) atomic_store(&times_read[i], 0);
    take_over_stdin(is_pipe ? pipe_of(&text) : file_of(&text));
    for (int i = 0; i < READERS; i++) CHECK(pthread_create(&readers[i], NULL, take_lines, NULL) == 0);
    for (int i = 0; i < READERS; i++) CHECK(pthread_join(readers[i], NULL) == 0);
    for (int i = 0; i < SHARED_LINES; i++) CHECK(atomic_load(&times_read[i]) == 1);
    CHECK(atomic_load(&times_read[SHARED_LINES]) == 0);
  }
}

#ifdef __linux__
// The read system calls this process has made.
static long reads_so_far(void) {
  FILE *counters = fopen("/proc/self/io", "r");
  long reads = -1;
  char row[128];
  while (counters != NULL && fgets(row, sizeof row, counters) != NULL) {
    if (strncmp(row, "syscr:", 6) == 0) reads = strtol(row + 6, NULL, 10);
  }
  if (counters != NULL) (void)fclose(counters);
  return reads;
}

// 600 lines of 99 characters: a few reads for each line of a file, and the
// first 4 bytes and a few pieces for a pipe, where byte by byte made 100.
static void t_reads_are_counted_by_line_not_by_byte(void) {
  static Text text;
  memset(text.bytes, 'x', TEXT_CAP);
  text.length = TEXT_CAP;
  for (size_t i = 99; i < TEXT_CAP; i += 100) text.bytes[i] = '\n';
  for (int is_pipe = 0; is_pipe < 2; is_pipe++) {
    take_over_stdin(is_pipe ? pipe_of(&text) : file_of(&text));
    long before = reads_so_far();
    long lines = 0;
    for (char *line = osp_input(); line != NULL; line = osp_input()) {
      free(line);
      lines++;
    }
    long reads = reads_so_far() - before;
    CHECK(lines == 600);
    CHECK(before >= 0 && reads > 0 && reads < (is_pipe ? 12 : 5) * lines);
  }
}
#endif

void t_stdin_lines(void) {
  static Text text;
  int saved = dup(STDIN_FILENO);
  for (uint32_t seed = 1; seed <= ROUNDS; seed++) {
    write_text(&text, seed);
    take_over_stdin(file_of(&text));
    check_lines(&text, 0);
    take_over_stdin(pipe_of(&text));
    check_lines(&text, 1);
  }
  t_readers_at_once_take_whole_lines();
#ifdef __linux__
  t_reads_are_counted_by_line_not_by_byte();
#endif
  CHECK(saved < 0 || dup2(saved, STDIN_FILENO) == STDIN_FILENO);
  if (saved >= 0) (void)close(saved);
}
