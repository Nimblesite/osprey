// Spec-driven permutations for a server's connection list
// [BUILTIN-WEBSOCKET-LIFECYCLE], included by websocket_lifecycle_tests.c
// (size budget) and run while its server listens: the list counts exactly the
// live connections at every size up to its capacity of 1,000, every live
// connection is written to once per broadcast with the welcome first, and a
// peer that stopped reading drops out without the healthy ones.
#ifndef OSPREY_WEBSOCKET_LIFECYCLE_SPEC_TESTS_H
#define OSPREY_WEBSOCKET_LIFECYCLE_SPEC_TESTS_H

#include <pthread.h>
#include <stdlib.h>

enum { CAPACITY = 1000, READER_WAIT_US = 2000 };

static void open_live(int *fds, int count) {
  for (int i = 0; i < count; i++) {
    fds[i] = ws_upgraded_client(WS_LIFE_PORT);
  }
}

static void close_from(int *fds, int from, int to) {
  for (int i = from; i < to; i++) {
    close(fds[i]);
  }
}

// Each of `count` clients reads `pings` broadcasts, each exactly "ping".
static void expect_pings(int *fds, int from, int to, int pings) {
  for (int i = from; i < to; i++) {
    for (int f = 0; f < pings; f++) {
      char *ping = ws_read_text_frame(fds[i]);
      assert(strcmp(ping, "ping") == 0 && "each broadcast reaches each live connection once");
      free(ping);
    }
  }
}

// The connection list holds `live` live connections and nothing else: a
// broadcast counts exactly them and writes one frame to each; after half
// leave, it counts and writes the rest.
static void check_the_list_counts_the_live(int64_t id, int live) {
  static int live_fds[CAPACITY];
  int frames = 0;
  int half = live / 2;
  open_live(live_fds, live);
  assert(broadcast_until(id, live, &frames) == live && "every live connection is counted");
  assert(websocket_server_broadcast(id, PING) == live && "and nothing else is");
  expect_pings(live_fds, 0, live, frames + 1);
  close_from(live_fds, 0, half);
  int later = 0;
  assert(broadcast_until(id, live - half, &later) == live - half && "the leavers are not counted");
  expect_pings(live_fds, half, live, later);
  close_from(live_fds, half, live);
  assert(broadcast_until(id, 0, &later) == 0 && "and nothing else is left");
}

static const int LIVE_COUNTS[] = {1, 2, 3, 31, 32, 33, 64, 200};

// Opens `count` clients, has the server count exactly them, then closes them.
static void fill_and_count(int64_t id, int *fds, int count) {
  int frames = 0;
  open_live(fds, count);
  assert(broadcast_until(id, count, &frames) == count && "that many at once are all held");
  assert(websocket_server_broadcast(id, PING) == count);
  close_from(fds, 0, count);
  assert(broadcast_until(id, 0, &frames) == 0 && "and all released");
}

// "no number of connections over a server's life uses up the 1,000 it can hold
// at once": the full capacity is held at once, counted exactly, then released
// and taken again.
static void check_the_full_capacity(int64_t id) {
  static int capacity_fds[CAPACITY];
  fill_and_count(id, capacity_fds, CAPACITY);
  fill_and_count(id, capacity_fds, CAPACITY / 10);
  fill_and_count(id, capacity_fds, CAPACITY);
}

// "The welcome frame comes first, and a client that receives it is ready for
// broadcasts": every client's first frame is the welcome, sent as it is
// registered, so the broadcast after the last welcome reaches exactly every
// client, once, with nothing between.
static void check_welcome_comes_first(int64_t id, int live) {
  static int welcome_fds[64];
  int ignored = 0;
  for (int i = 0; i < live; i++) {
    welcome_fds[i] = ws_raw_connect(WS_LIFE_PORT);
    ws_send_upgrade(welcome_fds[i], "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n");
  }
  for (int i = 0; i < live; i++) {
    char headers[1024];
    ws_read_headers(welcome_fds[i], headers, sizeof headers);
    assert(strstr(headers, "HTTP/1.1 101") == headers);
    char *first = ws_read_text_frame(welcome_fds[i]);
    assert(strstr(first, "\"type\":\"welcome\"") != NULL && "the welcome is the first frame");
    free(first);
  }
  assert(websocket_server_broadcast(id, PING) == live && "every client that has its welcome is ready");
  expect_pings(welcome_fds, 0, live, 1);
  close_from(welcome_fds, 0, live);
  assert(broadcast_until(id, 0, &ignored) == 0);
}

static const int WELCOME_COUNTS[] = {1, 2, 7, 32, 33};

// A healthy peer keeps reading while the stalled one's socket fills: a reader
// thread per peer that counts the broadcasts and lets the big frames go by.
// Its frame reader buffers header and payload across 50 ms timeouts, so a
// frame split by one is still whole and no broadcast is lost to the count.
typedef struct {
  int fd;
  unsigned char head[4];
  size_t have;
  char *payload;
  size_t got;
  size_t length;
  atomic_int pings;
  atomic_bool done;
} Reader;

