#ifndef HTTP_RUNTIME_TESTS_H
#define HTTP_RUNTIME_TESTS_H

#include "collection_runtime.h"
#include "memory_hooks.h"
#include "string_runtime.h"
#include "http_shared.h"
#include "io_error.h"
#include "test_loopback.h"
#include <assert.h>
#include <stdatomic.h>
#include <string.h>

// Shared declarations for the HTTP runtime suite TUs (http_runtime_tests.c,
// http_origin_tests.c, http_tls_tests.c, http_server_live_tests.c), which link
// into one suite binary.

// Runtime APIs under test.
extern int64_t http_create_client(char *base_url, int64_t timeout);
extern int64_t http_close_client(int64_t client_id);
extern int64_t http_get(int64_t client_id, char *path, char *headers);
extern int64_t http_post(int64_t client_id, char *path, char *body,
                         char *headers);
extern int64_t http_put(int64_t client_id, char *path, char *body,
                        char *headers);
extern int64_t http_delete(int64_t client_id, char *path, char *headers);

extern int64_t http_create_server(int64_t port, char *address);
extern int64_t http_listen(int64_t server_id, HttpRequestHandler handler);
extern int64_t http_listen_timed(int64_t server_id, HttpRequestHandler handler,
                                  int64_t deadline_ms);
extern int64_t http_stop_server(int64_t server_id);

extern int64_t http_get_response(int64_t client_id, char *path, char *headers);
extern int64_t http_post_response(int64_t client_id, char *path, char *body,
                                  char *headers);
extern int64_t http_response_status(int64_t handle);
extern char *http_response_body(int64_t handle);
extern OspreyList *http_response_body_bytes(int64_t handle);
extern char *http_response_header(int64_t handle, char *name);
extern int64_t http_response_free(int64_t handle);

// Defined in http_server_live_tests.c; the lifecycle test needs a real
// callback now that http_listen is declared with its true signature.
HttpResponse *http_test_server_handler(char *method, char *path,
                                       char *headers, char *body);

// Raw loopback client helpers, used by both live-server TUs: connect to a
// listener on `port`, read one reply to EOF, and one full exchange.
int server_test_connect(int port);
void server_test_read_to_eof(int fd, char *out, size_t capacity);
void server_test_exchange(int port, const char *request, char *reply,
                          size_t capacity);
void http_test_await_claimed_client(int64_t server_id);

// A NUL-terminated body of `size` copies of `fill`, defined in
// tests/http_origin.c; the caller frees it.
char *http_test_filled_body(size_t size, char fill);

// A heap copy of `bytes[0..len]` with a trailing NUL so sanitizer builds trap
// any read past the end; the caller frees it.
static inline char *http_test_copy_bytes(const char *bytes, size_t len) {
  char *raw = malloc(len + 1);
  assert(raw != NULL);
  memcpy(raw, bytes, len);
  raw[len] = '\0';
  return raw;
}

// Asserts `handle` is a response whose body is exactly `want`, then frees it.
void http_test_expect_reply(int64_t handle, const char *want);

// Asserts the runtime string `got` is exactly `want`, then releases it.
void http_test_expect_text(char *got, const char *want);

// Drives every single-byte delete, replace, and insert mutation (plus optional
// prefix truncations) of `src[0..len]` through `visit`.
static inline void http_test_mutate_bytes(const char *src, size_t len,
                                          bool include_prefixes,
                                          void (*visit)(const char *, size_t)) {
  char mutated[256];
  assert(len + 1 < sizeof(mutated));
  for (size_t at = 0; at < len; at++) {
    if (include_prefixes) {
      visit(src, at);
    }
    memcpy(mutated, src, at);
    memcpy(mutated + at, src + at + 1, len - at - 1);
    visit(mutated, len - 1);
    for (int byte = 0; byte < 256; byte++) {
      memcpy(mutated, src, len);
      mutated[at] = (char)byte;
      visit(mutated, len);
      memcpy(mutated, src, at);
      mutated[at] = (char)byte;
      memcpy(mutated + at + 1, src + at, len - at);
      visit(mutated, len + 1);
    }
  }
  if (include_prefixes) {
    visit(src, len);
  }
}

// A raw TCP origin answering with exact bytes, NULs included, defined in
// http_origin_tests.c.
#define ORIGIN_PORT test_port(3)

