// The runtime's one OS-CSPRNG entry point (random_runtime.c) [BUILTIN-RANDOM].
#ifndef OSP_RANDOM_RUNTIME_H
#define OSP_RANDOM_RUNTIME_H

#include <stddef.h>

// Fills `buf` with `len` bytes of OS entropy and answers how many it
// delivered. Anything short of `len` means the source failed and the buffer
// holds nothing the caller may use.
size_t osp_random_bytes(void *buf, size_t len);

#endif
