#ifndef OSPREY_FFI_RUNTIME_H
#define OSPREY_FFI_RUNTIME_H
#include <stdint.h>

void *osprey_ffi_cell(void);
void *osprey_ffi_deref(void *cell);
int64_t osprey_ffi_free(void *cell);
void *osprey_ffi_null(void);
void *osprey_ffi_transient(void);
int64_t osprey_ffi_is_null(void *ptr);

// [FFI-CHECKED-MEMORY] The compiler supplies each stride and the private
// input/output slot. Only borrow trusts a C binding's external array extent.
void *osp_ffi_allocate(int64_t count, int64_t stride, const void *initial);
int64_t osp_ffi_read(const void *base, int64_t index, int64_t stride, void *out);
int64_t osp_ffi_write(void *base, int64_t index, int64_t stride, const void *value);
int64_t osp_ffi_borrow(const void *base, int64_t count, int64_t index, int64_t stride, void *out);

#endif
