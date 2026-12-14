// Spec-driven permutations for RFC 6455 framing [BUILTIN-WEBSOCKET-FRAMING],
// included by websocket_frames_tests.c (size budget): every close status a
// peer may or may not send, every length field not in its shortest form, the
// limit's edges, text payloads that are not UTF-8, the size limit at exactly
// its bound, messages in any number of fragments, and ping payloads of every
// size up to the control bound.
#ifndef OSPREY_WEBSOCKET_FRAMES_SPEC_TESTS_H
#define OSPREY_WEBSOCKET_FRAMES_SPEC_TESTS_H

// "A close frame is answered with the same status code ... A one-byte close
// payload, or a status code a peer may not send, closes with 1002": the
// defined codes (1000-1003, 1007-1014) and the registered and private ranges
// (3000-4999) are echoed; everything else is refused with 1002.
static const struct {
  int code;
  bool allowed;
} CLOSE_CODES[] = {
    {0, false},    {1, false},    {999, false},  {1000, true},  {1001, true},  {1002, true},
    {1003, true},  {1004, false}, {1005, false}, {1006, false}, {1007, true},  {1008, true},
    {1009, true},  {1010, true},  {1011, true},  {1012, true},  {1013, true},  {1014, true},
    {1015, false}, {1016, false}, {2999, false}, {3000, true},  {3999, true},  {4000, true},
    {4999, true},  {5000, false}, {65535, false},
};

static void check_close_codes(void) {
  for (size_t i = 0; i < sizeof CLOSE_CODES / sizeof CLOSE_CODES[0]; i++) {
    int fd = ws_upgraded_client(FRAMES_PORT);
    unsigned char body[2] = {(unsigned char)(CLOSE_CODES[i].code >> 8), (unsigned char)(CLOSE_CODES[i].code & 0xFF)};
    send_frame(fd, FIN | OP_CLOSE, (const char *)body, 2, true);
    expect_close(fd, CLOSE_CODES[i].allowed ? CLOSE_CODES[i].code : 1002);
  }
}

// "It refuses ... lengths not in their shortest form": a 16-bit field below
// 126, and a 64-bit field at or below 65535, however they are spelled.
typedef struct {
  unsigned char bytes[10];
  size_t len;
  int64_t result;
} SpecHeader;

static const SpecHeader NON_MINIMAL[] = {
    {{FIN | OP_TEXT, 126, 0, 0}, 4, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 126, 0, 5}, 4, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 126, 0, 125}, 4, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 127, 0, 0, 0, 0, 0, 0, 0, 125}, 10, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 127, 0, 0, 0, 0, 0, 0, 0, 126}, 10, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 127, 0, 0, 0, 0, 0, 0, 255, 255}, 10, WS_FRAME_INVALID},
    {{FIN | OP_TEXT, 127, 0, 0, 0, 0, 0, 1, 0, 0}, 10, WS_FRAME_PARTIAL}, // 65536: minimal, at the limit, so a frame being read
    {{FIN | OP_TEXT, 127, 0, 0, 0, 0, 0, 1, 0, 1}, 10, WS_FRAME_TOO_BIG}, // 65537: minimal, past the limit
};

static void check_non_minimal_lengths(void) {
  for (size_t i = 0; i < sizeof NON_MINIMAL / sizeof NON_MINIMAL[0]; i++) {
    expect_parse_result(NON_MINIMAL[i].bytes, NON_MINIMAL[i].len, NON_MINIMAL[i].result);
  }
}

// "The limit is inclusive": a payload at the limit is taken whole (the frame's
// size), one byte past it is too big, at every length form's edge.
static const struct {
  size_t len;
  size_t limit;
  int64_t result;
} LIMIT_CASES[] = {
    {0, 0, 2},  {1, 0, WS_FRAME_TOO_BIG}, {1, 1, 3},  {2, 1, WS_FRAME_TOO_BIG}, {125, 125, 127},
    {126, 125, WS_FRAME_TOO_BIG}, {126, 126, 130}, {127, 127, 131}, {65535, 65535, 65539}, {65535, 65534, WS_FRAME_TOO_BIG},
};

static void check_limit_edges(void) {
  static char payload[65535];
  static unsigned char frame[65535 + 14];
  for (size_t i = 0; i < sizeof payload; i++) {
    payload[i] = (char)(i * 3);
  }
  for (size_t i = 0; i < sizeof LIMIT_CASES / sizeof LIMIT_CASES[0]; i++) {
    WsFrame parsed = {0};
    size_t size = build_frame(frame, FIN | OP_TEXT, payload, LIMIT_CASES[i].len, false);
    int64_t taken = parse_websocket_frame((const char *)frame, size, LIMIT_CASES[i].limit, &parsed);
    assert(taken == LIMIT_CASES[i].result);
    if (taken > 0) {
      assert(parsed.payload_len == LIMIT_CASES[i].len && memcmp(parsed.payload, payload, parsed.payload_len) == 0);
    }
    assert(parsed.payload == NULL || taken > 0);
    free(parsed.payload);
  }
}

