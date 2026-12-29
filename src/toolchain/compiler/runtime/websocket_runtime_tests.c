// Assertion-driven tests for the WebSocket transport
// (docs/specs/runtime/0015-WebSockets.md). A failed assert aborts the binary.
//
// This suite OWNS websocket_client_runtime.c and websocket_server_runtime.c.
// Everything runs against a REAL loopback server in this process — a real
// accept loop, a real upgrade handshake, real frames on a real socket — so the
// transport is asserted end to end rather than one validation branch at a time.
// Spec anchors:
//   [BUILTIN-WEBSOCKET-CLIENT]    client handles, ws:// only, wss:// rejected
//   [BUILTIN-WEBSOCKET-SERVER]    upgrade, welcome frame, echo, broadcast
//   [BUILTIN-WEBSOCKET-LIFECYCLE] keep-alive blocks until SIGINT/SIGTERM
#include "test_loopback.h"
#include "io_error_tests.h"
#include "http_shared.h"
#include "websocket_test_helpers.h"
#include <assert.h>
#include <fcntl.h>
#include <signal.h>
#include <sys/wait.h>

int64_t websocket_connect(char *url);
int64_t websocket_send(int64_t ws_id, char *message);
int64_t websocket_close(int64_t ws_id);
void websocket_keep_alive(void);

#define WS_LIVE_PORT test_port(1)
#define WS_DEAD_PORT test_port(2) // accepts, then closes without a handshake response

enum {
  WS_TRIES = 100,
  WS_POLL_US = 20000,
  WS_IO_TIMEOUT_S = 5
};

#define WS_SAMPLE_KEY "dGhlIHNhbXBsZSBub25jZQ=="
#define WS_SAMPLE_ACCEPT "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
#define WS_SAMPLE_KEY_LINE "Sec-WebSocket-Key: " WS_SAMPLE_KEY "\r\n"

// ---------------------------------------------------------------- raw client

// Loopback TCP connect with a bounded retry: the server's accept thread may
// still be binding when the first attempt runs.
int ws_raw_connect(int port) {
  struct sockaddr_in addr = test_loopback_addr(port);
  for (int i = 0; i < WS_TRIES; i++) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) == 0) {
      struct timeval tv = {WS_IO_TIMEOUT_S, 0};
      assert(setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) == 0);
      return fd;
    }
    close(fd);
    usleep(WS_POLL_US);
  }
  assert(0 && "loopback WebSocket server never accepted");
  return -1;
}

void ws_send_all(int fd, const void *buf, size_t len) {
  size_t sent = 0;
  while (sent < len) {
    ssize_t n = send(fd, (const char *)buf + sent, len - sent, 0);
    assert(n > 0);
    sent += (size_t)n;
  }
}

bool ws_read_exact(int fd, void *buf, size_t len) {
  size_t got = 0;
  while (got < len) {
    ssize_t n = recv(fd, (char *)buf + got, len - got, 0);
    if (n <= 0) {
      return false;
    }
    got += (size_t)n;
  }
  return true;
}

// Reads the reply head into `out` up to its blank line, a byte at a time so
// what follows it stays in the socket buffer: false when the server closed
// first. A timeout is neither, and fails here.
static bool ws_read_reply(int fd, char *out, size_t capacity) {
  size_t len = 0;
  bool whole = false;
  while (!whole && len + 1 < capacity) {
    char c = 0;
    ssize_t n = recv(fd, &c, 1, 0);
    assert(n == 1 || n == 0 || (n < 0 && errno == ECONNRESET));
    if (n <= 0) {
      break;
    }
    out[len++] = c;
    whole = len >= 4 && memcmp(out + len - 4, "\r\n\r\n", 4) == 0;
  }
  out[len] = '\0';
  return whole;
}

void ws_read_headers(int fd, char *out, size_t capacity) {
  assert(ws_read_reply(fd, out, capacity) && "the server closed without replying");
}

