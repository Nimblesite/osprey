// How the C suites check a refusal: the status and the sentence that reaches
// `Error { message }` [BUILTIN-FILE-ERRMSG].
#ifndef OSPREY_IO_ERROR_TESTS_H
#define OSPREY_IO_ERROR_TESTS_H

#include "io_error.h"

#include <stdbool.h>
#include <string.h>

// Whether the thread's reason is "<op>: <subject>: <why>", for any subject.
static inline bool osp_reason_is(const char *op, const char *why) {
  const char *held = osp_io_error();
  size_t op_length = strlen(op);
  size_t why_length = strlen(why);
  size_t length = held ? strlen(held) : 0;
  return length >= op_length + why_length + 4 && strncmp(held, op, op_length) == 0 &&
         strncmp(held + op_length, ": ", 2) == 0 && strcmp(held + length - why_length, why) == 0 &&
         strncmp(held + length - why_length - 2, ": ", 2) == 0;
}

// Whether `call` answers `code` and says why. A reason left by an earlier call is no reason.
#define OSP_REFUSED(call, code, op, why) (osp_io_error_clear(), (call) == (code) && osp_reason_is(op, why))

#endif // OSPREY_IO_ERROR_TESTS_H
