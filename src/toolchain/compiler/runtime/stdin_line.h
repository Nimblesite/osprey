// Bytes of standard input up to the end of a line, and never one past it.
//
// A program may read a line here, a key in `term_runtime.c`, and hand the rest
// of its input to a child process, which inherits the descriptor. So nothing
// may be read ahead and kept: a buffer would strand the bytes behind the line.
// Reading one byte per system call keeps that promise and costs one call for
// every byte. A file can give back what it was read too far, and Linux can copy
// what waits in a pipe without taking it, so both are read in pieces that stop
// at the newline. Implements [BUILTIN-INPUT-PIECES].
#ifndef OSP_STDIN_LINE_H
#define OSP_STDIN_LINE_H

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

// The most of a piece that belongs to the line: through its newline, or all.
static size_t through_newline(const unsigned char *piece, size_t length) {
  const unsigned char *end = memchr(piece, '\n', length);
  return end ? (size_t)(end - piece) + 1 : length;
}

static ssize_t read_again(int fd, unsigned char *into, size_t room) {
  ssize_t got;
  do {
    got = read(fd, into, room);
  } while (got < 0 && errno == EINTR);
  return got;
}

// A file: read a piece, then move back over what lies behind the newline.
static ssize_t file_piece(unsigned char *into, size_t room) {
  ssize_t got = read_again(STDIN_FILENO, into, room);
  if (got <= 0) return got;
  size_t taken = through_newline(into, (size_t)got);
  off_t behind = (off_t)got - (off_t)taken;
  return behind == 0 || lseek(STDIN_FILENO, -behind, SEEK_CUR) >= 0 ? (ssize_t)taken : -1;
}

#ifdef __linux__
#include <stdatomic.h>

// The pipe that copies go through, opened at the first use and kept, since
// opening one for every line costs more than the copies. -1 until then.
static int copy_ends[2] = {-1, -1};
static atomic_flag copying = ATOMIC_FLAG_INIT;

// Copies up to `room` waiting bytes into `into` and leaves them in standard
// input. 0 at end-of-file, -2 when no copy can be made.
static ssize_t copy_waiting(unsigned char *into, size_t room) {
  if (copy_ends[0] < 0 && pipe2(copy_ends, O_CLOEXEC) != 0) return -2;
  ssize_t waiting;
  do {
    waiting = tee(STDIN_FILENO, copy_ends[1], room, 0U);
  } while (waiting < 0 && errno == EINTR);
  if (waiting <= 0) return waiting == 0 ? 0 : -2;
  return read_again(copy_ends[0], into, (size_t)waiting) == waiting ? waiting : -2;
}

// A pipe: copy what waits, find the newline in the copy, and take only that
// much from the pipe itself. A second reader at the same time reads bytes.
static ssize_t pipe_piece(unsigned char *into, size_t room) {
  if (atomic_flag_test_and_set(&copying)) return -2;
  ssize_t seen = copy_waiting(into, room);
  atomic_flag_clear(&copying);
  return seen <= 0 ? seen : read_again(STDIN_FILENO, into, through_newline(into, (size_t)seen));
}
#else
static ssize_t pipe_piece(unsigned char *into, size_t room) {
  (void)into;
  (void)room;
  return -2;
}
#endif

// Copying a pipe costs as much as reading about this many bytes one by one, so
// a short line is read that way.
#define PIPE_SINGLE_BYTES ((size_t)4)

// At least one and at most `room` bytes of the current line, the newline
// included. 0 at end-of-file, negative on an error. Blocks while a connected
// writer is silent, as [BUILTIN-INPUT] requires. `have` bytes of the line were
// read before.
static ssize_t stdin_piece(unsigned char *into, size_t room, size_t have) {
  struct stat what = {0};
  if (fstat(STDIN_FILENO, &what) == 0 && S_ISREG(what.st_mode)) return file_piece(into, room);
  ssize_t got = have >= PIPE_SINGLE_BYTES && S_ISFIFO(what.st_mode) ? pipe_piece(into, room) : -2;
  return got == -2 ? read_again(STDIN_FILENO, into, 1) : got;
}

#endif
