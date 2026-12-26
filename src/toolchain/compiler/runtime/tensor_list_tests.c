// Assertion-driven tests for tensor_list.c, `loadTensor` [BUILTIN-FILE-TENSOR]:
// the host loader must satisfy the same safetensors contract as
// `gpuLoadTensor` (tensor_file_tests.h) while building a List<float> and
// linking no GPU unit at all — this suite links tensor_list.c, tensor_file.c,
// list_runtime.c, file_runtime.c (the io_error channel) and memory_gc.c,
// and nothing named gpu_*.
#include <assert.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include "collection_runtime.h"
#include "float_spelling.h"
#include "memory_hooks.h"

OspreyList *osprey_load_tensor(const char *path, const char *name);
OspreyList *osprey_read_file_bytes(const char *path, int64_t offset, int64_t count);
int64_t osprey_write_file_bytes(const char *path, OspreyList *bytes);
int64_t osprey_file_size(const char *path);
const char *osp_io_error(void);
void osp_io_error_clear(void);

static long g_checks = 0;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

#include "tensor_file_tests.h"

// The host list widens every dtype to float [BUILTIN-FILE-TENSOR], so the
// asked-for element width is not part of its contract and is ignored here.
static void *load(const char *path, const char *name, int64_t elem) {
  (void)elem;
  return osprey_load_tensor(path, name);
}

static int64_t length(void *list) {
  return osprey_list_length(list);
}

// The double a List<float> element word holds.
static double at(void *list, int64_t i) {
  CHECK(osprey_list_in_bounds(list, i));
  int64_t word = osprey_list_get(list, i);
  double d;
  memcpy(&d, &word, sizeof d);
  return d;
}

// [GPU-BUFFER-TENSOR] Exercise the shared reader through real safetensors IO.
#define HALF_WORDS 65536
static const char *half_fixture(void) {
  const char header[] = "{\"half\":{\"dtype\":\"F16\",\"shape\":[65536],\"data_offsets\":[0,131072]}}";
  size_t prefix = 8 + strlen(header), count = prefix + 2 * HALF_WORDS;
  unsigned char *image = malloc(count);
  CHECK(image != NULL);
  put_u64(image, (uint64_t)strlen(header));
  memcpy(image + 8, header, strlen(header));
  for (uint32_t bits = 0; bits < HALF_WORDS; bits++) put_u16(image + prefix + 2 * bits, (uint16_t)bits);
  const char *path = temp_file(image, count);
  free(image);
  return path;
}

static void expect_same_float(double actual, double expected) {
  if (isnan(expected)) CHECK(isnan(actual) && signbit(actual) == signbit(expected));
  else CHECK(memcmp(&actual, &expected, sizeof actual) == 0);
}

static void t_half_tensor_matches_numeric_widening(void) {
  const char *path = half_fixture();
  OspreyList *list = osprey_load_tensor(path, "half");
  CHECK(list != NULL && osprey_list_length(list) == HALF_WORDS);
  for (uint32_t bits = 0; bits < HALF_WORDS; bits++) {
    expect_same_float(at(list, bits), (double)osp_f16_to_f32((uint16_t)bits));
  }
  osp_release(list);
  CHECK(unlink(path) == 0);
}

// A List<int> holding `count` values, value i being (i * 31 + seed) & 255, with
// `bad` (when not -1) replacing the element at `at`.
static OspreyList *byte_list(int64_t count, int seed, int64_t at, int64_t bad) {
  OspreyListBuilder *builder = osprey_list_builder_new_of(0);
  for (int64_t i = 0; i < count; i++) {
    osprey_list_builder_push_of(builder, i == at ? bad : (i * 31 + seed) & 255, 0);
  }
  return osprey_list_builder_seal(builder);
}