// The payload length a frame header announces, in whichever of RFC 6455's three
// forms it uses, decoded here by hand so the tests never trust the parser they test.
static size_t ws_read_length(int fd, unsigned char second) {
  size_t width = (second & 0x7F) == 126 ? 2 : (second & 0x7F) == 127 ? 8 : 0;
  unsigned char bytes[8] = {0};
  assert(width == 0 || ws_read_exact(fd, bytes, width));
  size_t length = width ? 0 : (size_t)(second & 0x7F);
  for (size_t i = 0; i < width; i++) {
    length = (length << 8) | bytes[i];
  }
  return length;
}

// Reads exactly one server frame off the wire: its opcode, FIN set (servers send
// whole frames), no mask, and its payload NUL-terminated. A frame split across
// TCP segments is reassembled instead of truncated.
char *ws_read_frame(int fd, unsigned char *opcode, size_t *length) {
  unsigned char head[2] = {0};
  assert(ws_read_exact(fd, head, 2));
  assert((head[0] & 0xF0) == 0x80 && (head[1] & 0x80) == 0);
  *opcode = head[0] & 0x0F;
  *length = ws_read_length(fd, head[1]);
  char *payload = malloc(*length + 1);
  assert(payload != NULL);
  assert(*length == 0 || ws_read_exact(fd, payload, *length));
  payload[*length] = '\0';
  return payload;
}

char *ws_read_text_frame(int fd) {
  unsigned char opcode = 0;
  size_t length = 0;
  char *payload = ws_read_frame(fd, &opcode, &length);
  assert(opcode == 0x1);
  return payload;
}

// Client frames MUST be masked (RFC 6455 §5.3); the server unmasks them. A
// text of 126 bytes or more takes the 16-bit extended length. The longest is
// the longest message the server accepts.
#define WS_MASKED_TEXT_MAX WS_MESSAGE_LIMIT
static void ws_send_masked_text(int fd, const char *text) {
  size_t len = strlen(text);
  assert(len <= WS_MASKED_TEXT_MAX);
  unsigned char frame[WS_MASKED_TEXT_MAX + 8];
  const unsigned char key[4] = {0x12, 0x34, 0x56, 0x78};
  size_t at = 2;
  frame[0] = 0x81;
  if (len < 126) {
    frame[1] = (unsigned char)(0x80 | len);
  } else {
    frame[1] = 0x80 | 126;
    frame[at++] = (unsigned char)(len >> 8);
    frame[at++] = (unsigned char)(len & 0xFF);
  }
  memcpy(frame + at, key, sizeof(key));
  at += sizeof(key);
  for (size_t i = 0; i < len; i++) {
    frame[at + i] = (unsigned char)text[i] ^ key[i % 4];
  }
  ws_send_all(fd, frame, at + len);
}

// An upgrade request whose fields are `fields`, each line CRLF-ended, after the
// request line and Host that every test sends the same.
static void ws_send_upgrade_fields(int fd, const char *fields) {
  char request[512];
  int n = snprintf(request, sizeof(request), "GET /chat HTTP/1.1\r\nHost: 127.0.0.1\r\n%s\r\n",
                   fields);
  assert(n > 0 && (size_t)n < sizeof(request));
  ws_send_all(fd, request, (size_t)n);
}

// The canonical handshake with `key_header`'s lines: the RFC 6455 4.2.1 names
// and values as the spec capitalises them, one of the spellings it allows.
void ws_send_upgrade(int fd, const char *key_header) {
  char fields[512];
  int n = snprintf(fields, sizeof(fields),
                   "Upgrade: websocket\r\nConnection: Upgrade\r\n%s"
                   "Sec-WebSocket-Version: 13\r\n",
                   key_header);
  assert(n > 0 && (size_t)n < sizeof(fields));
  ws_send_upgrade_fields(fd, fields);
}

