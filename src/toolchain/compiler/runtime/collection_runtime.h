#ifndef OSPREY_COLLECTION_RUNTIME_H
#define OSPREY_COLLECTION_RUNTIME_H

#include "ownership_mark.h"
#include <stdint.h>
#include <stddef.h>

/*
 * Shared types and ABI for List<T> and Map<K,V>.
 *
 * Spec: docs/specs/language/0004-TypeSystem.md#collection-types
 * Implements [TYPE-LIST], [TYPE-MAP], [TYPE-MAP-LOOKUP], [TYPE-MAP-OPS].
 *
 * This ABI is what the builtin collection surface of
 * docs/specs/runtime/0012-Built-InFunctions.md lowers to: [BUILTIN-LIST] and
 * [BUILTIN-MAP]. The `*_length` entry points back both [BUILTIN-COLLECTION-LENGTH] and
 * [BUILTIN-COLLECTION-ISEMPTY] (`isEmpty` is `length == 0`, folded at codegen).
 *
 * Every element crosses the ABI as an int64_t. Byte sources store one byte per element. Pointers (strings, nested
 * collections, records) are cast to int64_t at storage time. Codegen on the
 * Codegen is responsible for boxing and unboxing.
 *
 * Memory model: refcounted per node/header under the ARC backend, leak-semantic
 * under the default and tracing backends (the osp_retain / osp_release /
 * osp_mem_set_layout hooks are no-ops there, so one code path serves all
 * three). Structural sharing is achieved via path-copying; a shared node
 * outlives every version that still points at it.
 *
 * Element ownership [GC-ARC-PERCEUS] [MEM-BACKENDS-ELEMENTS]. A container OWNS
 * its elements, so its death releases them — but element slots are type-blind
 * int64, and releasing an integer whose bits collide with a live heap address
 * would be a use-after-free. Every container therefore carries an
 * element-kind flag (`elem_managed` for List, the VALUE side for Map; a Map's
 * KEY side is already discriminated by OSPREY_KEY_STRING) that codegen decides
 * from the static Hindley-Milner element type at each insertion site. The
 * conventions, uniform across both containers:
 *   - insertion (`*_append*`, `*_prepend*`, `*_set*`, `*_builder_push*`,
 *     `*_builder_put*`) TRANSFERS the caller's reference — codegen dups before
 *     erasing the value into the i64 element ABI, and nothing retains again;
 *   - a derived container INHERITS its source's flag (set / concat / reverse /
 *     drop / remove / merge / seal);
 *   - extraction (`*_get`, the iterators) hands back a BORROWED reference: the
 *     source must outlive it, and storing it into another owner needs a dup —
 *     `osprey_list_builder_push_borrowed` is that dup.
 */

#define OSPREY_LIST_BITS 5
#define OSPREY_LIST_BRANCH 32
#define OSPREY_LIST_MASK 31

#define OSPREY_MAP_BITS 5
#define OSPREY_MAP_BRANCH 32

/* Key-type tags for Map. Codegen passes one of these at map creation. */
typedef enum {
  OSPREY_KEY_INT = 0,
  OSPREY_KEY_STRING = 1,
  OSPREY_KEY_BOOL = 2
} OspreyKeyType;

/* Opaque handles. */
typedef struct OspreyList OspreyList;
typedef struct OspreyListBuilder OspreyListBuilder;

typedef struct OspreyMap OspreyMap;
typedef struct OspreyMapBuilder OspreyMapBuilder;
typedef struct OspreyMapIter OspreyMapIter;

/* ============ List API ============ */

/*
 * Pointer parameters are not declared `const` even though the runtime never
 * mutates inputs — returning a (possibly aliased) input from `concat` /
 * `drop` etc. would require dropping const, which `-Wcast-qual` rejects.
 * Treat every collection pointer as read-only by contract.
 */

