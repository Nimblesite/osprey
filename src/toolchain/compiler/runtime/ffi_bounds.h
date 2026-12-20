// [FFI-CHECKED-MEMORY] Compiled into file_runtime.c and the isolated builtin test.
#include "host_rules.h"

bool osp_ffi_index_ok(int64_t index, int64_t count) {
  return index >= 0 && index < count;
}

bool osp_ffi_valid_span(int64_t count, int64_t stride, int64_t capacity) {
  return count > 0 && stride > 0 && count <= capacity / stride;
}

bool osp_ffi_address_ok(uint64_t base, uint64_t limit) { return base <= limit; }
