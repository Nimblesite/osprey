// Spec-driven permutations for the client and server surfaces, included by
// websocket_runtime_tests.c (size budget): [BUILTIN-WEBSOCKET-CLIENT] (every
// scheme and unparseable URL, every handle shape on send and close, a fresh
// mask key per frame, the RFC 6455 request) and [BUILTIN-WEBSOCKET-SERVER]
// (every port on create, the path is stored but never filters, every
// broadcast size reaches every connection).
#ifndef OSPREY_WEBSOCKET_RUNTIME_SPEC_TESTS_H
#define OSPREY_WEBSOCKET_RUNTIME_SPEC_TESTS_H

#include <ctype.h>

#define MASK_PORT test_port(14)

// --- [BUILTIN-WEBSOCKET-CLIENT] ---------------------------------------------
// "websocketConnect accepts a ws:// URL ... It rejects any other scheme,
// including wss://": every other prefix, before any name is resolved.
static char *const OTHER_SCHEMES[] = {
    "wss://127.0.0.1/chat",  "http://127.0.0.1/chat", "https://127.0.0.1/", "WS://127.0.0.1/",
    "Ws://127.0.0.1/",       "ws:/127.0.0.1/",        "ws:",                 "ws",
    "",                      "//127.0.0.1/",          "ftp://127.0.0.1/",    " ws://127.0.0.1/",
    "xws://127.0.0.1/",
};

static void check_other_schemes_are_rejected(void) {
  for (size_t i = 0; i < sizeof OTHER_SCHEMES / sizeof OTHER_SCHEMES[0]; i++) {
    assert(websocket_connect(OTHER_SCHEMES[i]) == -2 && "any other scheme is rejected");
  }
  assert(websocket_connect(NULL) == -1 && "no URL");
}

// "it rejects a URL whose host or port cannot be parsed": no host, and a port
// outside 1..65535 or not a number, is -3 before anything is dialled.
static char *const UNPARSEABLE[] = {
    "ws://",         "ws:///",          "ws://:80/x",      "ws://h:0/",     "ws://h:65536/",
    "ws://h:-1/",    "ws://h:abc/",     "ws://h:99999/",   "ws://h:99999999999/",
};

static void check_unparseable_urls_are_rejected(void) {
  for (size_t i = 0; i < sizeof UNPARSEABLE / sizeof UNPARSEABLE[0]; i++) {
    assert(websocket_connect(UNPARSEABLE[i]) == -3 && "a URL that cannot be parsed");
  }
}

// "websocketSend returns 0 on success and rejects a handle that names no live
// connection"; "websocketClose releases the handle; closing a handle that is
// already closed is a no-op rather than an error": every handle shape, before
// any connection exists.
static const struct {
  int64_t handle;
  int64_t send_result;
  int64_t close_result;
} DEAD_HANDLES[] = {
    {INT64_MIN, -2, -1}, {-1, -2, -1}, {0, -2, 0},  {1, -2, 0},
    {MAX_WEBSOCKETS - 1, -2, 0}, {MAX_WEBSOCKETS, -2, -1}, {INT64_MAX, -2, -1},
};

static void check_dead_handles(void) {
  for (size_t i = 0; i < sizeof DEAD_HANDLES / sizeof DEAD_HANDLES[0]; i++) {
    assert(websocket_send(DEAD_HANDLES[i].handle, (char *)"message") == DEAD_HANDLES[i].send_result);
    assert(websocket_send(DEAD_HANDLES[i].handle, NULL) == -1 && "no message is its own refusal");
    assert(websocket_close(DEAD_HANDLES[i].handle) == DEAD_HANDLES[i].close_result);
    assert(websocket_close(DEAD_HANDLES[i].handle) == DEAD_HANDLES[i].close_result && "and again");
  }
}

// A listener that answers the upgrade and takes the next two frames, recording
// each mask key and the unmasked text: "The client masks every frame with a
// fresh random key".
typedef struct {
  int listen_fd;
  char request[1024];
  unsigned char keys[2][4];
  char text[2][32];
  unsigned char first[2];
} MaskProbe;

