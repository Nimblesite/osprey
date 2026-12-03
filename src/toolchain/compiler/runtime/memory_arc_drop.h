#ifndef OSPREY_MEMORY_ARC_DROP_H
#define OSPREY_MEMORY_ARC_DROP_H

// Reclaim a dead body: park it on the recycling pool (slot kept, O(1)) when it
// fits, else remove it from the registry and hand the block back to libc. The
// hot path (small nodes) never probes the registry — the worklist already holds
// the body, and a pooled slot is left in place for the next same-sized alloc.
static inline void arc_free_or_recycle(void *body) {
  OspArcHdr *h = arc_hdr(body);
  h->rc = 0; // pooled sentinel; the leak report skips parked blocks
  if (__builtin_expect(!g_arc_track && !g_scribble_frees, 1)) {
    if (__builtin_expect(osp_pool_push(&g_arc_pool, body, osp_pool_cap(h->size)), 1)) {
      return;
    }
    arc_return_block(body);
    return;
  }
  arc_live_dec(h->size);
  // [MEM-OWNERSHIP-STATIC-VERIFICATION] Bypass the pool so ASan poisons
  // the allocation. Volatile stores preserve the scribble before free.
  if (g_scribble_frees) {
    volatile unsigned char *bytes = body;
    for (size_t i = 0; i < h->size; i++) {
      bytes[i] = 0xDD;
    }
  } else if (osp_pool_push(&g_arc_pool, body, osp_pool_cap(h->size))) {
    return; // slot stays present; recycled in place for the next same-size
            // alloc
  }
  arc_return_block(body); // g_present-- (g_live already decremented above)
}

// --- release: worklist drop over the kind/mask layout
// ---------------------------

// Bounded push-down list of bodies whose rc reached zero (no C recursion, no
// re-entrant locking). Worklist exhaustion emits a fatal diagnostic.
static uintptr_t *g_wl = NULL;
static size_t g_wl_cap = 0;
static size_t g_wl_top = 0;

// Zero routes an unrepresentable byte request to the existing exhaustion path.
static size_t arc_wl_growth_bytes(size_t capacity) {
  if (capacity > SIZE_MAX / (2 * sizeof(uintptr_t))) {
    return 0;
  }
  return (capacity ? capacity * 2 : 256) * sizeof(uintptr_t);
}

static __attribute__((noinline)) void arc_wl_grow(void) {
  size_t bytes = arc_wl_growth_bytes(g_wl_cap);
  uintptr_t *wl = bytes ? realloc(g_wl, bytes) : NULL;
  if (!wl) {
    // Broken-code quarantine: losing this body would silently abandon its
    // owners.
    fputs("osprey: ARC release worklist exhausted\n", stderr);
    abort();
  }
  g_wl = wl;
  g_wl_cap = bytes / sizeof(uintptr_t);
}

static inline void arc_wl_push(uintptr_t body) {
  if (__builtin_expect(g_wl_top == g_wl_cap, 0)) {
    arc_wl_grow();
  }
  g_wl[g_wl_top++] = body;
}

// Decrement a resolved managed header; queue the body at rc==0, immortal: no-op.
// A NULL header (an unresolved child: foreign, rodata or NULL) is a no-op too.
static void arc_drop_hdr(void *child, OspArcHdr *h) {
  if (h && OSP_HEAP_DROP_LAST(h)) {
    arc_wl_push((uintptr_t)child);
  }
}

// The two drops differ only in how the child's header is resolved, so both hand
// it to arc_drop_hdr: a probe miss (foreign/rodata/NULL) resolves to NULL and
// is a no-op.
static void arc_drop_child(void *child) {
  arc_drop_hdr(child, arc_lookup_body((uintptr_t)child));
}

// MASK_DIRECT child drop: codegen proved every masked word of the parent is
// NULL or an ARC body (a declared-union value can only come from a
// constructor, and constructor blocks always allocate through
// osp_alloc_tagged), so the registry probe above — which dominated
// deep-structure drops at ~52% of binarytrees' CPU — collapses to a direct
// header read. NULL (a zeroed never-stored slot) and immortals stay no-ops.
static inline void arc_drop_child_direct(void *child) {
  if (__builtin_expect(!child, 0)) {
    return;
  }
  OspArcHdr *h = arc_hdr(child);
#ifdef OSP_HEAP_OWNERSHIP_FAST
  int32_t rc = h->rc;
  if (__builtin_expect(rc == OSP_OWN_OWNED, 1)) {
    arc_wl_push((uintptr_t)child);
  } else if (__builtin_expect(rc > OSP_OWN_OWNED, 0)) {
    if (OSP_HEAP_DROP_LAST(h)) {
      arc_wl_push((uintptr_t)child);
    }
  }
#else
  if (OSP_HEAP_DROP_LAST(h)) {
    arc_wl_push((uintptr_t)child);
  }
#endif
}

