// [MEM-REUSE-RULE] [MEM-REUSE-SAFETY] osp_reuse under the ARC backend
// (memory_arc_reuse.h): the caller's block comes back only when the caller is
// its one owner and it has the layout and size asked for. Every other block
// comes back as a copy that holds each masked child once more, and the old
// block loses exactly the caller's reference.
#include "arc_tests_shared.h"

#define REUSE_BYTES (3 * W)
#define REUSE_SCALAR 41
#define CHILD_WORD 0
#define SCALAR_WORD 1
#define ONE_CHILD OSP_MEM_LAYOUT(OSP_MEM_WORD(CHILD_WORD))
#define ONE_CHILD_DIRECT OSP_MEM_LAYOUT_DIRECT(OSP_MEM_WORD(CHILD_WORD))

static int64_t scalar_of(const void *block) {
  int64_t value; memcpy(&value, (const char *)block + SCALAR_WORD * W, sizeof value); return value;
}

// A block of `meta` whose word 0 owns `child` and whose word 1 is a scalar.
static void *holder(int64_t meta, size_t bytes, void *child) {
  void *block = osp_alloc_tagged((int64_t)bytes, meta);
  CHECK(block != NULL);
  put(block, CHILD_WORD, child);
  put_i64(block, SCALAR_WORD, REUSE_SCALAR);
  return block;
}

// One owner, same layout, same size: the same address, nothing counted.
static void t_reuse_keeps_a_sole_block(int64_t meta) {
  void *child = witness();
  void *block = holder(meta, REUSE_BYTES, child);
  void *kept = osp_reuse(block, (int64_t)REUSE_BYTES, meta);
  CHECK(kept == block);
  CHECK(rc_of(kept) == 1 && rc_of(child) == 1);
  CHECK(load(kept, CHILD_WORD) == child && scalar_of(kept) == REUSE_SCALAR);
  CHECK(meta_of(kept) == meta && size_of(kept) == (uint32_t)REUSE_BYTES);
  osp_release(kept);
}

// A second owner: a copy, and a write to it never shows in the old block.
static void t_reuse_copies_a_shared_block(int64_t meta) {
  void *child = witness();
  void *block = holder(meta, REUSE_BYTES, child);
  osp_retain(block); // the second owner
  void *copy = osp_reuse(block, (int64_t)REUSE_BYTES, meta);
  CHECK(copy != block);
  CHECK(rc_of(block) == 1 && rc_of(copy) == 1); // the caller's reference moved
  CHECK(rc_of(child) == 2);                     // held once more, by the copy
  CHECK(load(copy, CHILD_WORD) == child && scalar_of(copy) == REUSE_SCALAR);
  CHECK(meta_of(copy) == meta && size_of(copy) == (uint32_t)REUSE_BYTES);
  put_i64(copy, SCALAR_WORD, REUSE_SCALAR + 1);
  CHECK(scalar_of(block) == REUSE_SCALAR);
  CHECK(load(block, CHILD_WORD) == child);
  osp_release(copy);
  CHECK(rc_of(child) == 1);
  osp_release(block);
}

// A sole block of another layout word or another size is not the block asked
// for: it is copied under what was asked, and dropped under what it was.
static void t_reuse_copies_another_shape(void) {
  void *child = witness();
  osp_retain(child); // this test's own reference, to read the count after
  void *block = holder(ONE_CHILD, REUSE_BYTES, child);
  void *copy = osp_reuse(block, (int64_t)REUSE_BYTES, ONE_CHILD_DIRECT);
  CHECK(copy != block && meta_of(copy) == ONE_CHILD_DIRECT);
  CHECK(rc_of(child) == 2 && load(copy, CHILD_WORD) == child); // +1 copy, -1 old block
  void *shorter = osp_reuse(copy, (int64_t)(2 * W), ONE_CHILD_DIRECT);
  CHECK(shorter != copy && size_of(shorter) == (uint32_t)(2 * W));
  CHECK(rc_of(child) == 2 && load(shorter, CHILD_WORD) == child);
  CHECK(scalar_of(shorter) == REUSE_SCALAR);
  osp_release(shorter);
  survived(child);
}

// A literal or foreign address has no owner count: copied, and left alone.
static void t_reuse_copies_a_foreign_block(void) {
  void *child = witness();
  void *frame[3] = {child, (void *)(intptr_t)REUSE_SCALAR, NULL};
  void *copy = osp_reuse(frame, (int64_t)sizeof frame, ONE_CHILD);
  CHECK(copy != (void *)frame && rc_of(copy) == 1);
  CHECK(load(copy, CHILD_WORD) == child && rc_of(child) == 2);
  CHECK(frame[CHILD_WORD] == child && (int64_t)(intptr_t)frame[SCALAR_WORD] == REUSE_SCALAR);
  osp_release(copy);
  survived(child);
}

