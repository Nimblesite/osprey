// C out parameters and bounded arrays [FFI-PTR] [FFI-CHECKED-MEMORY].
#include "ffi_runtime.h"
#include <stddef.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

// Lookup by identity before dereferencing anything. A Ptr received from C
// has no hidden header. The lock covers copies and removal, never user code.
typedef struct Cell {
  struct Cell *next;
  int64_t count, stride;
  _Alignas(max_align_t) unsigned char data[];
} Cell;

static Cell *cells;
static atomic_flag guard = ATOMIC_FLAG_INIT;
static void lock_cells(void) {
  while (atomic_flag_test_and_set_explicit(&guard, memory_order_acquire)) {}
}
static void unlock_cells(void) { atomic_flag_clear_explicit(&guard, memory_order_release); }

static Cell **lookup(const void *base) {
  Cell **at = &cells;
  while (*at && (*at)->data != base) at = &(*at)->next;
  return at;
}

// A representable span also bounds index * stride for 0 <= index < count.
static int valid_span(int64_t count, int64_t stride) {
  return count > 0 && stride > 0 &&
         (uint64_t)count <= (PTRDIFF_MAX - sizeof(Cell)) / (uint64_t)stride;
}

void *osp_ffi_allocate(int64_t count, int64_t stride, const void *initial) {
  if (!initial || !valid_span(count, stride)) return NULL;
  size_t width = (size_t)stride;
  Cell *cell = malloc(sizeof(Cell) + (size_t)count * width);
  if (!cell) return NULL;
  cell->count = count;
  cell->stride = stride;
  for (size_t i = 0; i < (size_t)count; i++) memcpy(cell->data + i * width, initial, width);
  lock_cells();
  cell->next = cells;
  cells = cell;
  unlock_cells();
  return cell->data;
}

// The same predicate guards registered cells and live C arrays.
static int osp_ffi_index_ok(int64_t index, int64_t count) {
  return index >= 0 && index < count;
}

static void *element(Cell *cell, int64_t index, int64_t stride) {
  if (!cell || stride != cell->stride || !osp_ffi_index_ok(index, cell->count)) return NULL;
  return cell->data + (size_t)index * (size_t)stride;
}

int64_t osp_ffi_read(const void *base, int64_t index, int64_t stride, void *out) {
  lock_cells();
  const void *src = element(*lookup(base), index, stride);
  int ok = src && out;
  if (ok) memcpy(out, src, (size_t)stride);
  unlock_cells();
  return ok;
}

int64_t osp_ffi_write(void *base, int64_t index, int64_t stride, const void *value) {
  lock_cells();
  void *dst = element(*lookup(base), index, stride);
  int ok = dst && value;
  if (ok) memcpy(dst, value, (size_t)stride);
  unlock_cells();
  return ok;
}

// An external C array must remain live for the call. A caller-supplied
// bound may narrow a runtime allocation, never enlarge or reinterpret it.
int64_t osp_ffi_borrow(const void *base, int64_t count, int64_t index, int64_t stride, void *out) {
  if (!base || !out || !osp_ffi_index_ok(index, count) || !valid_span(count, stride)) return 0;
  size_t bytes = (size_t)count * (size_t)stride;
  if ((uintptr_t)base > UINTPTR_MAX - bytes) return 0;
  lock_cells();
  Cell *cell = *lookup(base);
  int ok = !cell || (cell->stride == stride && count <= cell->count);
  if (ok) memcpy(out, (const unsigned char *)base + (size_t)index * (size_t)stride, (size_t)stride);
  unlock_cells();
  return ok;
}

void *osprey_ffi_cell(void) {
  void *empty = NULL;
  return osp_ffi_allocate(1, sizeof empty, &empty);
}

void *osprey_ffi_deref(void *cell) {
  void *value = NULL;
  return osp_ffi_read(cell, 0, sizeof value, &value) ? value : NULL;
}

int64_t osprey_ffi_free(void *cell) {
  if (!cell) return 0;
  lock_cells();
  Cell **at = lookup(cell);
  Cell *found = *at;
  if (found) *at = found->next;
  unlock_cells();
  if (!found) return -1;
  free(found);
  return 0;
}

// osprey_ffi_null returns a NULL pointer for optional C arguments.
void *osprey_ffi_null(void) { return NULL; }

// osprey_ffi_transient returns SQLite's SQLITE_TRANSIENT sentinel ((void*)-1),
// instructing a C API to copy a passed buffer rather than alias it.
void *osprey_ffi_transient(void) { return (void *)(intptr_t)-1; }

// osprey_ffi_is_null reports whether a pointer is NULL (1) or not (0).
int64_t osprey_ffi_is_null(void *ptr) { return ptr == NULL ? 1 : 0; }
