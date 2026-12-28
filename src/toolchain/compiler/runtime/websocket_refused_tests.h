// The WebSocket entry points when a copy they need is refused memory
// [MEM-REFUSED-STOP]. Included by websocket_frames_tests.c, whose binary has the
// refusing allocator.
#ifndef OSPREY_WEBSOCKET_REFUSED_TESTS_H
#define OSPREY_WEBSOCKET_REFUSED_TESTS_H

int64_t websocket_create_server(int64_t port, char *address, char *path);

static size_t g_refused_copy;

static void refuse_copy(void) { osp_alloc_fail_size(g_refused_copy); }

static void create_a_server(void) {
  _exit(websocket_create_server(18099, (char *)"127.0.0.1", (char *)"/refused-path") > 0 ? 0 : 1);
}

// [MEM-REFUSED-STOP] A server whose address or path cannot be copied ends the
// run by name. Listening on it would read the missing address.
static void check_server_copies_refused(void) {
  g_refused_copy = sizeof "127.0.0.1";
  assert(osp_child_refusal_names(refuse_copy, create_a_server, "refused: websocketCreateServer request_bytes=10"));
  g_refused_copy = sizeof "/refused-path";
  assert(osp_child_refusal_names(refuse_copy, create_a_server, "refused: websocketCreateServer request_bytes=14"));
}

int64_t websocket_connect(char *url);

// [MEM-REFUSED-STOP] "A refusal is never another failure": -9 is out of memory
// and -3 a bad URL. The host and the path refused in turn; nothing is kept.
static void check_client_copies_refused(void) {
  long live = osp_alloc_live();
  for (int before = 0; before < 2; before++) {
    osp_alloc_fail_after(before);
    assert(websocket_connect("ws://127.0.0.1:1/chat") == -9);
    osp_alloc_fail_off();
    assert(osp_alloc_live() == live);
  }
  assert(websocket_connect("ws://127.0.0.1:0/chat") == -3);
}

#endif
