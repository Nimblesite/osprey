// ARC-private exact membership; callers hold the ARC lock.
#ifndef OSPREY_MEMORY_ARC_REGISTRY_H
#define OSPREY_MEMORY_ARC_REGISTRY_H

static uintptr_t *g_tab = NULL; // body addresses; 0 = empty, 1 = tombstone
static size_t g_cap = 0;
static size_t g_used =
    0; // non-empty slots: live + pooled + tombstones (grow trigger)
static size_t g_present =
    0; // non-tombstone slots: live + pooled (table sizing)
static uintptr_t g_arc_lowest = UINTPTR_MAX;
static uintptr_t g_arc_highest = 0;

#if defined(__wasm32__)
#include <stddef.h>
_Static_assert(_Alignof(max_align_t) >= 8 && OSP_ARC_HDR % 8 == 0,
               "ARC membership requires aligned malloc bodies");
#define ARC_BITMAP_PAGE_SHIFT 16
#define ARC_BITMAP_SLOT_SHIFT 3
#define ARC_BITMAP_PAGE_BYTES 1024
static unsigned char *g_arc_bitmap[65536];
static int g_arc_bitmap_enabled = 1;

static unsigned char *arc_bitmap_page(uintptr_t body, int create) {
  size_t page = body >> ARC_BITMAP_PAGE_SHIFT;
  if (!g_arc_bitmap[page] && create) {
    g_arc_bitmap[page] = calloc(ARC_BITMAP_PAGE_BYTES, 1);
    if (!g_arc_bitmap[page])
      g_arc_bitmap_enabled = 0;
  }
  return g_arc_bitmap[page];
}

static void arc_bitmap_update(uintptr_t body, int present) {
  if (!g_arc_bitmap_enabled)
    return;
  unsigned char *page = arc_bitmap_page(body, present);
  if (!page)
    return;
  size_t slot = (body & 65535) >> ARC_BITMAP_SLOT_SHIFT;
  unsigned char mask = (unsigned char)(1u << (slot & 7));
  page[slot >> 3] = present ? (page[slot >> 3] | mask)
                            : (page[slot >> 3] & (unsigned char)~mask);
}

static int arc_bitmap_contains(uintptr_t body) {
  if (body & 7)
    return 0;
  unsigned char *page = arc_bitmap_page(body, 0);
  size_t slot = (body & 65535) >> ARC_BITMAP_SLOT_SHIFT;
  return page && (page[slot >> 3] & (1u << (slot & 7)));
}
#else
static void arc_bitmap_update(uintptr_t body, int present) {
  (void)body;
  (void)present;
}
#endif

static size_t arc_hash(uintptr_t body, size_t cap) {
  uint64_t h = (uint64_t)(body >> 3) * 0x9E3779B97F4A7C15ull;
  return (size_t)(h >> 32) & (cap - 1);
}

// The slot holding `body`, or NULL. Callers hold g_lock.
static uintptr_t *arc_find(uintptr_t body) {
  if (g_cap == 0 || body <= OSP_ARC_TOMB) {
    return NULL;
  }
  size_t i = arc_hash(body, g_cap);
  while (g_tab[i] != 0) {
    if (g_tab[i] == body) {
      return &g_tab[i];
    }
    i = (i + 1) & (g_cap - 1);
  }
  return NULL;
}

static void arc_place(uintptr_t *tab, size_t cap, uintptr_t body) {
  size_t i = arc_hash(body, cap);
  while (tab[i] > OSP_ARC_TOMB) {
    i = (i + 1) & (cap - 1);
  }
  tab[i] = body;
}

// The capacity the PRESENT set needs: the smallest power of two at or above the
// floor that keeps the load factor under 1/4. Sizing off `g_present` (live +
// pooled entries, i.e. every non-tombstone slot) rather than off the old
// capacity is what makes churn-heavy programs (allocate, free, repeat) cheap:
// their tombstones fill the table without growing the present set, so doubling
// on every rebuild would track TOTAL allocations instead of resident ones —
// 10M short-lived tree nodes cost a 128 MiB table instead of 256 KiB. Pooled
// blocks keep their slots (recycling pool below), so they count toward present.
static size_t arc_target_cap(void) {
  size_t cap = OSP_ARC_INIT_CAP;
  while (cap < g_present * 4 && cap < ((size_t)-1) / 2) {
    cap *= 2;
  }
  return cap;
}

