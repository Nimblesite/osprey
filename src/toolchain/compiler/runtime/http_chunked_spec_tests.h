// Spec-driven permutations for the chunked decoder [HTTP-CHUNKED-DECODE],
// included by http_chunked_tests.c (size budget): which Transfer-Encoding
// headers mean chunked (the final coding, empty list elements naming no
// coding), every size at a hex-digit edge with a payload of exactly that many
// bytes, the zero size in every spelling, and bodies in any number of chunks.
#ifndef OSPREY_HTTP_CHUNKED_SPEC_TESTS_H
#define OSPREY_HTTP_CHUNKED_SPEC_TESTS_H

// "A response is chunked when chunked is the final coding of its
// Transfer-Encoding header, compared without case sensitivity. Repeated
// header lines are one list, and an empty list element names no coding, so
// chunked, is chunked and a later line holding only commas changes nothing."
static const struct {
  const char *headers;
  bool chunked;
} FINAL_CODING[] = {
    {"Transfer-Encoding: chunked,\r\n", true},
    {"Transfer-Encoding: chunked,,\r\n", true},
    {"Transfer-Encoding: ,chunked\r\n", true},
    {"Transfer-Encoding: , ,chunked,\r\n", true},
    {"Transfer-Encoding: gzip, chunked,\r\n", true},
    {"Transfer-Encoding: chunked\r\nTransfer-Encoding: ,\r\n", true},
    {"Transfer-Encoding: chunked\r\nTransfer-Encoding: ,,\r\nTransfer-Encoding: \r\n", true},
    {"Transfer-Encoding: ,\r\nTransfer-Encoding: chunked\r\n", true},
    {"Transfer-Encoding: chunked,\r\nTransfer-Encoding: gzip\r\n", false},
    {"Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked, gzip\r\n", false},
    {"Transfer-Encoding: gzip,,\r\n", false},
    {"Transfer-Encoding: chunked\r\nTransfer-Encoding: gzip,\r\n", false},
    {"Transfer-Encoding: gzip,\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: br\r\n", false},
    {"Transfer-Encoding: \r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: \r\n", true},
    {"Transfer-Encoding: identity\r\nTransfer-Encoding: chunked , \t\r\n", true},
};

static void check_final_coding(void) {
  for (size_t i = 0; i < sizeof FINAL_CODING / sizeof FINAL_CODING[0]; i++) {
    assert(http_header_is_chunked(FINAL_CODING[i].headers) == FINAL_CODING[i].chunked);
  }
}

// "A chunk size is one or more hex digits": every edge of one, two, three and
// four digits, each with exactly that many bytes of data, decodes to the data.
static const struct {
  const char *size;
  size_t bytes;
} SIZE_EDGES[] = {
    {"1", 1},   {"f", 15},  {"F", 15},  {"10", 16},  {"1f", 31},  {"20", 32},
    {"fe", 254}, {"Ff", 255}, {"ff", 255}, {"FF", 255}, {"100", 256}, {"fff", 4095},
    {"1000", 4096}, {"7fff", 32767}, {"8000", 32768},
};

static void check_size_edges(void) {
  static char data[32768];
  char *framing = malloc(32768 + 64);
  assert(framing != NULL);
  for (size_t i = 0; i < sizeof data; i++) {
    data[i] = (char)(i * 31 + 7);
  }
  for (size_t i = 0; i < sizeof SIZE_EDGES / sizeof SIZE_EDGES[0]; i++) {
    size_t bytes = SIZE_EDGES[i].bytes;
    int n = snprintf(framing, 32, "%s\r\n", SIZE_EDGES[i].size);
    assert(n > 0);
    memcpy(framing + n, data, bytes);
    memcpy(framing + n + bytes, "\r\n0\r\n\r\n", 7);
    expect_body_n(framing, (size_t)n + bytes + 7, data, bytes);
    // One byte short of the declared size is refused as exceeding what remains,
    // and one byte more is not followed by CRLF.
    expect_decode_refused_n(framing, (size_t)n + bytes + 7 - 8, TOO_BIG);
    framing[n + bytes] = 'X';
    expect_decode_refused_n(framing, (size_t)n + bytes + 7, NO_CRLF);
    framing[n + bytes] = '\r';
  }
  free(framing);
}

