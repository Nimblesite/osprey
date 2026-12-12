// A send or broadcast racing the close or stop of the same handle (OF-22,
// #559). Each round publishes a record, starts a thread that uses it until the
// slot empties, then frees it from the main thread. Before the fix TSan flagged
// the unlocked read and the free, a heap use-after-free when the timing lands.
// Split from websocket_runtime_tests.c so that TU stays under the size budget.
#ifndef OSPREY_WEBSOCKET_RACE_TESTS_H
#define OSPREY_WEBSOCKET_RACE_TESTS_H

#include <stdatomic.h>

#define WS_RACE_ROUNDS 2000
#define WS_RACE_SLOT 2

static void *ws_race_sender(void *arg) {
  atomic_int *started = arg;
  while (websocket_send(WS_RACE_SLOT, "race") != -2) {
    atomic_store(started, 1);
  }
  return NULL;
}

static void ws_race_publish(void) {
  int sockets[2];
  assert(socketpair(AF_UNIX, SOCK_STREAM, 0, sockets) == 0);
  assert(close(sockets[1]) == 0); // every send fails fast with -3
  WebSocket *ws = calloc(1, sizeof(WebSocket));
  assert(ws != NULL);
  ws->id = WS_RACE_SLOT;
  ws->url = strdup("ws://race");
  ws->socket_fd = sockets[0];
  ws->is_connected = true;
  assert(pthread_mutex_init(&ws->mutex, NULL) == 0);
  pthread_mutex_lock(&runtime_mutex);
  websockets[WS_RACE_SLOT] = ws;
  pthread_mutex_unlock(&runtime_mutex);
}

static void test_send_racing_close(void) {
  for (int round = 0; round < WS_RACE_ROUNDS; round++) {
    ws_race_publish();
    atomic_int started = 0;
    pthread_t sender;
    assert(pthread_create(&sender, NULL, ws_race_sender, &started) == 0);
    while (!atomic_load(&started)) {
    }
    assert(websocket_close(WS_RACE_SLOT) == 0);
    assert(pthread_join(sender, NULL) == 0);
    assert(websockets[WS_RACE_SLOT] == NULL);
    assert(websocket_send(WS_RACE_SLOT, "after close") == -2);
  }
}

// The server twin: a broadcast that read the slot before a stop must not lock
// or walk the record the stop frees.
static void *ws_race_broadcaster(void *arg) {
  atomic_int *started = arg;
  while (websocket_server_broadcast(WS_RACE_SLOT, "race") != -2) {
    atomic_store(started, 1);
  }
  return NULL;
}

static void ws_race_publish_server(void) {
  WebSocketServer *server = calloc(1, sizeof(WebSocketServer));
  assert(server != NULL);
  server->id = WS_RACE_SLOT;
  server->address = strdup("127.0.0.1");
  server->path = strdup("/race");
  server->socket_fd = -1;
  assert(pthread_mutex_init(&server->mutex, NULL) == 0);
  assert(pthread_cond_init(&server->handlers_gone, NULL) == 0);
  pthread_mutex_lock(&runtime_mutex);
  websocket_servers[WS_RACE_SLOT] = server;
  pthread_mutex_unlock(&runtime_mutex);
}

static void test_broadcast_racing_stop(void) {
  for (int round = 0; round < WS_RACE_ROUNDS; round++) {
    ws_race_publish_server();
    atomic_int started = 0;
    pthread_t broadcaster;
    assert(pthread_create(&broadcaster, NULL, ws_race_broadcaster, &started) == 0);
    while (!atomic_load(&started)) {
    }
    assert(websocket_stop_server(WS_RACE_SLOT) == 0);
    assert(pthread_join(broadcaster, NULL) == 0);
    assert(websocket_servers[WS_RACE_SLOT] == NULL);
    assert(websocket_server_broadcast(WS_RACE_SLOT, "after stop") == -2);
  }
}

#endif // OSPREY_WEBSOCKET_RACE_TESTS_H
