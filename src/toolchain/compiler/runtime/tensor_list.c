// `loadTensor` [BUILTIN-FILE-TENSOR]: one safetensors tensor read by the
// shared reader (tensor_file.h) straight into a host List<float>. No GpuBuffer
// and no osprey_gpu_* symbol exists on this path, so a program that loads its
// weights here links nothing of the GPU surface.

// Expose fseeko in strict C11 builds that do not enable GNU extensions.
#if !defined(_GNU_SOURCE) && !defined(_POSIX_C_SOURCE)
#define _POSIX_C_SOURCE 200809L
#endif

#include "collection_runtime.h"
#include "io_error.h"
#include "memory_hooks.h"
#include "tensor_file.h"

#include <errno.h>
#include <stdio.h>
#include <sys/stat.h>
#include <string.h>

static const char OP_LOAD_TENSOR[] = "loadTensor";
static const char OP_READ_BYTES[] = "readFileBytes";
static const char OP_FILE_SIZE[] = "fileSize";
static const char OP_WRITE_BYTES[] = "writeFileBytes";

// The reader's sink context: the span names the stored format.
typedef struct {
  OspreyListBuilder *builder;
  OspTensorSpan span;
} ListLoad;

// Push each element's widened value as the IEEE-754 word a List<float>
// element holds: the reader hands the STORED bytes [GPU-BUFFER-ELEM], and the
// one widening definition is osp_tensor_widen's.
static void into_list(void *ctx, const unsigned char *bytes, size_t n) {
  const OspTensorSpan *span = &((ListLoad *)ctx)->span;
  for (size_t i = 0; i < n; i++) {
    double value = osp_tensor_widen(span->dtype, bytes + i * osp_tensor_width(span->dtype));
    int64_t word;
    memcpy(&word, &value, sizeof word);
    osprey_list_builder_push_of(((ListLoad *)ctx)->builder, word, 0);
  }
}

// One tensor out of a safetensors file as a List<float>, or NULL with the
// reason recorded. A list built before a failed read is released, so a NULL
// result owes the memory backend nothing.
OspreyList *osprey_load_tensor(const char *path, const char *name) {
  OspTensorSpan span;
  if (!osp_tensor_locate(OP_LOAD_TENSOR, path, name, &span)) {
    return NULL;
  }
  ListLoad load = {osprey_list_builder_new_of(0), span};
  int read = osp_tensor_read(OP_LOAD_TENSOR, path, &span, into_list, &load);
  OspreyList *list = osprey_list_builder_seal(load.builder);
  if (!read) {
    osp_release(list);
    return NULL;
  }
  return list;
}

// The size is a hint only. Files may shrink or grow between stat and fread.
// Never reserve a caller's unbounded count against a tiny file.
static size_t byte_hint(const char *path, int64_t offset, int64_t count) {
  struct stat info;
  int64_t size = 65536;
  if (stat(path, &info) == 0 && S_ISREG(info.st_mode) && info.st_size > offset) {
    size = info.st_size - offset;
  }
  if (size > count) size = count;
  return (uint64_t)size > SIZE_MAX ? 65536 : (size_t)size;
}

// Replacing a private buffer also discards any unused bytes after a short read.
static OspreyList *resize_bytes(OspreyList *old, unsigned char **data, size_t size, size_t used) {
  const unsigned char *prior = *data;
  OspreyList *next = osprey_list_byte_buffer(size, data);
  if (used) memcpy(*data, prior, used);
  osp_release(old);
  return next;
}

static OspreyList *read_packed(FILE *file, size_t capacity, int64_t count, int *failure) {
  unsigned char *data;
  OspreyList *bytes = osprey_list_byte_buffer(capacity, &data);
  size_t used = 0;
  while ((int64_t)used < count) {
    size_t got = fread(data + used, 1, capacity - used, file);
    used += got;
    if (ferror(file)) { *failure = errno ? errno : EIO; break; }
    if (used < capacity || (int64_t)used == count) break;
    int extra = fgetc(file);
    if (extra == EOF) {
      if (ferror(file)) *failure = errno ? errno : EIO;
      break;
    }
    if (capacity > (size_t)INT64_MAX / 2) { *failure = ENOMEM; break; }
    capacity = (uint64_t)count < capacity * 2 ? (size_t)count : capacity * 2;
    bytes = resize_bytes(bytes, &data, capacity, used);
    data[used++] = (unsigned char)extra;
  }
  return used == capacity || *failure ? bytes : resize_bytes(bytes, &data, used, used);
}

// [BUILTIN-FILE-BYTES] At most `count` bytes of `path` from byte `offset` as a
// List<int> of 0..=255, read as binary so a NUL is one more byte. The list is
// shorter than `count` only because the file ended; a read error is NULL with
// the reason, never a shorter list.
OspreyList *osprey_read_file_bytes(const char *path, int64_t offset, int64_t count) {
  const char *refusal = offset < 0 ? "a negative offset" : count < 0 ? "a negative byte count" : NULL;
  if (refusal != NULL || path == NULL) {
    osp_io_error_text(OP_READ_BYTES, path, refusal ? refusal : "no path");
    return NULL;
  }
  FILE *file = fopen(path, "rb");
  if (file == NULL) {
    osp_io_error_set(OP_READ_BYTES, path, errno);
    return NULL;
  }
  // What another program sends cannot be sought in, and from the start it need not be.
  int failure = offset > 0 && fseeko(file, (off_t)offset, SEEK_SET) != 0 ? errno : 0;
  OspreyList *list = failure ? NULL : read_packed(file, byte_hint(path, offset, count), count, &failure);
  (void)fclose(file);
  if (failure != 0) {
    osp_release(list);
    osp_io_error_set(OP_READ_BYTES, path, failure);
    return NULL;
  }
  return list;
}

