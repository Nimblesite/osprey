// The server's echo against the live loopback connection: escaped texts,
// what the JSON quoting escapes, and the text it cannot quote, so the
// echo's claim (#414) is checked where the connection is made. Split from
// websocket_runtime_tests.c so that TU stays under the repo size budget.
#ifndef OSPREY_WEBSOCKET_ECHO_TESTS_H
#define OSPREY_WEBSOCKET_ECHO_TESTS_H

#define WS_ECHO_CONTROL_TEXT 6000

// Fills `sent` with `length` copies of `byte` and `escaped` with as many copies
// of `spelling`, the way the echo's JSON quoting writes that byte.
static void ws_echo_fill(char *sent, char *escaped, char byte, const char *spelling, size_t length) {
  size_t width = strlen(spelling);
  memset(sent, byte, length);
  sent[length] = '\0';
  for (size_t i = 0; i < length; i++) {
    memcpy(escaped + width * i, spelling, width);
  }
  escaped[width * length] = '\0';
}

static void test_echo_delivers_escaped_texts(int fd) {
  static char sent[WS_ECHO_CONTROL_TEXT + 1];
  static char escaped[6 * WS_ECHO_CONTROL_TEXT + 1];
  const size_t lengths[] = {1, 10, 100, 1000, WS_ECHO_CONTROL_TEXT};
  for (size_t at = 0; at < sizeof lengths / sizeof lengths[0]; at++) {
    size_t length = lengths[at];
    ws_echo_fill(sent, escaped, '\x01', "\\u0001", length);
    ws_expect_exact_echo(fd, sent, escaped);
  }
  ws_echo_fill(sent, escaped, '"', "\\\"", WS_ECHO_CONTROL_TEXT);
  ws_expect_exact_echo(fd, sent, escaped);
}

static void test_echo_escapes_what_it_quotes(int fd) {
  ws_expect_exact_echo(fd, "a\"b", "a\\\"b");
  ws_expect_exact_echo(fd, "\",\"admin\":true,\"x\":\"", "\\\",\\\"admin\\\":true,\\\"x\\\":\\\"");
  ws_expect_exact_echo(fd, "back\\slash", "back\\\\slash");
  ws_expect_exact_echo(fd, "tab\tnew\nline\x01\x1b[31m", "tab\\tnew\\nline\\u0001\\u001b[31m");
  ws_expect_exact_echo(fd, "caf\xc3\xa9 / \xe2\x9c\x93", "caf\xc3\xa9 / \xe2\x9c\x93");
  char longest[WS_MASKED_TEXT_MAX + 1];
  memset(longest, 'x', WS_MASKED_TEXT_MAX);
  longest[WS_MASKED_TEXT_MAX] = '\0';
  ws_expect_exact_echo(fd, longest, longest); // past the old 1 KiB reply buffer and the 4 KiB frame
  test_echo_delivers_escaped_texts(fd);
}

// A text frame that is not UTF-8 cannot be quoted: the server closes rather
// than send a reply that is not JSON.
static void test_echo_refuses_what_it_cannot_quote(void) {
  int fd = ws_upgrade_handshake();
  ws_expect_text(fd, "\"type\":\"welcome\"", NULL, NULL);
  ws_send_masked_text(fd, "bad \xff byte");
  ws_expect_peer_close(fd);
  close(fd);
}

#endif // OSPREY_WEBSOCKET_ECHO_TESTS_H
