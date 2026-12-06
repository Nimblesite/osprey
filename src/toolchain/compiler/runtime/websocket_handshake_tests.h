// The handshake reader against the live server: every spelling the RFCs
// allow a field (#434), every look-alike that is refused with 400, and the
// request-line shapes that are not fields. Split from websocket_runtime_tests.c
// so that TU stays under the repo size budget; included by it at the point
// its helpers are in scope, and run from test_non_websocket_connections.
#ifndef OSPREY_WEBSOCKET_HANDSHAKE_TESTS_H
#define OSPREY_WEBSOCKET_HANDSHAKE_TESTS_H

// The handshake fields as the RFCs allow them to be spelled (#434): RFC 9110
// 5.1 reads a field name in any case and 5.5 trims a value's blanks; RFC 6455
// 4.2.1 wants `Upgrade` to list `websocket` and `Connection` to list the token
// `Upgrade`, in any case and among any others.
static const char *const WS_UPGRADE_SPELLINGS[] = {"Upgrade: websocket", "upgrade: websocket",
                                                   "UPGRADE: WEBSOCKET", "uPgRaDe: wEbSoCkEt"};
static const char *const WS_CONNECTION_SPELLINGS[] = {
    "Connection: Upgrade",             "Connection: upgrade",
    "connection: keep-alive, Upgrade", "CONNECTION: KEEP-ALIVE, UPGRADE",
    "Connection:\tupgrade  ",          "Connection: keep-alive,upgrade"};
static const char *const WS_KEY_SPELLINGS[] = {
    WS_SAMPLE_KEY_LINE, "sec-websocket-key: " WS_SAMPLE_KEY "\r\n",
    "SEC-WEBSOCKET-KEY: " WS_SAMPLE_KEY "\r\n", "Sec-WebSocket-Key:   " WS_SAMPLE_KEY "\r\n"};
#define WS_SPELLINGS(list) (sizeof(list) / sizeof((list)[0]))

// Every combination of those spellings is a handshake, answered with the same
// accept token for the same key and then served.
static void test_handshake_spellings(void) {
  char fields[512], headers[1024];
  for (size_t u = 0; u < WS_SPELLINGS(WS_UPGRADE_SPELLINGS); u++) {
    for (size_t c = 0; c < WS_SPELLINGS(WS_CONNECTION_SPELLINGS); c++) {
      for (size_t k = 0; k < WS_SPELLINGS(WS_KEY_SPELLINGS); k++) {
        snprintf(fields, sizeof(fields), "%s\r\n%s\r\n%s", WS_UPGRADE_SPELLINGS[u],
                 WS_CONNECTION_SPELLINGS[c], WS_KEY_SPELLINGS[k]);
        int fd = ws_raw_connect(WS_LIVE_PORT);
        ws_send_upgrade_fields(fd, fields);
        assert(ws_read_reply(fd, headers, sizeof(headers)) && "a valid upgrade got no reply");
        assert(strstr(headers, "HTTP/1.1 101 Switching Protocols\r\n") == headers &&
               "a valid upgrade was refused");
        assert(strstr(headers, WS_SAMPLE_ACCEPT) != NULL);
        ws_expect_text(fd, "\"type\":\"welcome\"", NULL, NULL);
        close(fd);
      }
    }
  }
}

// A field value that says "Connection: Upgrade" is not a Connection field, a
// longer word is not the token, and a missing or malformed key is no handshake.
static const char *const WS_NOT_A_HANDSHAKE[] = {
    "X-Note: Connection: Upgrade\r\n" WS_SAMPLE_KEY_LINE,
    "x-note: connection: upgrade\r\n" WS_SAMPLE_KEY_LINE,
    "Referer: a; Connection: Upgrade; b\r\n" WS_SAMPLE_KEY_LINE,
    "Connection: keep-alive\r\n" WS_SAMPLE_KEY_LINE,
    "Connection: Upgradex\r\n" WS_SAMPLE_KEY_LINE,
    "Connection: \"Upgrade\"\r\n" WS_SAMPLE_KEY_LINE,
    "Connection: Upgrade\r\n",
    "Connection: Upgrade\r\nSec-WebSocket-Key: not a key\r\n"};