// "The body ends with a zero-size chunk, any trailer lines, and a blank line":
// the zero in every spelling, with and without extensions and blanks.
static const char *const ZERO_SIZES[] = {"0", "00", "00000000", "0;ext=1", "0 \t", "0\t;e", "00000000000000000000000000000000"};

static void check_zero_spellings(void) {
  char framing[96];
  for (size_t i = 0; i < sizeof ZERO_SIZES / sizeof ZERO_SIZES[0]; i++) {
    int n = snprintf(framing, sizeof framing, "2\r\nhi\r\n%s\r\n\r\n", ZERO_SIZES[i]);
    assert(n > 0);
    expect_body_n(framing, (size_t)n, "hi", 2);
  }
}

// A body in any number of chunks, around a word and far past it, is the body.
static const size_t CHUNK_COUNTS[] = {1, 2, 3, 7, 31, 32, 33, 100, 1000};

static void check_chunk_counts(void) {
  static char data[4096];
  char *framing = malloc(4096 * 8 + 64);
  assert(framing != NULL);
  for (size_t i = 0; i < sizeof data; i++) {
    data[i] = "a\r\n0;\t"[i % 7];
  }
  for (size_t i = 0; i < sizeof CHUNK_COUNTS / sizeof CHUNK_COUNTS[0]; i++) {
    size_t chunks = CHUNK_COUNTS[i];
    size_t each = sizeof data / chunks;
    size_t at = 0;
    for (size_t c = 0; c < chunks; c++) {
      size_t take = c == chunks - 1 ? sizeof data - each * (chunks - 1) : each;
      at += (size_t)sprintf(framing + at, "%zx\r\n", take);
      memcpy(framing + at, data + each * c, take);
      at += take;
      memcpy(framing + at, "\r\n", 2);
      at += 2;
    }
    memcpy(framing + at, "0\r\n\r\n", 5);
    expect_body_n(framing, at + 5, data, sizeof data);
  }
  free(framing);
}

// The result is terminated: a body holding NUL bytes keeps them and ends at
// the declared length.
static const char *const NUL_BODIES[] = {"he\0lo", "\0", "\0\0\0", "a\0\r\n\0b"};

static void check_nul_bodies(void) {
  char framing[64];
  for (size_t i = 0; i < sizeof NUL_BODIES / sizeof NUL_BODIES[0]; i++) {
    size_t len = i == 3 ? 6 : strlen(NUL_BODIES[i]);
    int n = snprintf(framing, sizeof framing, "%zx\r\n", len);
    assert(n > 0);
    memcpy(framing + n, NUL_BODIES[i], len);
    memcpy(framing + n + len, "\r\n0\r\n\r\n", 7);
    expect_body_n(framing, (size_t)n + len + 7, NUL_BODIES[i], len);
  }
}

// Calling http_chunks_complete with an empty prefix (len == 0) must not
// underflow w->searched to SIZE_MAX and read raw[-1] on the next call (OF-07).
static void check_empty_chunk_walk(void) {
  static const char wire[] = "5\r\nhello\r\n0\r\n\r\n";
  size_t full = sizeof wire - 1;
  char *buf = malloc(full);
  assert(buf != NULL);
  memcpy(buf, wire, full);
  ChunkWalk w = {0};
  size_t frame_end = 0;
  assert(!http_chunks_complete(&w, buf, 0, &frame_end));
  assert(w.searched == 0);
  assert(http_chunks_complete(&w, buf, full, &frame_end));
  assert(frame_end == full);
  ChunkWalk step = {0};
  for (size_t n = 0; n < full; n++) {
    assert(!http_chunks_complete(&step, buf, n, &frame_end));
    assert(step.searched <= n);
  }
  assert(http_chunks_complete(&step, buf, full, &frame_end));
  assert(frame_end == full);
  free(buf);
}

void run_http_chunked_spec_tests(void) {
  check_final_coding();
  check_size_edges();
  check_zero_spellings();
  check_chunk_counts();
  check_nul_bodies();
  check_empty_chunk_walk();
  printf("  ok  chunked spec permutations\n");
}

#endif // OSPREY_HTTP_CHUNKED_SPEC_TESTS_H