// Bodies are 16-byte aligned (16-byte header + malloc's 16-byte guarantee), so
// every 8-byte word is aligned and a pointer field is a direct load. memcpy of
// 8 bytes is worse than it looks: -D_FORTIFY_SOURCE routes it through
// __memcpy_chk, which never inlines and tails into _platform_memmove — ~7% of
// binarytrees wall was spent copying one pointer at a time in the drop walk.
//
// Layout masks address exact pointer-sized slots on each target. Never scan
// neighboring scalar bytes: an integer may equal an unrelated live address.
static inline void *arc_load_child(const char *at) {
#if UINTPTR_MAX == UINT32_MAX
  uint32_t bits;
  memcpy(&bits, at, sizeof bits);
  return (void *)(uintptr_t)bits;
#else
  return *(void *const *)(const void *)at;
#endif
}

static inline void arc_drop_masked_direct(char *body, uint32_t size,
                                          uint64_t mask) {
  const size_t stride = sizeof(void *);
  while (mask != 0) {
    unsigned i = (unsigned)__builtin_ctzll(mask);
    mask &= mask - 1;
    if (((size_t)i + 1) * stride > size) {
      break;
    }
    arc_drop_child_direct(arc_load_child(body + (size_t)i * stride));
  }
}

static void arc_drop_masked(char *body, uint32_t size, uint64_t mask,
                            int direct) {
  if (direct) {
    arc_drop_masked_direct(body, size, mask);
    return;
  }
  const size_t stride = sizeof(void *);
  while (mask != 0) {
    unsigned i = (unsigned)__builtin_ctzll(mask);
    mask &= mask - 1;
    if (((size_t)i + 1) * stride > size) {
      break;
    }
    arc_drop_child(arc_load_child(body + (size_t)i * stride));
  }
}

// The backend chooses how an external resource dies while its header is intact.
static void finalize_external(void *body);

// { i64 len, i8* data }: run an EXTERN header's finalizer while its words are
// intact, release elements (PTR kind only), then the array. The body is
// `sizeof(i64) + sizeof(pointer)` bytes: 16 natively, 12 on wasm32.
static void arc_drop_list_hdr(char *body, uint32_t size, int kind) {
  if (size < sizeof(int64_t) + sizeof(void *)) {
    return;
  }
  if (kind == OSP_MEM_LIST_HDR_EXTERN) {
    finalize_external(body);
  }
  int64_t len;
  memcpy(&len, body, sizeof(len));
  char *data = (char *)arc_load_child(body + 8);
  if (data && kind == OSP_MEM_LIST_HDR_PTR) {
    for (int64_t j = 0; j < len; j++) {
      arc_drop_child(arc_load_child(data + (size_t)j * sizeof(void *)));
    }
  }
  arc_drop_child(data);
}

// A flat array of managed pointers whose length the header's `size` carries —
// the out-of-line internals of the value containers (a HAMT node's `children`,
// a trie node's slots). The mask cannot express these: it is 56 bits wide and a
// collision array is unbounded. Zero words (allocation slack) probe-miss, and
// the slots are `int64_t` holds (8 bytes on every target), so a wasm32 4-byte
// load reads the low half — where an address always lands [MEM-BACKENDS].
static void arc_drop_ptr_array(char *body, uint32_t size) {
  for (size_t off = 0; off + 8 <= size; off += 8) {
    void *child = arc_load_child(body + off);
    if (child != NULL) {
      arc_drop_child(child);
    }
  }
}

static inline void arc_drop_body(void *body) {
  OspArcHdr *h = arc_hdr(body);
  int kind = OSP_ARC_KIND(h->meta);
  if (__builtin_expect(kind == OSP_MEM_MASK_DIRECT, 1)) {
    arc_drop_masked_direct((char *)body, h->size, OSP_ARC_MASK_BITS(h->meta));
  } else if (kind == OSP_MEM_MASK) {
    arc_drop_masked((char *)body, h->size, OSP_ARC_MASK_BITS(h->meta), 0);
  } else if (kind == OSP_MEM_LIST_HDR_PTR ||
             kind == OSP_MEM_LIST_HDR_SCALAR ||
             kind == OSP_MEM_LIST_HDR_EXTERN) {
    arc_drop_list_hdr((char *)body, h->size, kind);
  } else if (kind == OSP_MEM_PTR_ARRAY) {
    arc_drop_ptr_array((char *)body, h->size);
  }
  arc_free_or_recycle(body);
}

// Free `start`'s object and everything transitively released by it. Holds
// g_lock. Bodies enter the worklist already confirmed managed (the initial
// caller confirmed membership; child drops check the backend’s last-owner
// rule before queuing a body), so no per-node re-probe is needed — the drop
// walk reads the header directly and reclaims via arc_free_or_recycle.
static void arc_release_zero_locked(uintptr_t start) {
  g_wl_top = 0;
  arc_wl_push(start);
  while (g_wl_top > 0) {
    uintptr_t body = g_wl[--g_wl_top];
    arc_drop_body((void *)body);
  }
}

#endif
