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

// Whether the caller's reference is the only one to a block of this shape. The
// decision is `reusable` of arc_count.lean, generated into arc_count.h: only
// the header load is written here. A foreign address has no header to ask, so
// its size is the one the compiler gives. `*held` is how many of the wanted
// bytes the old block has: a copy reads no further, and NULL has none.
static int arc_reusable(const void *body, int64_t size, int64_t meta, size_t *held) {
  heap_lock();
  const OspArcHdr *h = arc_lookup_body((uintptr_t)body);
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

void *osp_reuse(void *body, int64_t size, int64_t meta) {
  size_t held = 0;
  if (arc_reusable(body, size, meta, &held)) {
    return body;
  }
  char *copy = (char *)osp_alloc_tagged_noinit(size, meta);
  if (held > 0) {
    memcpy(copy, body, held);
  }
  memset(copy + held, 0, (size_t)size - held);
  arc_hold_children(copy, size, meta);
  osp_release(body);
  return copy;
}

#endif
