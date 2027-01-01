#ifndef OSPREY_MEMORY_ARC_REUSE_H
#define OSPREY_MEMORY_ARC_REUSE_H

// In-place reuse [MEM-REUSE-RULE] (docs/specs/compiler/0018-MemoryManagement.md):
// the caller gives up its one reference to `body` and gets back a block of the
// same layout that it alone owns and may write. A block with one owner, this
// layout and this size IS that block: nothing else can read the write. Any
// other block (a second owner, a literal, a foreign address, another layout)
// is copied: the copy takes a reference to each child, and the reference to
// the old block is let go, so every other owner still reads the old value
// [MEM-REUSE-SAFETY] (Perceus TR §2.4, reuse analysis).

#define ARC_COPY_STEP ((size_t)16)

// Whether the caller's reference is the only one to a block of this shape. The
// decision is `reusable` of arc_count.lean, generated into arc_count.h: only
// the header load is written here. A foreign address has no header to ask, so
// its size is the one the compiler gives. `*held` is how many of the wanted
// bytes the old block has: a copy reads no further, and NULL has none. `*old` is
// its header, which stays as long as the caller's reference does.
static int arc_reusable(const void *body, int64_t size, int64_t meta, size_t *held, OspArcHdr **old) {
  heap_lock();
  OspArcHdr *h = arc_lookup_body((uintptr_t)body);
  *old = h;
  *held = body == NULL ? 0 : h != NULL && h->size < (size_t)size ? h->size : (size_t)size;
  int sole = h && osp_count_reusable((int64_t)h->rc, h->meta, (int64_t)h->size, meta, size);
  g_reused += (size_t)(sole && g_arc_track);
  heap_unlock();
  return sole;
}

// The copy holds each masked child too.
static void arc_hold_children(char *body, int64_t size, int64_t meta) {
  int kind = OSP_ARC_KIND(meta);
  if (kind != OSP_MEM_MASK && kind != OSP_MEM_MASK_DIRECT) {
    return;
  }
  for (uint64_t mask = (uint64_t)meta >> 8; mask != 0; mask &= mask - 1) {
    size_t at = (size_t)__builtin_ctzll(mask) * sizeof(void *);
    if (at + sizeof(void *) > (size_t)size) {
      break;
    }
    osp_retain(arc_load_child(body + at));
  }
}

// The first `held` bytes of a record, which is mostly 16 to 32 bytes: two copies of a fixed
// size, which overlap, cost less than one call for a size known at run time.
static inline void arc_copy_fields(char *copy, const char *body, size_t held) {
  if (__builtin_expect(held - ARC_COPY_STEP <= ARC_COPY_STEP, 1)) {
    memcpy(copy, body, ARC_COPY_STEP);
    memcpy(copy + held - ARC_COPY_STEP, body + held - ARC_COPY_STEP, ARC_COPY_STEP);
  } else if (held > 0) {
    memcpy(copy, body, held);
  }
}

// The caller's reference to the block with this header is let go: nobody asks again whether
// the address is one of ours.
static inline void arc_give_up(OspArcHdr *h, void *body) {
  heap_lock();
  if (h && h->rc > 0 && OSP_HEAP_DROP_LAST(h)) {
    arc_release_zero_locked((uintptr_t)body);
  }
  heap_unlock();
}

void *osp_reuse(void *body, int64_t size, int64_t meta) {
  size_t held = 0;
  OspArcHdr *old = NULL;
  if (arc_reusable(body, size, meta, &held, &old)) {
    return body;
  }
  char *copy = (char *)osp_alloc_tagged_noinit(size, meta);
  arc_copy_fields(copy, body, held);
  if (held < (size_t)size) {
    memset(copy + held, 0, (size_t)size - held);
  }
  arc_hold_children(copy, size, meta);
  arc_give_up(old, body);
  return copy;
}

#endif