// Rebuild at the live-set capacity (also compacts tombstones away).
static int arc_grow(void) {
  size_t cap = arc_target_cap();
  uintptr_t *tab = (uintptr_t *)calloc(cap, sizeof(uintptr_t));
  if (!tab) {
    return 0;
  }
  for (size_t i = 0; i < g_cap; i++) {
    if (g_tab[i] > OSP_ARC_TOMB) {
      arc_place(tab, cap, g_tab[i]);
    }
  }
  free(g_tab);
  g_tab = tab;
  g_cap = cap;
  g_used =
      g_present; // rebuild dropped every tombstone; only present slots remain
  return 1;
}

// Recently confirmed NON-members, the mirror of g_recent below
// [MEM-ARC-RECENT]: a string literal lives in rodata, so every length, dup and
// drop of one ran the whole probe to learn "not ours". Membership only begins
// in arc_insert, which clears the entry, so a hit is as true as the miss.
#define ARC_MISSED 4096
static uintptr_t g_missed[ARC_MISSED];

static uintptr_t *arc_missed(uintptr_t body) {
  return &g_missed[(body ^ (body >> 12)) & (ARC_MISSED - 1)];
}

static void arc_insert(uintptr_t body) {
  uintptr_t *missed = arc_missed(body);
  if (*missed == body) {
    *missed = 0;
  }
  if (g_cap == 0 || (g_used + 1) * 4 >= g_cap * 3) {
    if (!arc_grow()) {
      // Broken-code quarantine: returning an untracked body would prevent
      // release.
      fputs("osprey: ARC allocation registry exhausted\n", stderr);
      osp_memory_refusal_stop();
    }
  }
  arc_place(g_tab, g_cap, body);
  if (body < g_arc_lowest) g_arc_lowest = body;
  if (body > g_arc_highest) g_arc_highest = body;
  g_used++;
  g_present++;
  arc_bitmap_update(body, 1);
}

// Recently confirmed members, direct-mapped by address [MEM-ARC-RECENT]. Every
// dup and drop asks "is this a managed body?", and the hash probe behind that
// answer was 28% of a song render: large blocks are not pooled, so each one
// freed leaves a tombstone and the probe chains grow until the next rebuild.
// A program retains and releases the same few hundred bodies over and over, so
// one compare here answers nearly all of them. An entry is only ever a body
// arc_find just found, and arc_remove (the one place membership ends) clears
// it, so a hit is exactly as true as the probe it replaces.
#define ARC_RECENT 4096
static uintptr_t g_recent[ARC_RECENT];

static uintptr_t *arc_recent(uintptr_t body) {
  return &g_recent[(body >> 4) & (ARC_RECENT - 1)];
}

static void arc_remove(uintptr_t *slot) {
  uintptr_t body = *slot;
  uintptr_t *recent = arc_recent(body);
  if (*recent == body) {
    *recent = 0;
  }
  // Backward-shift deletion: later members of this probe run move up into the
  // hole, so no tombstone is left and probe chains stay as short as the load
  // factor allows. (A song render frees one unpooled block per delay line per
  // sample; their tombstones used to fill the table between rebuilds.)
  size_t mask = g_cap - 1;
  size_t hole = (size_t)(slot - g_tab);
  // Removal never leaves a tombstone, so every occupied slot in the run is a member.
  for (size_t at = (hole + 1) & mask; g_tab[at] != 0; at = (at + 1) & mask) {
    size_t home = arc_hash(g_tab[at], g_cap);
    int stays = hole <= at ? (hole < home && home <= at)
                           : (hole < home || home <= at);
    if (!stays) {
      g_tab[hole] = g_tab[at];
      hole = at;
    }
  }
  g_tab[hole] = 0;
  g_used--;
  g_present--;
  arc_bitmap_update(body, 0);
}

static inline OspArcHdr *arc_lookup_body(uintptr_t body) {
  // Reject NULL, tombstones, rodata, and addresses outside the managed span in
  // two compares before touching the 32 KiB recent/missed caches.
  if (body < g_arc_lowest || body > g_arc_highest) {
    return NULL;
  }
#if defined(__wasm32__)
  if (g_arc_bitmap_enabled)
    return arc_bitmap_contains(body) ? arc_hdr((void *)body) : NULL;
#endif
  uintptr_t *recent = arc_recent(body);
  if (__builtin_expect(*recent == body, 1)) {
    return arc_hdr((void *)body);
  }
  uintptr_t *missed = arc_missed(body);
  if (*missed == body) {
    return NULL;
  }
  if (!arc_find(body)) {
    *missed = body;
    return NULL;
  }
  *recent = body;
  return arc_hdr((void *)body);
}

#endif
