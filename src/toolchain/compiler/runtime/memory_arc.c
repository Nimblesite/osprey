// Perceus ARC backend for Osprey — the swappable `@osp_alloc` implementation
// selected at link time by `osprey --memory=arc`. Implements [MEM-BACKENDS]
// and [GC-ARC-PERCEUS] (docs/specs/compiler/0018-MemoryManagement.md).
//
// Algorithm: precise reference counting after Reinking, Xie, de Moura & Leijen,
// "Perceus: Garbage Free Reference Counting with Reuse", MSR-TR-2020-42
// (https://www.microsoft.com/en-us/research/wp-content/uploads/2020/11/perceus-tr-v1.pdf).
// Complete without a cycle collector because the Osprey value heap is acyclic
// [MEM-ACYCLIC] (Bacon/Cheng/Rajan duality). Each allocation carries a 16-byte
// header (TR §2.5's Koka header, widened to hold the per-site layout word):
//
//   { int64_t meta; int32_t rc; uint32_t size; }   at body-16
//
// `meta` is the layout word codegen passes to osp_alloc_tagged: low 8 bits a
// kind, upper 56 a word bitmask (bit i => the 8-byte word at body offset 8*i
// is a managed pointer). `rc` is SIGNED: rc >= 1 counts owners; rc < 0 marks
// immortal/persistent objects that dup/drop skip.
//
// Pointer slots at runtime also carry rodata literals, static C strings,
// foreign malloc/strdup memory,
// borrowed FFI pointers, and NULL. osp_retain/osp_release therefore probe an
// exact live-allocation registry FIRST; WASM uses a bitmap mirror for the hot
// membership check. A miss means
// "not ours" and is a safe no-op. No IR special-casing, no FFI annotations —
// non-ARC pointers are unmanaged by construction.
//
// Concurrency scope: operations use a lock-free fast path until the fiber
// runtime announces its first pthread, then use one mutex across fiber threads
// [MEM-FIBER-ISOLATION].

#define OSP_HEAP_TAG "arc"
#define OSP_HEAP_DEBUG_ENV "OSPREY_ARC_DEBUG"
// The count decisions are generated from their Lean definitions
// (arc_count.lean); only the load and the store are written here, in two
// functions that are never inlined: the archives hold each one's own code,
// which EmittedArcCount.lean proves for every count. An uncounted header
// (parked or immortal) is never written.
#include <stdbool.h>
#include <stdint.h>
#include "arc_count.h"

static __attribute__((noinline)) bool arc_let_go(int32_t *rc) {
  const int64_t was = *rc;
  if (!osp_count_counted(was)) {
    return false;
  }
  *rc = (int32_t)osp_count_drop(was);
  return osp_count_frees(was);
}

// One more owner of a counted block.
static __attribute__((noinline)) void arc_hold(int32_t *rc) {
  const int64_t was = *rc;
  if (osp_count_counted(was)) {
    *rc = (int32_t)osp_count_dup(was);
  }
}

#define OSP_HEAP_DROP_LAST(h) arc_let_go(&(h)->rc)

#include "memory_tracked_heap.h"

#include "memory_finalizers.h"
static void finalize_external(void *body) {
  finalize_subtype(OSP_MEM_EXTERN_SUBTYPE(arc_hdr(body)->meta), body);
}

// dup — probe first: only live ARC objects with a non-negative rc count.
void osp_mem_snapshot_hold(void *env) { osp_retain(env); }
void osp_mem_snapshot_drop(void *env) { osp_release(env); }

void osp_retain(void *o) {
  if (!o) {
    return;
  }
  heap_lock();
  OspArcHdr *h = arc_lookup_body((uintptr_t)o);
  if (h) {
    arc_hold(&h->rc);
  }
  heap_unlock();
}

void osp_retain_body(void *o) {
  if (!o) {
    return;
  }
  heap_lock();
  OspArcHdr *h = arc_hdr(o);
  arc_hold(&h->rc);
  heap_unlock();
}

void osp_release_unique(void *body) { tracked_drop(body); }

#include "memory_arc_reuse.h"