// An upgrade request that is not a handshake is answered 400, never a 101 and
// never silence, whatever the case of its Upgrade name.
static void test_malformed_upgrades_get_400(void) {
  char fields[512], headers[1024];
  for (size_t i = 0; i < WS_SPELLINGS(WS_NOT_A_HANDSHAKE); i++) {
    snprintf(fields, sizeof(fields), "%s\r\n%s", WS_UPGRADE_SPELLINGS[i % WS_SPELLINGS(WS_UPGRADE_SPELLINGS)],
             WS_NOT_A_HANDSHAKE[i]);
    int fd = ws_raw_connect(WS_LIVE_PORT);
    ws_send_upgrade_fields(fd, fields);
    assert(ws_read_reply(fd, headers, sizeof(headers)) && "a malformed upgrade got no reply");
    assert(strstr(headers, "HTTP/1.1 400 Bad Request\r\n") == headers &&
           "a malformed upgrade must get 400");
    assert(strstr(headers, WS_SAMPLE_ACCEPT) == NULL);
    ws_expect_peer_close(fd);
    close(fd);
  }
}

// A value that only says "Upgrade: websocket" asks for nothing, and neither
// does a list of other protocols: no 101, and the connection is not served.
static void test_field_values_are_not_upgrade(void) {
  static const char *const not_an_upgrade[] = {
      "X-Note: Upgrade: websocket\r\nConnection: Upgrade\r\n" WS_SAMPLE_KEY_LINE,
      "Upgrade: h2c\r\nConnection: Upgrade\r\n" WS_SAMPLE_KEY_LINE};
  char headers[1024];
  for (size_t i = 0; i < WS_SPELLINGS(not_an_upgrade); i++) {
    int fd = ws_raw_connect(WS_LIVE_PORT);
    ws_send_upgrade_fields(fd, not_an_upgrade[i]);
    bool replied = ws_read_reply(fd, headers, sizeof(headers));
    assert(!(replied && strstr(headers, "HTTP/1.1 101") == headers) &&
           "a field value is not an Upgrade field");
    ws_expect_peer_close(fd);
    close(fd);
  }
}

// The field reader at its edge (#434): a last field line the section ends
// without its CRLF is still read (the HTTP client stores its header block so).
static void test_upgrade_reader_edges(void) {
  static const char unterminated[] = "A: 1\r\nB: two";
  HttpField field;
  size_t cursor = 0;
  bool first = http_next_field(unterminated, sizeof(unterminated) - 1, &cursor, &field);
  assert(first && http_text_is(field.name, field.name_len, "A"));
  bool last = http_next_field(unterminated, sizeof(unterminated) - 1, &cursor, &field);
  assert(last && http_text_is(field.name, field.name_len, "B") && field.value_len == 3 &&
         memcmp(field.value, "two", 3) == 0);
  assert(!http_next_field(unterminated, sizeof(unterminated) - 1, &cursor, &field));

  // A colon-free request line is skipped, a value loses its trailing blanks,
  // and the blank line ends the section before any field after it.
  static const char head[] = "GET / HTTP/1.1\r\nC: up, Upgrade \t\r\n\r\nD: late\r\n";
  cursor = 0;
  bool listed = http_next_field(head, sizeof(head) - 1, &cursor, &field);
  assert(listed && http_text_is(field.name, field.name_len, "C") && field.value_len == 11 &&
         memcmp(field.value, "up, Upgrade", 11) == 0);
  assert(!http_text_is(field.name, field.name_len, "D") && "same length, other name");
  assert(http_value_lists(field.value, field.value_len, "upgrade") && "a later list item matches");
  assert(!http_value_lists(field.value, field.value_len, "down") && "no list item matches");
  assert(!http_next_field(head, sizeof(head) - 1, &cursor, &field) && "the blank line ends the section");

  // The blank skippers as other units call them: leading and trailing spaces and tabs.
  static const char padded[] = " \t42 \t";
  const char *start = http_skip_ows(padded, padded + sizeof(padded) - 1);
  assert(start == padded + 2 && http_trim_ows(start, padded + sizeof(padded) - 1) == padded + 4);
}

// A request line may carry a colon, an absolute-form target: it matches no
// field name, and the handshake after it is served like any other.
static void test_request_line_colon(void) {
  char request[512], headers[1024];
  int n = snprintf(request, sizeof(request),
                   "GET http://h:1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n"
                   "Connection: Upgrade\r\n" WS_SAMPLE_KEY_LINE "\r\n");
  assert(n > 0 && (size_t)n < sizeof(request));
  int fd = ws_raw_connect(WS_LIVE_PORT);
  ws_send_all(fd, request, (size_t)n);
  assert(ws_read_reply(fd, headers, sizeof(headers)));
  assert(strstr(headers, "HTTP/1.1 101 Switching Protocols\r\n") == headers);
  ws_expect_text(fd, "\"type\":\"welcome\"", NULL, NULL);
  close(fd);
}

#endif // OSPREY_WEBSOCKET_HANDSHAKE_TESTS_H