static void read_exact_raw(int fd, void *out, size_t len) {
  char *at = out;
  while (len > 0) {
    ssize_t n = recv(fd, at, len, 0);
    assert(n > 0);
    at += n;
    len -= (size_t)n;
  }
}

static void *mask_listener(void *arg) {
  MaskProbe *probe = arg;
  int fd = accept(probe->listen_fd, NULL, NULL);
  assert(fd >= 0);
  size_t have = 0;
  do {
    assert(recv(fd, probe->request + have, 1, 0) == 1);
    have++;
  } while (have < 4 || memcmp(probe->request + have - 4, "\r\n\r\n", 4) != 0);
  const char *reply = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                      "Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
  ws_send_all(fd, reply, strlen(reply));
  for (int f = 0; f < 2; f++) {
    unsigned char head[2];
    read_exact_raw(fd, head, 2);
    probe->first[f] = head[0];
    assert((head[1] & 0x80) && "the client masks");
    size_t len = head[1] & 0x7F;
    assert(len < 32);
    read_exact_raw(fd, probe->keys[f], 4);
    unsigned char masked[32];
    read_exact_raw(fd, masked, len);
    for (size_t i = 0; i < len; i++) {
      probe->text[f][i] = (char)(masked[i] ^ probe->keys[f][i % 4]);
    }
    probe->text[f][len] = '\0';
  }
  close(fd);
  return NULL;
}

static void check_every_frame_has_a_fresh_mask(void) {
  static MaskProbe probe;
  pthread_t listener;
  int listen_fd = test_loopback_listen(MASK_PORT);
  char url[64];
  snprintf(url, sizeof url, "ws://127.0.0.1:%d/mask", MASK_PORT);
  probe.listen_fd = listen_fd;
  assert(pthread_create(&listener, NULL, mask_listener, &probe) == 0);
  int64_t ws = websocket_connect(url);
  assert(ws > 0 && "a ws:// URL to a listening peer is a connection");
  assert(websocket_send(ws, (char *)"alpha") == 0 && websocket_send(ws, (char *)"beta") == 0);
  assert(pthread_join(listener, NULL) == 0);
  close(listen_fd);
  assert(strncmp(probe.request, "GET /mask HTTP/1.1\r\n", sizeof("GET /mask HTTP/1.1\r\n") - 1) == 0 &&
         "the path is the URL's");
  assert(strstr(probe.request, "Upgrade: websocket\r\n") && strstr(probe.request, "Connection: Upgrade\r\n"));
  const char *key = strstr(probe.request, "Sec-WebSocket-Key: ");
  assert(key != NULL);
  key += sizeof("Sec-WebSocket-Key: ") - 1;
  assert(memcmp(key + 24, "\r\n", 2) == 0 && "a 24-character key");
  for (size_t i = 0; i < 24; i++) {
    assert(isalnum((unsigned char)key[i]) || key[i] == '+' || key[i] == '/' || key[i] == '=');
  }
  assert(strstr(probe.request, "Sec-WebSocket-Version: 13\r\n") != NULL);
  assert(memcmp(probe.keys[0], probe.keys[1], 4) != 0 && "a fresh key for every frame");
  for (int f = 0; f < 2; f++) {
    assert(probe.first[f] == (0x80 | WS_OP_TEXT) && "a final text frame");
  }
  assert(strcmp(probe.text[0], "alpha") == 0 && strcmp(probe.text[1], "beta") == 0 && "unmasked by its own key");
  assert(websocket_close(ws) == 0 && websocket_close(ws) == 0 && "released, and again is a no-op");
  assert(websocket_send(ws, (char *)"after") == -2 && "the handle names no live connection");
}

// --- [BUILTIN-WEBSOCKET-SERVER] ----------------------------------------------
// "websocketCreateServer(port, address, path)": a port outside 1..65535 is no
// server; the edges are, before anything is bound.
static const struct {
  int64_t port;
  bool created;
} SERVER_PORTS[] = {
    {INT64_MIN, false}, {-1, false}, {0, false}, {1, true}, {65535, true}, {65536, false}, {INT64_MAX, false},
};