// [BUILTIN-FILE-WRITE-BYTES] Every length across the 64 KiB buffer boundary
// writes and reads back exactly; an element outside 0..=255 is refused before
// the file is touched; no path, a missing folder and a directory are errors
// naming the operation.
static void t_write_file_bytes(void) {
  const char *path = temp_file((const unsigned char *)"x", 1);
  static const int64_t lengths[] = {0, 1, 2, 65535, 65536, 65537, 70000};
  for (size_t n = 0; n < sizeof lengths / sizeof lengths[0]; n++) {
    OspreyList *bytes = byte_list(lengths[n], (int)n, -1, 0);
    osp_io_error_clear();
    CHECK(osprey_write_file_bytes(path, bytes) == lengths[n]);
    CHECK(osp_io_error() == NULL);
    OspreyList *back = osprey_read_file_bytes(path, 0, lengths[n] + 10);
    CHECK(back != NULL && osprey_list_length(back) == lengths[n]);
    for (int64_t i = 0; back != NULL && i < lengths[n]; i++) {
      CHECK(osprey_list_get(back, i) == osprey_list_get(bytes, i));
    }
    CHECK(osprey_write_file_bytes(path, back) == lengths[n]);
    OspreyList *copy = osprey_read_file_bytes(path, 0, INT64_MAX);
    CHECK(copy != NULL && osprey_list_int_equal(copy, back));
    CHECK(osprey_list_int_equal(copy, bytes));
    osp_release(copy);
    osp_release(back);
    osp_release(bytes);
  }
  static const struct { int64_t count, at, bad; } refused[] = {
      {3, 0, 256}, {3, 2, -1}, {70000, 69999, INT64_MIN}, {1, 0, INT64_MAX},
  };
  for (size_t r = 0; r < sizeof refused / sizeof refused[0]; r++) {
    OspreyList *bytes = byte_list(refused[r].count, 1, refused[r].at, refused[r].bad);
    osp_io_error_clear();
    CHECK(osprey_write_file_bytes(path, bytes) == -1);
    CHECK(strstr(osp_io_error(), "writeFileBytes") != NULL);
    CHECK(strstr(osp_io_error(), "outside 0..255") != NULL);
    OspreyList *kept = osprey_read_file_bytes(path, 0, 100000);
    CHECK(kept != NULL && osprey_list_length(kept) == 70000);
    osp_release(kept);
    osp_release(bytes);
  }
  OspreyList *one = byte_list(1, 0, -1, 0);
  static const char *const failing[] = {NULL, "/nonexistent/osprey/out.bin", "/tmp"};
  for (size_t f = 0; f < sizeof failing / sizeof failing[0]; f++) {
    osp_io_error_clear();
    CHECK(osprey_write_file_bytes(failing[f], one) == -1);
    CHECK(strstr(osp_io_error(), "writeFileBytes") != NULL);
  }
  osp_release(one);
}

// [BUILTIN-FILE-BYTES] Joins preserve packing across an unaligned drop.
// A mixed join widens once, preserving structural equality with ordinary lists.
static void t_byte_views(OspreyList *list, const unsigned char *image) {
  CHECK(memcmp(osprey_list_byte_data(list), image, 1024) == 0);
  OspreyList *view = osprey_list_drop(list, 31);
  CHECK(osprey_list_byte_data(view) == osprey_list_byte_data(list) + 31);
  OspreyList *twice = osprey_list_concat(view, view);
  CHECK(osprey_list_length(twice) == 1986);
  CHECK(memcmp(osprey_list_byte_data(twice) + 993, image + 31, 993) == 0);
  OspreyList *wide = osprey_list_append_of(view, image[31], 0);
  OspreyList *rest = osprey_list_drop(view, 1);
  OspreyList *mixed = osprey_list_concat(wide, rest);
  CHECK(!osprey_list_byte_data(mixed));
  CHECK(osprey_list_int_equal(mixed, twice));
  OspreyList *different = osprey_list_append_of(view, -1, 0);
  CHECK(!osprey_list_int_equal(different, wide));
  osp_release(different);
  CHECK(!osprey_list_int_equal(view, twice));
  CHECK(!osprey_list_int_equal(view, osprey_list_empty()));
  CHECK(osprey_list_int_equal(view, view));
  osp_release(mixed);
  osp_release(rest);
  osp_release(wide);
  osp_release(twice);
  osp_release(view);
}

// [BUILTIN-FILE-BYTES] Bytes come back unsigned and whole through every NUL; a
// count past the end stops at the end; the caller's bad numbers and a missing
// file are errors naming the operation and the subject.
#ifndef _WIN32
/* A pipe is read from its start to its end, and nowhere else. */
static void t_read_pipe_bytes(void) {
  static const unsigned char sent[] = {7, 0, 255, 10};
  for (int64_t offset = 0; offset < 2; offset++) {
    int ends[2];
    char path[32];
    CHECK(pipe(ends) == 0 && write(ends[1], sent, sizeof sent) == (ssize_t)sizeof sent && close(ends[1]) == 0);
    CHECK(snprintf(path, sizeof path, "/dev/fd/%d", ends[0]) > 0);
    osp_io_error_clear();
    OspreyList *got = osprey_read_file_bytes(path, offset, 100);
    CHECK((got != NULL) == (offset == 0) && (osp_io_error() == NULL) == (offset == 0));
    for (size_t i = 0; got != NULL && i < sizeof sent; i++) CHECK(osprey_list_get(got, (int64_t)i) == sent[i]);
    CHECK(got == NULL || osprey_list_length(got) == (int64_t)sizeof sent);
    osp_release(got);
    CHECK(close(ends[0]) == 0);
  }
}
#endif