static char *reader_frame(Reader *r) {
  struct timeval brief = {0, 50000};
  ssize_t n;
  (void)setsockopt(r->fd, SOL_SOCKET, SO_RCVTIMEO, &brief, sizeof brief);
  if (r->have < 2) {
    if ((n = recv(r->fd, r->head + r->have, 2 - r->have, 0)) <= 0) return NULL;
    if ((r->have += (size_t)n) < 2) return NULL;
  }
  size_t base = r->head[1] & 0x7F;
  size_t header = base == 126 ? 4 : 2; // the server never sends the 64-bit form
  if (r->have < header) {
    if ((n = recv(r->fd, r->head + r->have, header - r->have, 0)) <= 0) return NULL;
    if ((r->have += (size_t)n) < header) return NULL;
  }
  if (r->payload == NULL) {
    r->length = base == 126 ? ((size_t)r->head[2] << 8) | r->head[3] : base;
    r->payload = malloc(r->length + 1);
    assert(r->payload != NULL);
  }
  if (r->got < r->length) {
    if ((n = recv(r->fd, r->payload + r->got, r->length - r->got, 0)) <= 0) return NULL;
    if ((r->got += (size_t)n) < r->length) return NULL;
  }
  char *whole = r->payload;
  whole[r->got] = '\0';
  r->payload = NULL;
  r->got = 0;
  r->have = 0;
  return whole;
}

static void *read_broadcasts(void *arg) {
  Reader *r = arg;
  while (!atomic_load(&r->done)) {
    char *text = reader_frame(r);
    if (text == NULL) {
      usleep(READER_WAIT_US);
      continue;
    }
    if (strcmp(text, "ping") == 0) {
      atomic_fetch_add(&r->pings, 1);
    }
    free(text);
  }
  return NULL;
}

static void wait_for_pings(Reader *readers, int healthy, int expected) {
  for (int round = 0; round < 15000; round++) {
    int settled = 1;
    for (int i = 0; i < healthy; i++) {
      settled = settled && atomic_load(&readers[i].pings) >= expected;
    }
    if (settled) {
      return;
    }
    usleep(READER_WAIT_US);
  }
  assert(0 && "the broadcasts never reached a healthy peer");
}

// "A broadcast to a peer whose socket has stayed full for a second doesn't
// count that peer, and ends its connection": the healthy peers beside it read
// as they go, are counted throughout, and get every broadcast.
static void check_a_stalled_peer_drops_out_alone(int64_t id, int healthy) {
  static char big[WS_BIG_FRAME + 1];
  static Reader readers[8];
  static pthread_t threads[8];
  int frames = 0;
  memset(big, 'x', WS_BIG_FRAME);
  for (int i = 0; i < healthy; i++) {
    readers[i] = (Reader){.fd = ws_upgraded_client(WS_LIFE_PORT)};
    assert(pthread_create(&threads[i], NULL, read_broadcasts, &readers[i]) == 0);
  }
  int stalled = ws_upgraded_client(WS_LIFE_PORT);
  assert(broadcast_until(id, healthy + 1, &frames) == healthy + 1);
  int64_t reached = healthy + 1;
  for (int i = 0; i < 20000 && reached > healthy; i++) {
    reached = websocket_server_broadcast(id, big);
  }
  assert(reached == healthy && "only the healthy peers are counted");
  close(stalled);
  int later = 0;
  assert(broadcast_until(id, healthy, &later) == healthy);
  wait_for_pings(readers, healthy, frames + later);
  for (int i = 0; i < healthy; i++) {
    assert(atomic_load(&readers[i].pings) == frames + later && "every broadcast reached the healthy peer");
    atomic_store(&readers[i].done, true);
    assert(pthread_join(threads[i], NULL) == 0);
    close(readers[i].fd);
  }
  assert(broadcast_until(id, 0, &later) == 0);
}

static const int HEALTHY_COUNTS[] = {1, 3};

void run_websocket_lifecycle_spec_tests(int64_t id) {
  for (size_t i = 0; i < sizeof LIVE_COUNTS / sizeof LIVE_COUNTS[0]; i++) {
    check_the_list_counts_the_live(id, LIVE_COUNTS[i]);
  }
  check_the_full_capacity(id);
  for (size_t i = 0; i < sizeof WELCOME_COUNTS / sizeof WELCOME_COUNTS[0]; i++) {
    check_welcome_comes_first(id, WELCOME_COUNTS[i]);
  }
  for (size_t i = 0; i < sizeof HEALTHY_COUNTS / sizeof HEALTHY_COUNTS[0]; i++) {
    check_a_stalled_peer_drops_out_alone(id, HEALTHY_COUNTS[i]);
  }
  printf("  ok  websocket lifecycle spec permutations\n");
}

#endif // OSPREY_WEBSOCKET_LIFECYCLE_SPEC_TESTS_H