// A connection to `port` through its handshake and welcome frame.
int ws_upgraded_client(int port) {
  int fd = ws_raw_connect(port);
  ws_send_upgrade(fd, "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n");
  char headers[1024];
  ws_read_headers(fd, headers, sizeof headers);
  assert(strstr(headers, "HTTP/1.1 101") == headers);
  char *welcome = ws_read_text_frame(fd);
  assert(strstr(welcome, "\"type\":\"welcome\"") != NULL);
  free(welcome);
  return fd;
}

// The peer closed: drained EOF or a TCP reset; a timeout is still a failure.
void ws_expect_peer_close(int fd) {
  char scratch[256];
  for (int i = 0; i < WS_TRIES; i++) {
    ssize_t n = recv(fd, scratch, sizeof(scratch), 0);
    if (n == 0 || (n < 0 && errno == ECONNRESET)) {
      return;
    }
    assert(n > 0); // a timeout (-1) means the server never closed
  }
  assert(0 && "server kept a non-WebSocket connection open");
}

// ------------------------------------------------------------- handle checks

// Handle validation on every entry point, before any socket exists
// [BUILTIN-WEBSOCKET-CLIENT] [BUILTIN-WEBSOCKET-SERVER].
static void test_handle_validation(void) {
  assert(OSP_REFUSED(websocket_connect(NULL), -1, "websocketConnect", "the URL is missing"));
  assert(OSP_REFUSED(websocket_connect("wss://example.com/chat"), -2, "websocketConnect", "the URL does not start with ws://")); // TLS unsupported
  assert(OSP_REFUSED(websocket_connect("http://example.com/chat"), -2, "websocketConnect", "the URL does not start with ws://"));
  assert(OSP_REFUSED(websocket_connect("ws://"), -3, "websocketConnect", "the host or the port cannot be read"));        // parse_url rejects
  assert(OSP_REFUSED(websocket_connect("ws://h:0/"), -3, "websocketConnect", "the host or the port cannot be read"));    // unusable port
  assert(OSP_REFUSED(websocket_send(-1, "message"), -2, "websocketSend", "no live connection with that handle"));
  assert(OSP_REFUSED(websocket_send(MAX_WEBSOCKETS, "message"), -2, "websocketSend", "no live connection with that handle"));
  assert(OSP_REFUSED(websocket_send(1, NULL), -1, "websocketSend", "the message is missing"));
  assert(OSP_REFUSED(websocket_send(MAX_WEBSOCKETS - 1, "unregistered"), -2, "websocketSend", "no live connection with that handle"));
  assert(OSP_REFUSED(websocket_close(-1), -1, "websocketClose", "the handle is out of range"));
  assert(OSP_REFUSED(websocket_close(MAX_WEBSOCKETS), -1, "websocketClose", "the handle is out of range"));
  assert(websocket_close(MAX_WEBSOCKETS - 1) == 0); // empty slot is a no-op

  int64_t server_id = websocket_create_server(8083, "127.0.0.1", "/chat");
  assert(server_id > 0);
  assert(OSP_REFUSED(websocket_create_server(0, "127.0.0.1", "/chat"), -1, "websocketCreateServer", "the port is not valid"));
  assert(OSP_REFUSED(websocket_create_server(65536, "127.0.0.1", "/chat"), -1, "websocketCreateServer", "the port is not valid"));
  assert(OSP_REFUSED(websocket_create_server(8084, NULL, "/chat"), -2, "websocketCreateServer", "the address or the path is missing"));
  assert(OSP_REFUSED(websocket_create_server(8084, "127.0.0.1", NULL), -2, "websocketCreateServer", "the address or the path is missing"));
  assert(OSP_REFUSED(websocket_server_listen(-1), -1, "websocketServerListen", "no server with that handle"));
  assert(OSP_REFUSED(websocket_server_listen(MAX_WEBSOCKET_SERVERS), -1, "websocketServerListen", "no server with that handle"));
  assert(OSP_REFUSED(websocket_server_listen(MAX_WEBSOCKET_SERVERS - 1), -1, "websocketServerListen", "no server with that handle")); // no server
  assert(OSP_REFUSED(websocket_server_broadcast(server_id, NULL), -1, "websocketServerBroadcast", "the message is missing"));
  assert(OSP_REFUSED(websocket_server_broadcast(-1, "message"), -2, "websocketServerBroadcast", "no server with that handle"));
  assert(OSP_REFUSED(websocket_server_broadcast(MAX_WEBSOCKET_SERVERS - 1, "m"), -2, "websocketServerBroadcast", "no server with that handle"));
  assert(websocket_server_broadcast(server_id, "nobody-listening") == 0);
  assert(websocket_stop_server(-1) == -1);
  assert(websocket_stop_server(server_id) == 0);
  assert(websocket_stop_server(server_id) == 0); // already gone: still a no-op
}

