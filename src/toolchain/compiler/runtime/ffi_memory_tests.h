// [FFI-CHECKED-MEMORY] A query writes an enum, an offset and a borrowed
// array. C owns the latter and fills the two cells before Osprey reads them.
static void t_ffi_memory(void) {
  struct Capture { int32_t id; uint16_t pattern, count; void *node; };
  uint32_t offset = UINT32_MAX, zero = 0, got = 0;
  void *cell = osp_ffi_allocate(1, sizeof offset, &zero);
  CHECK(cell != NULL);
  memcpy(cell, &offset, sizeof offset);
  CHECK(osp_ffi_read(cell, 0, sizeof got, &got) && got == offset);
  struct Capture captures[] = {{-8, 3, 0, NULL}, {4, 9, UINT16_MAX, cell}}, out = {0};
  CHECK(osp_ffi_borrow(captures, 2, 1, sizeof out, &out));
  CHECK(out.id == 4 && out.pattern == 9 && out.count == UINT16_MAX && out.node == cell);
  CHECK(!osp_ffi_read(captures, 0, sizeof out, &out));
  CHECK(!osp_ffi_write(captures, 0, sizeof out, &out));
  CHECK(osprey_ffi_free(captures) < 0);
  void *array = osp_ffi_allocate(2, sizeof out, &out);
  CHECK(array != NULL && osp_ffi_write(array, 1, sizeof out, &captures[0]));
  CHECK(osp_ffi_read(array, 1, sizeof out, &out) && out.id == -8);
  CHECK(osp_ffi_read(array, 0, sizeof out, &out) && out.id == 4);
  CHECK(!osp_ffi_borrow(array, 3, 2, sizeof out, &out));
  CHECK(!osp_ffi_write(array, 2, sizeof out, &out));
  CHECK(!osp_ffi_read(cell, 0, sizeof out, &out));
  CHECK(!osp_ffi_read(array, -1, sizeof out, &out));
  CHECK(!osp_ffi_borrow(NULL, 1, 0, sizeof out, &out));
  CHECK(!osp_ffi_borrow(captures, 1, 1, sizeof out, &out));
  CHECK(!osp_ffi_borrow(captures, 2, -1, sizeof out, &out));
  CHECK(!osp_ffi_borrow(captures, INT64_MAX, 0, sizeof out, &out));
  CHECK(!osp_ffi_borrow(osprey_ffi_transient(), 1, 0, 1, &out));
  CHECK(!osp_ffi_allocate(0, 4, &got) && !osp_ffi_allocate(1, -1, &got));
  CHECK(osp_ffi_valid_span(3, 7, 21) && !osp_ffi_valid_span(3, 7, 20));
  CHECK(osp_ffi_valid_span(INT64_MAX, 1, INT64_MAX));
  CHECK(!osp_ffi_valid_span(INT64_MAX, 2, INT64_MAX));
  CHECK(!osp_ffi_allocate(-1, 4, &got) && !osp_ffi_allocate(1, 0, &got));
  CHECK(!osp_ffi_allocate(INT64_MAX, 4, &got) && !osp_ffi_allocate(1, 4, NULL));
  CHECK(osprey_ffi_free(cell) == 0);
  CHECK(osprey_ffi_free(array) == 0);
}