// "Text payloads are not checked for valid UTF-8": the parser takes a lone
// continuation byte, a truncated sequence, an overlong form, a surrogate, a
// code point past U+10FFFF, a UTF-16 marker and an embedded NUL as text, and
// hands back every byte unchanged. (What a server does with such text when it
// quotes it for an echo is the echo's business, not the frame parser's.)
static const struct {
  const char *bytes;
  size_t len;
} NOT_UTF8[] = {
    {"\x80", 1}, {"\xc3", 1}, {"\xc3\x28", 2}, {"\xc0\xaf", 2}, {"\xed\xa0\x80", 3},
    {"\xf4\x90\x80\x80", 4}, {"\xfe\xff\xfd", 3}, {"a\xff" "b", 3}, {"\xe2\x82", 2}, {"\xf0\x9f", 2},
    {"nul\0byte", 8},
};

static void check_text_need_not_be_utf8(void) {
  unsigned char frame[64];
  for (size_t i = 0; i < sizeof NOT_UTF8 / sizeof NOT_UTF8[0]; i++) {
    for (int masked = 0; masked <= 1; masked++) {
      expect_parsed(frame, build_frame(frame, FIN | OP_TEXT, NOT_UTF8[i].bytes, NOT_UTF8[i].len, masked),
                    FIN | OP_TEXT, NOT_UTF8[i].bytes, NOT_UTF8[i].len, masked);
    }
  }
}

// The echo of `text` (`len` bytes), by its first 24 bytes: the whole message came back.
static void expect_echo_of(int fd, const char *text, size_t len) {
  char needle[96];
  char head[25];
  memcpy(head, text, len < 24 ? len : 24);
  head[len < 24 ? len : 24] = '\0';
  snprintf(needle, sizeof needle, "{\"type\":\"echo\",\"original\":\"%s", head);
  char *echo = ws_read_text_frame(fd);
  assert(strncmp(echo, needle, strlen(needle)) == 0);
  free(echo);
}

// "a frame, or a message assembled from fragments, over 16384 bytes closes
// with 1009": exactly 16384 bytes, as one frame and as fragments, is a message.
enum { AT_THE_LIMIT = 16384 };

static void check_the_size_limit_is_exclusive(void) {
  static char text[AT_THE_LIMIT];
  static const int64_t SPLITS[] = {8192, 4096, 1, 16383};
  memset(text, 'm', sizeof text);
  int fd = ws_upgraded_client(FRAMES_PORT);
  send_frame(fd, FIN | OP_TEXT, text, AT_THE_LIMIT, true);
  expect_echo_of(fd, text, AT_THE_LIMIT);
  for (size_t i = 0; i < sizeof SPLITS / sizeof SPLITS[0]; i++) {
    int64_t first = SPLITS[i];
    send_frame(fd, OP_TEXT, text, (size_t)first, true);
    send_frame(fd, FIN | OP_CONT, text, AT_THE_LIMIT - (size_t)first, true);
    expect_echo_of(fd, text, AT_THE_LIMIT);
  }
  close(fd);
}

// "a text message sent in fragments is delivered once, whole": any number of
// fragments, each a byte or a run, with the ping between them answered first.
static const int64_t FRAGMENT_COUNTS[] = {2, 3, 7, 33, 64};

static void check_fragment_counts(void) {
  static char text[200];
  memset(text, 'f', sizeof text);
  for (size_t i = 0; i < sizeof FRAGMENT_COUNTS / sizeof FRAGMENT_COUNTS[0]; i++) {
    int fd = ws_upgraded_client(FRAMES_PORT);
    int64_t count = FRAGMENT_COUNTS[i];
    size_t each = sizeof text / (size_t)count;
    for (int64_t f = 0; f < count; f++) {
      unsigned char first = (unsigned char)((f == 0 ? OP_TEXT : OP_CONT) | (f == count - 1 ? FIN : 0));
      size_t len = f == count - 1 ? sizeof text - each * (size_t)(count - 1) : each;
      send_frame(fd, first, text, len, true);
      if (f == 0) {
        send_frame(fd, FIN | OP_PING, "mid", 3, true);
      }
    }
    expect_frame(fd, OP_PONG, "mid", 3);
    expect_echo_of(fd, text, sizeof text);
    close(fd);
  }
}

// "a ping is answered with a pong carrying the same payload": one byte, a run,
// and the last two sizes the control bound allows.
static const size_t PING_SIZES[] = {1, 2, 64, 124, 125};

static void check_ping_sizes(void) {
  static char payload[125];
  memset(payload, 'q', sizeof payload);
  int fd = ws_upgraded_client(FRAMES_PORT);
  for (size_t i = 0; i < sizeof PING_SIZES / sizeof PING_SIZES[0]; i++) {
    send_frame(fd, FIN | OP_PING, payload, PING_SIZES[i], true);
    expect_frame(fd, OP_PONG, payload, PING_SIZES[i]);
  }
  close(fd);
}

void run_websocket_frames_spec_tests(void) {
  check_non_minimal_lengths();
  check_limit_edges();
  check_close_codes();
  check_text_need_not_be_utf8();
  check_the_size_limit_is_exclusive();
  check_fragment_counts();
  check_ping_sizes();
  printf("  ok  websocket frames spec permutations\n");
}

#endif // OSPREY_WEBSOCKET_FRAMES_SPEC_TESTS_H
