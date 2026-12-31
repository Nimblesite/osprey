// The client's refusals: a refused dial, a name no resolver answers, a peer
// that closes before the handshake, and a closed peer that must not kill the
// process with SIGPIPE. Split from websocket_runtime_tests.c so that TU stays
// under the repo size budget.
#ifndef OSPREY_WEBSOCKET_CLIENT_TESTS_H
#define OSPREY_WEBSOCKET_CLIENT_TESTS_H

// --------------------------------------------------------- client rejections

// A listener that accepts and immediately closes: the client's handshake read
// fails, which is the -8 contract rather than a hung connect.
static void *ws_rude_listener(void *arg) {
  int listen_fd = *(int *)arg;
  int client = accept(listen_fd, NULL, NULL);
  if (client >= 0) {
    close(client);
  }
  return NULL;
}

static void test_client_connect_failures(void) {
  // The dial is refused on a port this test itself just proved closed.
  char closed_url[64];
  snprintf(closed_url, sizeof(closed_url), "ws://127.0.0.1:%d/chat",
           test_loopback_closed_port());
  assert(OSP_REFUSED(websocket_connect(closed_url), -6, "websocketConnect", "the connection was refused"));

  // A name no resolver can answer: the label is past the DNS length limit.
  char long_host[400];
  memcpy(long_host, "ws://", 5);
  memset(long_host + 5, 'a', sizeof(long_host) - 8);
  memcpy(long_host + sizeof(long_host) - 3, "/x", 3);
  assert(OSP_REFUSED(websocket_connect(long_host), -5, "websocketConnect", "the host does not resolve"));

  int listen_fd = test_loopback_listen(WS_DEAD_PORT);
  pthread_t thread;
  assert(pthread_create(&thread, NULL, ws_rude_listener, &listen_fd) == 0);
  char url[64];
  snprintf(url, sizeof(url), "ws://127.0.0.1:%d/chat", WS_DEAD_PORT);
  assert(OSP_REFUSED(websocket_connect(url), -8, "websocketConnect", "the server did not answer the upgrade")); // handshake response never arrives
  assert(pthread_join(thread, NULL) == 0);
  close(listen_fd);
}

// A closed peer must return -3 even with the process's default SIGPIPE policy.
// The rest of this suite ignores SIGPIPE, which otherwise hides this defect.
static void ws_send_to_closed_peer(void) {
  assert(signal(SIGPIPE, SIG_DFL) != SIG_ERR);
  int sockets[2];
  assert(socketpair(AF_UNIX, SOCK_STREAM, 0, sockets) == 0);
  assert(close(sockets[1]) == 0);
  WebSocket connection = {.socket_fd = sockets[0], .is_connected = true};
  assert(pthread_mutex_init(&connection.mutex, NULL) == 0);
  websockets[1] = &connection;
  _exit(websocket_send(1, "closed peer") == -3 ? 0 : 1);
}

static void test_closed_peer_preserves_process(void) {
  pid_t child = fork();
  assert(child >= 0);
  if (child == 0) {
    ws_send_to_closed_peer();
  }
  int status = 0;
  assert(waitpid(child, &status, 0) == child);
  assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
}

#endif // OSPREY_WEBSOCKET_CLIENT_TESTS_H