static void check_server_ports(void) {
  for (size_t i = 0; i < sizeof SERVER_PORTS / sizeof SERVER_PORTS[0]; i++) {
    int64_t server = websocket_create_server(SERVER_PORTS[i].port, (char *)"127.0.0.1", (char *)"/chat");
    assert((server > 0) == SERVER_PORTS[i].created);
    if (server > 0) {
      assert(websocket_stop_server(server) == 0);
    }
  }
}

// "The path argument is stored with the server but is not used to filter
// upgrade requests": a server made for /chat upgrades every target.
static const char *const UPGRADE_TARGETS[] = {"/chat", "/elsewhere", "/", "/chat/deeper", "/chat?x=1"};

static void send_upgrade_for(int fd, const char *target) {
  char request[512];
  int n = snprintf(request, sizeof request,
                   "GET %s HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                   "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
                   target);
  assert(n > 0 && (size_t)n < sizeof request);
  ws_send_all(fd, request, (size_t)n);
}

static void check_the_path_never_filters(void) {
  int64_t server = ws_serve((char *)"127.0.0.1", (char *)"/chat", 0);
  for (size_t i = 0; i < sizeof UPGRADE_TARGETS / sizeof UPGRADE_TARGETS[0]; i++) {
    int fd = ws_raw_connect(WS_LIVE_PORT);
    send_upgrade_for(fd, UPGRADE_TARGETS[i]);
    char headers[1024];
    ws_read_headers(fd, headers, sizeof headers);
    assert(strstr(headers, "HTTP/1.1 101") == headers && "every target upgrades");
    char *welcome = ws_read_text_frame(fd);
    assert(strstr(welcome, "\"type\":\"welcome\"") != NULL);
    free(welcome);
    close(fd);
  }
  assert(websocket_stop_server(server) == 0);
}

// "websocketServerBroadcast returns the number of connections written": every
// size of message, from empty to the largest a client frame may carry, reaches
// every connection and arrives whole.
static const int BROADCAST_SIZES[] = {0, 1, 2, 125, 126, 1000, 4000};

static void check_broadcast_sizes(void) {
  static char message[4001];
  int64_t server = ws_serve((char *)"127.0.0.1", (char *)"/chat", 0);
  int fds[3];
  memset(message, 'b', sizeof message - 1);
  for (int i = 0; i < 3; i++) {
    fds[i] = ws_upgrade_handshake();
    char *welcome = ws_read_text_frame(fds[i]); // the welcome comes before any broadcast
    assert(strstr(welcome, "\"type\":\"welcome\"") != NULL);
    free(welcome);
  }
  for (size_t i = 0; i < sizeof BROADCAST_SIZES / sizeof BROADCAST_SIZES[0]; i++) {
    message[BROADCAST_SIZES[i]] = '\0';
    int64_t reached = 0;
    for (int tries = 0; tries < WS_TRIES && reached != 3; tries++) {
      reached = websocket_server_broadcast(server, message);
    }
    assert(reached == 3 && "every connection is written to");
    for (int c = 0; c < 3; c++) {
      char *got = ws_read_text_frame(fds[c]);
      assert(strcmp(got, message) == 0 && "and it arrives whole");
      free(got);
    }
  }
  for (int i = 0; i < 3; i++) {
    close(fds[i]);
  }
  assert(websocket_stop_server(server) == 0);
}

void run_websocket_runtime_spec_tests(void) {
  check_other_schemes_are_rejected();
  check_unparseable_urls_are_rejected();
  check_dead_handles();
  check_every_frame_has_a_fresh_mask();
  check_server_ports();
  check_the_path_never_filters();
  check_broadcast_sizes();
  printf("  ok  websocket runtime spec permutations\n");
}

#endif // OSPREY_WEBSOCKET_RUNTIME_SPEC_TESTS_H