typedef struct {
  int listen_fd;
  const char *reply; // NULL: accept and close without writing a byte
  size_t reply_len;
  unsigned reply_delay_us; // wait this long before replying
  atomic_bool *request_taken; // when set: flipped true once the request has been read
  atomic_bool *release_reply; // when set: origin waits for this before sending the reply
  bool hold_open; // keep the socket open after replying, until the client leaves
  unsigned drip_us; // send one byte at a time, this far apart
  bool raw_request; // the peer speaks no HTTP (a TLS hello): take one segment, then reply
  size_t trickle_bytes; // when set: read this much at a time, trickle_us apart,
  unsigned trickle_us;  // until the client leaves, and never reply
  bool peer_closed; // the client closed while the origin was still exchanging bytes
  char request[MAX_HTTP_BUFFER];
  pthread_t thread;
} ScriptedOrigin;

typedef long (*origin_receive)(void *conn, char *out, size_t capacity);
void origin_read_request_via(void *conn, origin_receive receive, char *out, size_t capacity);
void origin_read_request(int fd, char *out, size_t capacity);
void origin_start(ScriptedOrigin *origin, const char *reply);
void origin_start_bytes(ScriptedOrigin *origin, const char *reply, size_t len);
void origin_stop(ScriptedOrigin *origin);
int64_t origin_client(void);

// One exchange per call on shared_origin_client, each its own origin. Handles are
// never reused, so the hundreds of cases share one client rather than spend handles.
extern int64_t shared_origin_client;
extern bool origin_holds_connections;
extern unsigned origin_drip_us;
extern bool origin_last_peer_closed;
int64_t origin_exchange(const char *reply, size_t len);
void expect_response_n(const char *reply, size_t len, int64_t status, const char *body);
void expect_failure_n(const char *reply, size_t len, int64_t code, const char *message);
void expect_refused_n(const char *reply, size_t len, const char *message);

void expect_response_bytes_n(const char *reply, size_t len, int64_t status,
                             const char *body, size_t body_len);

#define EXPECT_REFUSED(reply, message) \
  expect_refused_n(reply, sizeof(reply) - 1, message)
#define EXPECT_RESPONSE(reply, status, body) \
  expect_response_bytes_n(reply, sizeof(reply) - 1, status, body, sizeof(body) - 1)

// Test entry points, invoked in order by run_all_http_tests (main TU).
// The first two drive the allocation injector that lives in the main TU.
void test_alloc_fail_off(void);
void test_alloc_fail_size(size_t bytes);
void test_alloc_fail_after(long successes);
long test_alloc_live(void);
void test_http_create_client(void);
void test_http_create_server(void);
void test_http_server_lifecycle(void);
void test_rejection_mapping(void);
void test_sanitize_log_token(void);
void test_socket_interrupted(void);
void test_response_handle_rejection(void);
void test_live_loopback_exchange(void);
void test_post_response_loopback(void);
void test_client_handle_bounds(void);
void test_client_handle_exhaustion(void);
void test_client_chunked_response(void);
void test_client_binary_response_body_bytes(void);
void test_client_status_line_handling(void);
void test_client_methods_and_body(void);
void test_client_large_request_body(void);
void test_client_peer_closes_during_body(void);
void test_client_transport_failures(void);
void test_client_large_response(void);
void test_client_malformed_chunks(void);
void test_chunked_decoder(void);
void test_response_framing(void);
void test_response_read_bounds(void);
void expect_scan_agrees(const char *bytes, size_t len);
void test_client_response_allocation_failures(void);
void test_client_tls_handshake_failure(void);
void test_client_tls_peer_verification(void);
void test_server_rejects_bad_requests(void);
void test_server_self_stop_from_handler(void);
void test_server_handle_bounds(void);
void test_server_labels_an_unparseable_request(void);
void test_closure_listener_serves_requests(void);
void test_closure_listen_rejections(void);
void test_stop_server_with_client_connected(void);
void test_spawn_with_handlers_survives_every_failed_allocation(void);
void test_listener_spawn_failure_is_reported(void);
void test_client_gone_follows_the_served_client(void);
void test_keep_alive_waits_for_its_listeners(void);
// [HTTP-SERVER-CONNECTIONS] http_server_connection_tests.c
void test_server_serves_a_client_while_another_is_silent(void);
void test_server_keeps_alive_as_node_does(void);
void test_server_ends_half_closed_and_pipelined_connections(void);
void test_server_stop_ends_idle_connections(void);
void test_server_serves_concurrent_keep_alive_clients(void);
void test_server_serves_others_while_a_handler_waits(void);
void test_server_names_statuses_as_node_does(void);
void test_server_head_is_framed_once_in_the_handlers_order(void);
void test_server_answers_503_when_a_timed_handler_overruns(void);
void test_server_write_deadline_closes_a_stalled_response(void);
void test_server_handle_exhaustion(void);

#endif // HTTP_RUNTIME_TESTS_H