// [BUILTIN-FILE-SIZE] The byte length of the regular file at `path`, from
// `stat`, as a non-negative count. A path that cannot be stated or that is
// not a regular file (a directory, FIFO or device has no length a reader can
// trust) is -1 with the reason recorded, never a guessed size.
int64_t osprey_file_size(const char *path) {
  if (path == NULL) {
    osp_io_error_text(OP_FILE_SIZE, path, "no path");
    return -1;
  }
  struct stat info;
  if (stat(path, &info) != 0) {
    osp_io_error_set(OP_FILE_SIZE, path, errno);
    return -1;
  }
  if (!S_ISREG(info.st_mode)) {
    osp_io_error_text(OP_FILE_SIZE, path, "not a regular file");
    return -1;
  }
  return (int64_t)info.st_size;
}

// The index of the first element of `bytes` outside 0..=255, or -1 when every
// element is a byte.
// The elements from `i` on that lie next to each other: how many, and where.
static int64_t run_from(OspreyList *list, int64_t i, const int64_t **slots) {
  int64_t first = 0;
  OspreyListCursor at = {0};
  if (!osprey_list_read_chunk(list, i, &first, &at)) return 0;
  *slots = &at.slots[i - at.from];
  return at.from + at.count - i;
}

static int64_t first_non_byte(OspreyList *bytes, int64_t length) {
  if (osprey_list_byte_data(bytes)) return -1;
  const int64_t *slots = NULL;
  for (int64_t i = 0, run = 0; i < length; i += run) {
    run = run_from(bytes, i, &slots);
    if (run <= 0) return i;
    uint64_t seen = 0;
    for (int64_t k = 0; k < run; k++) {
      seen |= (uint64_t)slots[k];
    }
    if (seen <= 255) continue;
    for (int64_t k = 0; k < run; k++) {
      if ((uint64_t)slots[k] > 255) return i + k;
    }
  }
  return -1;
}

// Writes the elements of `bytes` up to 64 KiB at a time; 0 or the errno of the
// first failed write.
static int write_byte_list(FILE *file, OspreyList *bytes, int64_t length) {
  const unsigned char *data = osprey_list_byte_data(bytes);
  if (data) return fwrite(data, 1, (size_t)length, file) == (size_t)length ? 0 : (errno ? errno : EIO);
  unsigned char chunk[65536];
  const int64_t *slots = NULL;
  for (int64_t i = 0, run = 0; i < length; i += run) {
    run = run_from(bytes, i, &slots);
    if (run <= 0) return EIO;
    run = run < (int64_t)sizeof chunk ? run : (int64_t)sizeof chunk;
    for (int64_t k = 0; k < run; k++) {
      chunk[k] = (unsigned char)slots[k];
    }
    if (fwrite(chunk, 1, (size_t)run, file) != (size_t)run) {
      return errno != 0 ? errno : EIO;
    }
  }
  return 0;
}

// Records why `bytes` cannot be written: no path, or the first element that
// is not a byte. Answers -1 for the caller to return.
static int64_t refuse_write_bytes(const char *path, OspreyList *bytes, int64_t bad) {
  char reason[96] = "no path";
  if (path != NULL) {
    (void)snprintf(reason, sizeof reason, "element %lld is %lld, outside 0..255", (long long)bad,
                   (long long)osprey_list_get(bytes, bad));
  }
  osp_io_error_text(OP_WRITE_BYTES, path, reason);
  return -1;
}

// [BUILTIN-FILE-WRITE-BYTES] Writes `bytes`, each 0..=255, to `path` as binary,
// replacing any file there, and answers how many were written. An element
// outside 0..=255 is refused before the file is opened, so nothing on disk
// changes; an I/O failure is -1 with the reason, never a partial success.
int64_t osprey_write_file_bytes(const char *path, OspreyList *bytes) {
  int64_t length = bytes == NULL ? 0 : osprey_list_length(bytes);
  int64_t bad = first_non_byte(bytes, length);
  if (path == NULL || bad >= 0) {
    return refuse_write_bytes(path, bytes, bad);
  }
  FILE *file = fopen(path, "wb");
  if (file == NULL) {
    osp_io_error_set(OP_WRITE_BYTES, path, errno);
    return -1;
  }
  int failure = write_byte_list(file, bytes, length);
  if (fclose(file) != 0 && failure == 0) {
    failure = errno != 0 ? errno : EIO;
  }
  if (failure != 0) {
    osp_io_error_set(OP_WRITE_BYTES, path, failure);
    return -1;
  }
  return length;
}