// Creates a server on WS_LIVE_PORT with `host`/`path`, asserting the handle
// is valid and that listen() returns `expected` (0 serves, -4 is refused).
static int64_t ws_serve(char *host, char *path, int expected) {
  int64_t server_id = websocket_create_server(WS_LIVE_PORT, host, path);
  assert(server_id > 0);
  assert(websocket_server_listen(server_id) == expected);
  return server_id;
}

// A port that is bound twice cannot listen twice.
static void test_listen_bind_conflict(void) {
  int64_t first = ws_serve("127.0.0.1", "/chat", 0);
  int64_t second = ws_serve("127.0.0.1", "/chat", -4); // bind() rejects the reuse
  assert(websocket_stop_server(second) == 0);
  assert(websocket_stop_server(first) == 0);
  // An address the host cannot bind fails the same way. The failed listen
  // closed its socket, so the stop must not close the descriptor that a
  // later socket reuses under the same number.
  int64_t unroutable = ws_serve("203.0.113.1", "/", -4);
  int bystander = socket(AF_INET, SOCK_STREAM, 0);
  assert(bystander >= 0);
  assert(websocket_stop_server(unroutable) == 0);
  assert(fcntl(bystander, F_GETFD) != -1);
  assert(close(bystander) == 0);
}

// ------------------------------------------------------------ live transport

// The full server path: upgrade, welcome frame, echo, broadcast, and teardown
// with a live connection still registered [BUILTIN-WEBSOCKET-SERVER].
// The server echoed `original` to this socket: the client's frame was masked, as
// RFC 6455 requires, or the server would have closed it with 1002. The welcome
// and broadcasts may come first, or the client's handshake read may have taken
// the welcome already.
static void ws_expect_echo_on(int fd, const char *original) {
  struct timeval tv = {WS_IO_TIMEOUT_S, 0};
  assert(setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) == 0);
  char needle[64];
  snprintf(needle, sizeof(needle), "\"original\":\"%s\"", original);
  for (int frames = 0; frames < 8; frames++) {
    char *text = ws_read_text_frame(fd);
    bool echoed = strstr(text, needle) != NULL;
    free(text);
    if (echoed) {
      return;
    }
  }
  assert(0 && "the server never echoed the client's message");
}

// Connects to the live server, upgrades with the sample key, and asserts the
// response is a valid upgrade acceptance; returns the upgraded socket.
static int ws_upgrade_handshake(void) {
  int fd = ws_raw_connect(WS_LIVE_PORT);
  char key_header[64];
  snprintf(key_header, sizeof(key_header), "Sec-WebSocket-Key: %s\r\n",
           WS_SAMPLE_KEY);
  ws_send_upgrade(fd, key_header);
  char headers[1024];
  ws_read_headers(fd, headers, sizeof(headers));
  assert(strstr(headers, "HTTP/1.1 101 Switching Protocols\r\n") == headers);
  assert(strstr(headers, "Upgrade: websocket") != NULL);
  assert(strstr(headers, WS_SAMPLE_ACCEPT) != NULL);
  return fd;
}