OspreyList *osprey_list_empty(void);
int64_t osprey_list_length(OspreyList *l);
/* 1 when the element slots hold managed pointers, 0 when they hold scalars. */
int osprey_list_elem_managed(OspreyList *l);
/* 1 if 0 <= i < length, else 0. */
int osprey_list_in_bounds(OspreyList *l, int64_t i);
/* Caller must ensure osprey_list_in_bounds(l, i) before calling. BORROWED. */
int64_t osprey_list_get(OspreyList *l, int64_t i);
/* [BUILTIN-FILE-BYTES] Fill a fresh byte buffer before publishing the list.
 * Reading borrows the visible slice, or returns NULL for a word trie. */
OspreyList *osprey_list_byte_buffer(size_t length, unsigned char **data);
const unsigned char *osprey_list_byte_data(const OspreyList *list);
int osprey_list_int_equal(OspreyList *a, OspreyList *b);
/* Single-call bounds-checked read: returns 1 and writes *out when in bounds, else 0. BORROWED. */
int osprey_list_try_get(OspreyList *l, int64_t i, int64_t *out);

/* The run of elements a loop last read from [BUILTIN-LIST-GET]: `count`
 * elements from logical index `from`, at `slots`. Codegen declares the same
 * struct (list_cursor.rs), zeroes `count` on entry to the loop, and reads an
 * index inside the run itself. It borrows the list's chunk, so it is only for a
 * list that outlives the loop. In a packed byte list, where `packed` is 1, each
 * element at `slots` is one byte. */
typedef struct {
  int64_t from;
  int64_t count;
  const int64_t *slots;
  int64_t packed;
} OspreyListCursor;
/* osprey_list_try_get that also points `at` to the chunk it read. An index out
 * of range returns 0 and leaves both outputs as they were. */
int osprey_list_read_chunk(OspreyList *l, int64_t i, int64_t *out, OspreyListCursor *at);
/* The element kind comes from the call site. */
OSP_OWNERSHIP OspreyList *osprey_list_append_of(OspreyList *l, int64_t v, int elem_managed);
OSP_OWNERSHIP OspreyList *osprey_list_prepend_of(OspreyList *l, int64_t v, int elem_managed);
/* The same lists, CONSUMING the caller's reference to `l`: a list nothing else
 * holds is extended in place and returned; any other is copied and released. */
OSP_OWNERSHIP OspreyList *osprey_list_append_take(OspreyList *l, int64_t v, int elem_managed);
OSP_OWNERSHIP OspreyList *osprey_list_prepend_take(OspreyList *l, int64_t v, int elem_managed);
/* The two inserts above for a loop the compiler proved alone holds every list
 * its inserts made. *made is the last of them, NULL before the first: given that
 * list back, the insert extends it in place without counting its owners. */
OSP_OWNERSHIP OspreyList *osprey_list_append_take_owned(OspreyList *l, int64_t v, int elem_managed,
                                          OspreyList **made);
/* Inline write cursor for a loop that owns a scalar list outright [BUILTIN-LIST-APPEND]
 * (#619). When `l == owner` and `len < cap`, the loop writes `slots[len] = v` and
 * updates `l->length = ++len` without calling into the runtime; capacity growth goes
 * through `osprey_list_append_take_owned_cursor` which refills the cursor. */
typedef struct {
  OspreyList *owner;
  int64_t *slots;
  int64_t len;
  int64_t cap;
} OspreyListAppendCursor;
OSP_OWNERSHIP OspreyList *osprey_list_append_take_owned_cursor(OspreyList *l, int64_t v,
                                                 OspreyList **made,
                                                 OspreyListAppendCursor *at);
OSP_OWNERSHIP OspreyList *osprey_list_prepend_take_owned(OspreyList *l, int64_t v, int elem_managed,
                                           OspreyList **made);
/* Consuming owned-loop drop/concat (#565) and pre-reserved flat scalar buffer (#565). */
OSP_OWNERSHIP OspreyList *osprey_list_drop_take_owned(OspreyList *l, int64_t n, OspreyList **made);
OSP_OWNERSHIP OspreyList *osprey_list_concat_take_owned(OspreyList *a, OspreyList *b, OspreyList **made);
OspreyList *osprey_list_flat_reserve(int64_t cap, OspreyListAppendCursor *at);
OspreyList *osprey_list_concat(OspreyList *a, OspreyList *b);
OspreyList *osprey_list_drop(OspreyList *l, int64_t n);
/* The elements from `start` up to `stop`, both clamped into the list, as an O(1)
 * view sharing `l`'s storage [BUILTIN-LIST-SLICE]. */