static void t_read_file_bytes(void) {
#ifndef _WIN32
  /* A character device has no regular-file length hint. Read past two
   * buffer boundaries and verify the byte consumed when probing for EOF. */
  OspreyList *zeros = osprey_read_file_bytes("/dev/zero", 0, 131073);
  CHECK(zeros != NULL && osprey_list_length(zeros) == 131073);
  CHECK(osprey_list_get(zeros, 65536) == 0 && osprey_list_get(zeros, 131072) == 0);
  osp_release(zeros);
  t_read_pipe_bytes();
#endif
  unsigned char image[1024];
  for (size_t i = 0; i < sizeof image; i++) image[i] = (unsigned char)(i * 7);
  image[0] = 0;
  image[1] = 255;
  const char *path = temp_file(image, sizeof image);
  static const struct { int64_t offset, count, expected; } spans[] = {
      {0, 1024, 1024}, {0, 1, 1}, {1, 1, 1}, {1000, 24, 24}, {1000, 100, 24}, {1023, 5, 1}, {1024, 5, 0}, {5000, 5, 0}, {7, 0, 0},
  };
  for (size_t s = 0; s < sizeof spans / sizeof spans[0]; s++) {
    osp_io_error_clear();
    OspreyList *list = osprey_read_file_bytes(path, spans[s].offset, spans[s].count);
    CHECK(list != NULL);
    CHECK(osp_io_error() == NULL);
    CHECK(osprey_list_length(list) == spans[s].expected);
    if (s == 0) t_byte_views(list, image);
    if (spans[s].expected > 0) {
      OspreyListCursor cursor = {0};
      int64_t word = -1;
      CHECK(osprey_list_read_chunk(list, 0, &word, &cursor));
      CHECK(word == image[spans[s].offset]);
      /* The cursor covers the whole span, one byte to an element. */
      CHECK(cursor.packed == 1 && cursor.from == 0 && cursor.count == spans[s].expected);
      const unsigned char *bytes = (const unsigned char *)(const void *)cursor.slots;
      for (int64_t i = 0; i < cursor.count; i++) CHECK(bytes[i] == image[spans[s].offset + i]);
    }
    for (int64_t i = 0; i < spans[s].expected; i++) {
      CHECK(osprey_list_get(list, i) == image[spans[s].offset + i]);
    }
    osp_release(list);
  }
  static const struct { int64_t offset, count; const char *reason; } refused[] = {
      {-1, 1, "a negative offset"}, {INT64_MIN, 1, "a negative offset"}, {0, -1, "a negative byte count"}, {0, INT64_MIN, "a negative byte count"},
  };
  for (size_t r = 0; r < sizeof refused / sizeof refused[0]; r++) {
    osp_io_error_clear();
    CHECK(osprey_read_file_bytes(path, refused[r].offset, refused[r].count) == NULL);
    CHECK(strstr(osp_io_error(), "readFileBytes") != NULL);
    CHECK(strstr(osp_io_error(), refused[r].reason) != NULL);
  }
  osp_io_error_clear();
  CHECK(osprey_read_file_bytes("/nonexistent/osprey/weights.bin", 0, 1) == NULL);
  CHECK(strstr(osp_io_error(), "readFileBytes: /nonexistent/osprey/weights.bin: ") != NULL);
  osp_io_error_clear();
  CHECK(osprey_read_file_bytes(NULL, 0, 1) == NULL);
  CHECK(strstr(osp_io_error(), "readFileBytes") != NULL);
  osp_io_error_clear();
  CHECK(osprey_read_file_bytes("/tmp", 0, 1) == NULL);
  CHECK(strstr(osp_io_error(), "readFileBytes: /tmp: ") != NULL);
  // [BUILTIN-FILE-SIZE] The length `stat` reports, and -1 with the reason for
  // a missing path, no path, and a directory.
  osp_io_error_clear();
  CHECK(osprey_file_size(path) == (int64_t)sizeof image);
  CHECK(osp_io_error() == NULL);
  osp_io_error_clear();
  CHECK(osprey_file_size("/nonexistent/osprey/weights.bin") == -1);
  CHECK(strstr(osp_io_error(), "fileSize: /nonexistent/osprey/weights.bin: ") != NULL);
  osp_io_error_clear();
  CHECK(osprey_file_size(NULL) == -1);
  CHECK(strstr(osp_io_error(), "fileSize") != NULL);
  osp_io_error_clear();
  CHECK(osprey_file_size("/tmp") == -1);
  CHECK(strstr(osp_io_error(), "not a regular file") != NULL);
  (void)remove(path);
}

int main(void) {
  t_tensor_loader(&(TensorLoader){"loadTensor", load, length, at});
  t_read_file_bytes();
  t_write_file_bytes();
  t_half_tensor_matches_numeric_widening();
  printf("[ok] tensor_list: %ld assertions\n", g_checks);
  return 0;
}