// Reads a text frame, asserts it holds every non-NULL needle, and frees it.
static void ws_expect_text(int fd, const char *a, const char *b, const char *c) {
  char *text = ws_read_text_frame(fd);
  const char *const needles[] = {a, b, c};
  for (size_t i = 0; i < 3; i++) {
    assert(needles[i] == NULL || strstr(text, needles[i]) != NULL);
  }
  free(text);
}

// #414: the echo is valid JSON whatever the client sent. `escaped` is the text
// as a JSON string body; the reply is exact up to its timestamp.
static void ws_expect_exact_echo(int fd, const char *sent, const char *escaped) {
  ws_send_masked_text(fd, sent);
  char *text = ws_read_text_frame(fd);
  size_t room = 2 * strlen(escaped) + 128;
  char *want = malloc(room);
  assert(want != NULL);
  int n = snprintf(want, room,
                   "{\"type\":\"echo\",\"original\":\"%s\",\"echo\":\"Server received: %s\",\"timestamp\":\"",
                   escaped, escaped);
  assert(n > 0 && (size_t)n < room);
  assert(strncmp(text, want, (size_t)n) == 0);
  size_t length = strlen(text);
  assert(length > (size_t)n + 2 && strcmp(text + length - 2, "\"}") == 0);
  for (size_t i = (size_t)n; i < length - 2; i++) {
    assert(text[i] >= '0' && text[i] <= '9');
  }
  free(want);
  free(text);
}

// The widest escapes: every byte a \u00XX, so the reply is twelve times the
// text and takes the 64-bit extended length. Each is delivered whole, never
// dropped for being bigger than the text that asked for it.
#include "websocket_echo_tests.h"

static void test_live_loopback_exchange(void) {
  int64_t server_id = ws_serve("127.0.0.1", "/chat", 0);

  int fd = ws_upgrade_handshake();

  ws_expect_text(fd, "\"type\":\"welcome\"", "Osprey WebSocket Server", NULL);

  ws_send_masked_text(fd, "hello");
  ws_expect_text(fd, "\"type\":\"echo\"", "\"original\":\"hello\"",
                 "Server received: hello");
  test_echo_escapes_what_it_quotes(fd);
  test_echo_refuses_what_it_cannot_quote();

  // Broadcast reaches exactly the registered connection and arrives verbatim.
  assert(websocket_server_broadcast(server_id, "broadcast-one") == 1);
  char *broadcast = ws_read_text_frame(fd);
  assert(strcmp(broadcast, "broadcast-one") == 0);
  free(broadcast);

  // The language-level client transport against the same server
  // [BUILTIN-WEBSOCKET-CLIENT]. The surface exposes no receive hook, so its
  // welcome frame is simply left in the socket buffer.
  char url[64];
  snprintf(url, sizeof(url), "ws://127.0.0.1:%d/chat", WS_LIVE_PORT);
  int64_t ws_id = websocket_connect(url);
  assert(ws_id > 0);
  assert(websocket_send(ws_id, "from-client") == 0);

  int64_t reached = 0;
  for (int i = 0; i < WS_TRIES && reached != 2; i++) {
    reached = websocket_server_broadcast(server_id, "broadcast-two");
    if (reached != 2) {
      usleep(WS_POLL_US); // the handler thread may still be registering
    }
  }
  assert(reached == 2);
  ws_expect_echo_on(websockets[ws_id]->socket_fd, "from-client");
  assert(websocket_close(ws_id) == 0);
  assert(OSP_REFUSED(websocket_send(ws_id, "after-close"), -2, "websocketSend", "no live connection with that handle"));

  // Stopping the server tears the surviving connection down and closes the fd.
  assert(websocket_stop_server(server_id) == 0);
  close(fd);
}

#include "websocket_handshake_tests.h"