OspreyList *osprey_list_slice(OspreyList *l, int64_t start, int64_t stop);
OspreyList *osprey_list_view(OspreyList *l, int64_t n);
/* Populate caller-owned storage (at least 56 bytes, 8-byte aligned) as a
 * non-escaping view over `l` after its first `n` elements; alias-safe when dst == l. */
OspreyList *osprey_list_view_into(OspreyList *dst, OspreyList *l, int64_t n);
OspreyList *osprey_list_reverse(OspreyList *l);
/* Stable ascending sort of a List<int> or List<string> [BUILTIN-LIST-SORT].
   Codegen rejects every other element type before this can be reached. */
OspreyList *osprey_list_sort(OspreyList *l);

OspreyListBuilder *osprey_list_builder_new_of(int elem_managed);
/* TRANSFERS `v` and latches the builder's element kind. */
OSP_OWNERSHIP void osprey_list_builder_push_of(OspreyListBuilder *b, int64_t v,
                                 int elem_managed);
/* Dups `v` first: for elements BORROWED out of another container. */
void osprey_list_builder_push_borrowed(OspreyListBuilder *b, int64_t v);
OspreyList *osprey_list_builder_seal(OspreyListBuilder *b);

/* ============ Map API ============ */

OspreyMap *osprey_map_empty(OspreyKeyType key_type);
int64_t osprey_map_length(OspreyMap *m);
/* 1 when that side of an entry holds a managed pointer, 0 for a scalar. */
int osprey_map_key_managed(OspreyMap *m);
int osprey_map_value_managed(OspreyMap *m);
/* 1 if present, 0 if absent. */
int osprey_map_contains(OspreyMap *m, int64_t key);
/* Caller must ensure osprey_map_contains(m, k) before calling. BORROWED. */
int64_t osprey_map_get(OspreyMap *m, int64_t key);
/* Single-lookup twin: returns 1 and writes *out when present, else 0. BORROWED. */
int osprey_map_try_get(OspreyMap *m, int64_t key, int64_t *out);
/* Both key and value are TRANSFERRED. The value kind comes from the call site. */
/* osprey_map_set_of, CONSUMING the caller's reference to `m`. */
OSP_OWNERSHIP OspreyMap *osprey_map_set_take(OspreyMap *m, int64_t key, int64_t value,
                               int value_managed);
OSP_OWNERSHIP OspreyMap *osprey_map_set_of(OspreyMap *m, int64_t key, int64_t value,
                             int value_managed);
/* The lookup key is BORROWED (nothing is stored). */
OspreyMap *osprey_map_remove(OspreyMap *m, int64_t key);
/* Right-biased: keys in b override keys in a. */
OspreyMap *osprey_map_merge(OspreyMap *a, OspreyMap *b);

OspreyMapBuilder *osprey_map_builder_new(OspreyKeyType key_type);
OSP_OWNERSHIP void osprey_map_builder_put_of(OspreyMapBuilder *b, int64_t key, int64_t value,
                               int value_managed);
OspreyMap *osprey_map_builder_seal(OspreyMapBuilder *b);

OspreyMapIter *osprey_map_iter_new(OspreyMap *m);
/* Returns 1 if a (key, value) was produced, 0 if exhausted. */
int osprey_map_iter_next(OspreyMapIter *it, int64_t *out_key, int64_t *out_value);
/* Iterators are plain cursors that BORROW their map — codegen's mapKeys /
   mapValues loop must free the cursor when the walk ends, or one leaks per
   call on every backend. */
OSP_OWNERSHIP void osprey_map_iter_free(OspreyMapIter *it);

#endif /* OSPREY_COLLECTION_RUNTIME_H */