// Opaque bytes hold nothing; an empty masked word holds nothing; a masked
// word past the size asked for is never read.
static void t_reuse_holds_only_what_the_mask_names(void) {
  void *bystander = witness();
  void *raw = holder(OSP_MEM_RAW, REUSE_BYTES, bystander);
  osp_retain(raw);
  void *raw_copy = osp_reuse(raw, (int64_t)REUSE_BYTES, OSP_MEM_RAW);
  CHECK(raw_copy != raw && rc_of(bystander) == 1 && load(raw_copy, CHILD_WORD) == bystander);
  osp_release(raw_copy); osp_release(raw);
  int64_t past = OSP_MEM_LAYOUT(OSP_MEM_WORD(CHILD_WORD) | OSP_MEM_WORD(SCALAR_WORD * W));
  void *narrow = holder(past, 2 * W, NULL);
  put(narrow, SCALAR_WORD, bystander);
  osp_retain(narrow);
  // The copy's block is the one parked here: its stale word 1 names the bystander.
  void *stale = holder(OSP_MEM_RAW, 2 * W, NULL);
  put(stale, SCALAR_WORD, bystander);
  osp_release(stale);
  void *narrow_copy = osp_reuse(narrow, (int64_t)W, past); // one word: word 1 is past it
  CHECK(narrow_copy == stale && load(narrow_copy, SCALAR_WORD) == bystander);
  CHECK(narrow_copy != narrow && load(narrow_copy, CHILD_WORD) == NULL);
  CHECK(rc_of(bystander) == 1);
  osp_release(narrow_copy);
  put(narrow, SCALAR_WORD, NULL);
  osp_release(narrow);
  survived(bystander);
}

// A wanted size past the block's own: the copy has the block's bytes, then zeros, and
// nothing that lies after the block. NULL has no bytes at all.
#define WIDE_BYTES (512 * W)
static void t_reuse_reads_only_the_block(void) {
  void *child = witness();
  int64_t wide = OSP_MEM_LAYOUT(OSP_MEM_WORD(CHILD_WORD) | OSP_MEM_WORD(4 * W));
  unsigned char *after = osp_alloc_tagged_noinit((int64_t)WIDE_BYTES, OSP_MEM_RAW);
  memset(after, 0xA5, WIDE_BYTES);
  osp_release(after); // the copy may be this block again, with its old bytes
  void *copy = osp_reuse(holder(wide, 2 * W, child), (int64_t)WIDE_BYTES, wide);
  CHECK(load(copy, CHILD_WORD) == child && scalar_of(copy) == REUSE_SCALAR && rc_of(child) == 1);
  CHECK(size_of(copy) == (uint32_t)WIDE_BYTES);
  for (size_t at = 2; at < WIDE_BYTES / W; at++) {
    CHECK(load(copy, at) == NULL);
  }
  void *empty = osp_reuse(NULL, (int64_t)REUSE_BYTES, ONE_CHILD);
  CHECK(rc_of(empty) == 1 && load(empty, CHILD_WORD) == NULL && scalar_of(empty) == 0);
  osp_release(empty);
  osp_release(copy);
}

// Every size of a shared record: each byte is copied, none is written past the end, and the old
// block keeps its bytes and its other owner.
#define REUSE_SIZES 80
static void t_reuse_copies_every_size(void) {
  for (size_t bytes = 1; bytes <= REUSE_SIZES; bytes++) {
    unsigned char *block = osp_alloc_tagged((int64_t)bytes, OSP_MEM_RAW);
    for (size_t i = 0; i < bytes; i++) block[i] = (unsigned char)(i + bytes);
    osp_retain(block);
    unsigned char *copy = osp_reuse(block, (int64_t)bytes, OSP_MEM_RAW);
    CHECK(copy != block && size_of(copy) == (uint32_t)bytes && rc_of(copy) == 1 && rc_of(block) == 1);
    CHECK(memcmp(copy, block, bytes) == 0 && copy[0] == (unsigned char)bytes);
    copy[bytes - 1] ^= 1;
    CHECK(block[bytes - 1] == (unsigned char)(2 * bytes - 1));
    osp_release(copy);
    osp_release(block);
  }
}

void t_reuse(void) {
  t_reuse_copies_every_size();
  t_reuse_reads_only_the_block();
  t_reuse_keeps_a_sole_block(ONE_CHILD);
  t_reuse_keeps_a_sole_block(ONE_CHILD_DIRECT);
  t_reuse_keeps_a_sole_block(OSP_MEM_RAW);
  t_reuse_copies_a_shared_block(ONE_CHILD);
  t_reuse_copies_a_shared_block(ONE_CHILD_DIRECT);
  t_reuse_copies_another_shape();
  t_reuse_copies_a_foreign_block();
  t_reuse_holds_only_what_the_mask_names();
}