// Connections the server must refuse: one that says nothing, one that is not
// an upgrade, and one that upgrades without a key. Each is closed, not served.
static void test_non_websocket_connections(void) {
  int64_t server_id = ws_serve("127.0.0.1", "/chat", 0);

  int silent = ws_raw_connect(WS_LIVE_PORT);
  close(silent); // no bytes at all: the handler sees recv() <= 0

  int plain = ws_raw_connect(WS_LIVE_PORT);
  ws_send_all(plain, "GET /chat HTTP/1.1\r\nHost: x\r\n\r\n", 30);
  ws_expect_peer_close(plain);
  close(plain);

  int keyless = ws_raw_connect(WS_LIVE_PORT);
  ws_send_upgrade(keyless, ""); // upgrade headers, no Sec-WebSocket-Key
  ws_expect_peer_close(keyless);
  close(keyless);

  // The server survives all three and still serves a real client.
  int good = ws_upgrade_handshake();
  ws_expect_text(good, "welcome", NULL, NULL);
  close(good);
  // ...in every spelling, and refuses every look-alike on the same socket.
  test_handshake_spellings();
  test_malformed_upgrades_get_400();
  test_field_values_are_not_upgrade();
  test_upgrade_reader_edges();
  test_request_line_colon();
  assert(websocket_stop_server(server_id) == 0);
}

#include "websocket_client_tests.h"
#include "websocket_race_tests.h"

// ------------------------------------------------------------- keep-alive

// The signaller waits until websocket_keep_alive has installed the process's
// SIGTERM handler, and only then sends the signal: one arriving before that
// meets the default disposition and kills the whole binary. The bound only
// names a keep_alive that stopped installing its handler; waiting for the
// installation is the mechanism, never the bound.
enum { WS_HANDLER_TRIES = 30000, WS_HANDLER_POLL_US = 1000 };

static void *ws_shutdown_signaller(void *arg) {
  (void)arg;
  for (int i = 0; i < WS_HANDLER_TRIES; i++) {
    struct sigaction installed;
    assert(sigaction(SIGTERM, NULL, &installed) == 0);
    if (installed.sa_handler != SIG_DFL && installed.sa_handler != SIG_IGN) {
      assert(kill(getpid(), SIGTERM) == 0);
      return NULL;
    }
    usleep(WS_HANDLER_POLL_US);
  }
  assert(0 && "keep_alive never installed its SIGTERM handler");
  return NULL;
}

// websocketKeepAlive blocks until SIGINT or SIGTERM, then stops every server
// [BUILTIN-WEBSOCKET-LIFECYCLE]. Runs LAST: it latches the shutdown flag.
static void test_keep_alive_until_signal(void) {
  int64_t server_id = ws_serve("127.0.0.1", "/chat", 0);
  pthread_t thread;
  assert(pthread_create(&thread, NULL, ws_shutdown_signaller, NULL) == 0);
  websocket_keep_alive();
  assert(pthread_join(thread, NULL) == 0);
  // keep_alive stopped every server, so the handle is already released.
  assert(websocket_stop_server(server_id) == 0);
  // ...and the port is free again.
  int64_t reborn = ws_serve("127.0.0.1", "/chat", 0);
  assert(websocket_stop_server(reborn) == 0);
}

#include "websocket_runtime_spec_tests.h"

int main(void) {
  signal(SIGPIPE, SIG_IGN); // a closed peer must surface as a send error
  test_closed_peer_preserves_process();
  test_send_racing_close();
  test_broadcast_racing_stop();
  test_listen_racing_stop();
  test_handle_validation();
  test_listen_bind_conflict();
  test_live_loopback_exchange();
  test_non_websocket_connections();
  test_client_connect_failures();
  run_websocket_runtime_spec_tests();
  test_websocket_lifecycle();
  test_websocket_frames();
  test_keep_alive_until_signal(); // LAST: latches the shutdown flag
  printf("✅ WebSocket runtime tests passed\n");
  return 0;
}
