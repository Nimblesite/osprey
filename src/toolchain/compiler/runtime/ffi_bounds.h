// [FFI-CHECKED-MEMORY] Compiled into file_runtime.c and the isolated builtin test.
#include "host_rules.h"

bool osp_ffi_positive(int64_t size) { return size > 0; }

// A positive signed count is smaller than every negative index cast to uint64_t.
bool osp_ffi_index_ok(int64_t index, int64_t count) {
  return (uint64_t)index < (uint64_t)count;
}

bool osp_ffi_span_ok(int64_t count, int64_t capacity) { return count <= capacity; }

bool osp_ffi_address_ok(uint64_t base, uint64_t limit) { return base <= limit; }
