/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [GC-ARC-PERCEUS] The ARC backend's decisions on a block's count. The
runtime's build writes `arc_count.h` from this file and `memory_arc.c` runs those functions; it has no count
arithmetic of its own. `ArcCountProofs.lean` is about what they answer for every count.

C widens the header's 32-bit count, asks, and stores the answer back. Not proved: that load and store, which
block they are done on, the registry, the reclaim and the lock.
-/

namespace runtime.ArcCount

/-- Whether the count is counted at all: parked (0) and immortal (below 0) blocks are left alone. -/
def counted (rc : Int64) : Bool := 0 < rc

/-- The count after one more owner; the largest count turns the block immortal. -/
def dup (rc : Int64) : Int64 :=
  if rc <= 0 then rc else if rc == 2147483647 then -1 else rc + 1

/-- The count after an owner lets go. -/
def drop (rc : Int64) : Int64 :=
  if rc <= 0 then rc else rc - 1

/-- Whether this drop was the last owner's: the caller reclaims the block. -/
def frees (rc : Int64) : Bool := rc == 1

/-- [MEM-REUSE-RULE] Whether a new value may be written into a block in place of the old one: the caller is its
    only owner, and the block has the layout word and the size that the new value needs. `rc`, `layout` and `size`
    are the block's header; `wantedLayout` and `wantedSize` are the new value's. -/
def reusable (rc : Int64) (layout : Int64) (size : Int64) (wantedLayout : Int64) (wantedSize : Int64) : Bool :=
  rc == 1 && layout == wantedLayout && size == wantedSize

end runtime.ArcCount
