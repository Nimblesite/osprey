#include "http_server_internal.h"
#include "io_error_tests.h"
#include "http_shared.h"
#include "test_alloc.h"
#include <assert.h>
#include <openssl/err.h>
#include <openssl/pem.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>

// Runtime APIs and cross-TU test entry points: http_runtime_tests.h
#include "http_runtime_tests.h"

// Port burned by test_server_handle_exhaustion (see http_server_live_tests.c).
#define SERVER_TEST_PORT test_port(4)

// Creates a loopback server on `port` and asserts the table took it.
static int64_t create_test_server(int64_t port) {
  int64_t server_id = http_create_server(port, (char *)(uintptr_t) "127.0.0.1");
  assert(server_id > 0 && "a valid loopback port must yield a server");
  return server_id;
}

// Brings up a loopback server plus a client aimed at it, ready for requests.
static void start_loopback(int64_t port, HttpRequestHandler handler,
                           int64_t *server_id, int64_t *client_id) {
  *server_id = create_test_server(port);
  assert(http_listen(*server_id, handler) == 0 && "the server must listen");
  char url[64];
  snprintf(url, sizeof(url), "http://127.0.0.1:%" PRId64, port);
  *client_id = http_create_client(url, 5000);
  assert(*client_id > 0 && "a valid loopback URL must yield a client");
}

void test_http_create_client(void) {
  printf("Testing http_create_client...\n");

  // Test valid client creation
  int64_t client_id = http_create_client("http://example.com:8080", 5000);
  assert(client_id > 0);
  printf("✅ Created client with ID: %" PRId64 "\n", client_id);

  // Test invalid URL
  int64_t invalid_client = http_create_client(NULL, 5000);
  assert(invalid_client < 0);
  printf("✅ Correctly rejected NULL URL\n");

  // Test invalid timeout
  int64_t timeout_client = http_create_client("http://example.com", -1);
  assert(timeout_client < 0);
  printf("✅ Correctly rejected negative timeout\n");

  // Clean up
  http_close_client(client_id);
  printf("✅ http_create_client tests passed!\n\n");
}

// Allocation rejection must precede handle exhaustion, and runs before any
// server thread exists: the injector's live count is process-wide, so a
// connection thread a stopped server is still unwinding would skew it. The
// later live loopback exchange proves both services recover after rejection.
static void check_http_creation_allocation_failures(void) {
  long live = osp_alloc_live();
  osp_alloc_fail_next();
  assert(http_create_client("http://127.0.0.1:1", 1) == -3);
  assert(osp_alloc_live() == live);
  osp_alloc_fail_next(); // the server record itself
  assert(http_create_server(SERVER_TEST_PORT,
                            (char *)(uintptr_t) "127.0.0.1") == -3);
  assert(osp_alloc_live() == live);
  osp_alloc_fail_after(1); // the record succeeds; its address copy does not
  assert(http_create_server(SERVER_TEST_PORT,
                            (char *)(uintptr_t) "127.0.0.1") == -3);
  assert(osp_alloc_live() == live &&
         "the half-built record must be released, not abandoned");
  osp_alloc_fail_off();
}

void test_http_create_server(void) {
  printf("Testing http_create_server...\n");
  check_http_creation_allocation_failures();

  // Test valid server creation
  int64_t server_id = create_test_server(test_port(17));
  printf("✅ Created server with ID: %" PRId64 "\n", server_id);

  // Test invalid port
  int64_t invalid_server = http_create_server(0, "127.0.0.1");
  assert(invalid_server < 0);
  printf("✅ Correctly rejected invalid port\n");

  // Test invalid address
  int64_t addr_server = http_create_server(8081, NULL);
  assert(addr_server < 0);
  printf("✅ Correctly rejected NULL address\n");

  // Clean up
  http_stop_server(server_id);
  printf("✅ http_create_server tests passed!\n\n");
}

void test_http_server_lifecycle(void) {
  printf("Testing HTTP server lifecycle...\n");

  // Create server
  int64_t server_id = create_test_server(test_port(18));
  printf("✅ Server created: %" PRId64 "\n", server_id);

  // Start listening
  int64_t listen_result = http_listen(server_id, http_test_server_handler);
  assert(listen_result == 0);
  printf("✅ Server listening started\n");

  // Stop server
  int64_t stop_result = http_stop_server(server_id);
  assert(stop_result == 0);
  printf("✅ Server stopped successfully\n");

  printf("✅ HTTP server lifecycle tests passed!\n\n");
}

// Every RequestReadStatus maps to its exact rejection status and JSON body.
void test_rejection_mapping(void) {
  assert(http_rejection_status(REQUEST_TOO_LARGE) == 413);
  assert(http_rejection_status(REQUEST_TIMED_OUT) == 408);
  assert(http_rejection_status(REQUEST_MALFORMED) == 400);
  assert(http_rejection_status(REQUEST_INCOMPLETE) == 400);
  assert(http_rejection_status(REQUEST_READ_FAILED) == 400);
  assert(http_rejection_status(REQUEST_UNSUPPORTED_FRAMING) == 400);
  assert(strcmp(http_rejection_body(REQUEST_TOO_LARGE),
                "{\"error\":\"HTTP request too large\"}") == 0);
  assert(strcmp(http_rejection_body(REQUEST_TIMED_OUT),
                "{\"error\":\"HTTP request timed out\"}") == 0);
  assert(strcmp(http_rejection_body(REQUEST_UNSUPPORTED_FRAMING),
                "{\"error\":\"unsupported HTTP transfer encoding\"}") == 0);
  assert(strcmp(http_rejection_body(REQUEST_MALFORMED),
                "{\"error\":\"malformed HTTP request\"}") == 0);
  assert(strcmp(http_rejection_body(REQUEST_READ_FAILED),
                "{\"error\":\"malformed HTTP request\"}") == 0);
}

// sanitize_log_token maps every byte outside '!'..'~' to '_', truncates at
// capacity-1, always terminates, and leaves a zero-capacity buffer untouched.
void test_sanitize_log_token(void) {
  char out[16];
  sanitize_log_token("GET", out, sizeof(out));
  assert(strcmp(out, "GET") == 0);
  sanitize_log_token("a b\tc\r\nd", out, sizeof(out));
  assert(strcmp(out, "a_b_c__d") == 0);
  char hostile[] = {'x', 0x1b, 0x7f, (char)0x80, '!', '~', ' ', '\0'};
  sanitize_log_token(hostile, out, sizeof(out));
  assert(strcmp(out, "x___!~_") == 0);
  sanitize_log_token("abcdefghij", out, 4); // truncates to capacity-1
  assert(strcmp(out, "abc") == 0);
  sanitize_log_token(NULL, out, sizeof(out));
  assert(out[0] == '\0');
  char untouched = 'Z';
  sanitize_log_token("anything", &untouched, 0);
  assert(untouched == 'Z');
}

// http_socket_interrupted reflects errno EXACTLY — EINTR and nothing else.
void test_socket_interrupted(void) {
  errno = EINTR;
  assert(http_socket_interrupted() == true);
  errno = 0;
  assert(http_socket_interrupted() == false);
  errno = EAGAIN;
  assert(http_socket_interrupted() == false);
}

// Response handles: invalid and freed handles are rejected with -1/NULL, and
// a slot frees exactly once.
void test_response_handle_rejection(void) {
  assert(OSP_REFUSED(http_response_status(-1), -1, "httpResponseStatus", "no response with that handle"));
  assert(OSP_REFUSED(http_response_status(999999), -1, "httpResponseStatus", "no response with that handle"));
  assert(http_response_body(-1) == NULL);
  assert(http_response_body_bytes(-1) == NULL);
  assert(http_response_body_bytes(999999) == NULL);
  assert(http_response_header(-1, (char *)(uintptr_t) "X") == NULL);
  assert(http_response_free(-1) == -1);
  assert(http_response_free(999999) == -1);
  assert(http_get_response(-1, (char *)(uintptr_t) "/", (char *)(uintptr_t) "") <
         0); // invalid client id
}

// Asserts the handle's status, body and its `name: value` header, releasing
// the two borrowed views. The caller still owns the handle.
static void check_response(int64_t handle, int64_t status, const char *body,
                           const char *name, const char *value) {
  assert(http_response_status(handle) == status);
  char *seen_body = http_response_body(handle);
  assert(seen_body != NULL && strcmp(seen_body, body) == 0);
  osp_release(seen_body);
  char *seen_header = http_response_header(handle, (char *)(uintptr_t) name);
  assert(seen_header != NULL && strcmp(seen_header, value) == 0);
  osp_release(seen_header);
}

// In-process loopback exchange: a REAL server thread, a REAL client request,
// and byte-exact status/body/header assertions through the response handle
// accessors. Runs LAST: it exercises the full request path end to end.
static HttpResponse g_live_response;

// Fills the shared response stub that the live handlers hand back.
static HttpResponse *live_response(int64_t status, const char *headers,
                                   const char *partial_body) {
  g_live_response.status = status;
  g_live_response.headers = (char *)(uintptr_t) headers;
  g_live_response.contentType = (char *)(uintptr_t) "text/plain";
  g_live_response.streamFd = -1;
  g_live_response.isComplete = true;
  g_live_response.partialBody = (char *)(uintptr_t) partial_body;
  return &g_live_response;
}

static HttpResponse *live_handler(char *method, char *path, char *headers,
                                  char *body) {
  (void)headers;
  (void)body;
  assert(strcmp(method, "GET") == 0);
  assert(strcmp(path, "/ping") == 0);
  return live_response(200, "X-Test: yes\r\nX-Dup: first\r\nX-Dup: second\r\n", "pong");
}

#define LIVE_PORT test_port(0)
#define LIVE_TRIES 50

// Cross-TU forwarders for the allocation injector: test_alloc.h's arming
// controls are static inline in this TU, so other suite TUs reach them only
// through these out-of-line symbols (same pattern as http_test_server_handler).
void test_alloc_fail_off(void) { osp_alloc_fail_off(); }
void test_alloc_fail_size(size_t bytes) { osp_alloc_fail_size(bytes); }
void test_alloc_fail_after(long successes) { osp_alloc_fail_after(successes); }
long test_alloc_live(void) { return osp_alloc_live(); }

void test_live_loopback_exchange(void) {
  printf("Testing live loopback HTTP exchange...\n");
  int64_t server_id = 0, client_id = 0;
  start_loopback(LIVE_PORT, live_handler, &server_id, &client_id);
  int64_t handle = -1;
  for (int i = 0; i < LIVE_TRIES && handle < 0; i++) {
    handle = http_get_response(client_id, (char *)(uintptr_t) "/ping",
                               (char *)(uintptr_t) "");
    if (handle < 0) {
      usleep(100000); // listener thread may still be binding
    }
  }
  assert(handle >= 0);
  check_response(handle, 200, "pong", "X-Test", "yes");
  char *missing = http_response_header(handle, (char *)(uintptr_t) "X-Absent");
  assert(missing == NULL && "an absent header must not be invented");
  // [HTTP-RESPONSE-HANDLE] "httpResponseBody returns a copy": two reads are two
  // buffers, and what the caller does to one never reaches the other.
  char *first = http_response_body(handle);
  char *second = http_response_body(handle);
  assert(first != NULL && second != NULL && first != second);
  first[0] = 'P';
  assert(strcmp(second, "pong") == 0 && strcmp(first, "Pong") == 0);
  osp_release(first);
  osp_release(second);
  // Header lookup is by whole name, in any case, and the first line wins.
  assert(http_response_header(handle, (char *)(uintptr_t) "X-Test ") == NULL);
  assert(http_response_header(handle, (char *)(uintptr_t) "X-Test:") == NULL);
  char *dup = http_response_header(handle, (char *)(uintptr_t) "x-DUP");
  assert(dup != NULL && strcmp(dup, "first") == 0 && "the first of repeated lines is the value");
  osp_release(dup);
  assert(http_response_free(handle) == 0);
  assert(http_response_free(handle) == -1); // double free rejected
  assert(http_response_body(handle) == NULL);
  http_close_client(client_id);
  http_stop_server(server_id);
  printf("✅ Live loopback exchange passed!\n\n");
}

// http_post_response is the POST twin of http_get_response: the request body
// reaches the handler and the response body/headers are retained behind the
// returned handle [HTTP-RESPONSE-HANDLE].
static char g_post_seen_body[MAX_HTTP_BUFFER];
static char g_post_seen_method[8];

static HttpResponse *post_handler(char *method, char *path, char *headers,
                                  char *body) {
  (void)headers;
  snprintf(g_post_seen_method, sizeof(g_post_seen_method), "%s", method);
  snprintf(g_post_seen_body, sizeof(g_post_seen_body), "%s", body ? body : "");
  // [HTTP-RESPONSE-HANDLE] "including non-success HTTP responses; the caller
  // inspects the status before interpreting the body": /fail answers 500.
  bool failing = strcmp(path, "/fail") == 0;
  return live_response(failing ? 500 : 201, "X-Echo: posted\r\n", failing ? "boom" : "created");
}

#define POST_PORT test_port(6)

// The table keeps handles 1 to 1023. The request that finds it full is answered with an error that
// says so, never with another response's handle, and freeing one handle makes room for one more.
enum { RESPONSE_HANDLES = 1023, RESPONSE_TABLE_FULL = -10 };

static int64_t submit_once(int64_t client_id) {
  return http_post_response(client_id, (char *)(uintptr_t) "/submit", (char *)(uintptr_t) "x",
                            (char *)(uintptr_t) "");
}

static void expect_full_table_refuses(int64_t client_id) {
  for (int64_t handle = 1; handle <= RESPONSE_HANDLES; handle++)
    assert(submit_once(client_id) == handle);
  assert(submit_once(client_id) == RESPONSE_TABLE_FULL);
  assert(strstr(osp_io_error(), "response handle table full") != NULL);
  assert(http_response_status(1) == 201 && http_response_free(1) == 0);
  assert(submit_once(client_id) == 1 && "a freed handle is the one given next");
  for (int64_t handle = 1; handle <= RESPONSE_HANDLES; handle++)
    assert(http_response_free(handle) == 0);
}

void test_post_response_loopback(void) {
  printf("Testing http_post_response loopback...\n");
  int64_t server_id = 0, client_id = 0;
  start_loopback(POST_PORT, post_handler, &server_id, &client_id);
  int64_t handle = -1;
  for (int i = 0; i < LIVE_TRIES && handle < 0; i++) {
    handle = http_post_response(client_id, (char *)(uintptr_t) "/submit",
                                (char *)(uintptr_t) "payload-42",
                                (char *)(uintptr_t) "");
    if (handle < 0) {
      usleep(100000);
    }
  }
  assert(handle >= 1);
  assert(strcmp(g_post_seen_method, "POST") == 0);
  assert(strcmp(g_post_seen_body, "payload-42") == 0);
  check_response(handle, 201, "created", "X-Echo", "posted");
  assert(http_response_free(handle) == 0);
  // A POST the server refuses still answers a handle, with its status to read first.
  handle = http_post_response(client_id, (char *)(uintptr_t) "/fail",
                              (char *)(uintptr_t) "", (char *)(uintptr_t) "");
  assert(handle >= 1 && "a non-success POST is a response, not a transport failure");
  check_response(handle, 500, "boom", "X-Echo", "posted");
  assert(strcmp(g_post_seen_body, "") == 0 && "an empty POST body arrives empty");
  assert(http_response_free(handle) == 0);
  expect_full_table_refuses(client_id);
  http_close_client(client_id);
  http_stop_server(server_id);
  printf("✅ http_post_response loopback passed!\n\n");
}

void test_client_handle_bounds(void) {
  assert(http_get(-1, (char *)(uintptr_t) "/x", (char *)(uintptr_t) "") == -1);
  assert(http_get(0, (char *)(uintptr_t) "/x", (char *)(uintptr_t) "") == -1);
  assert(http_get(MAX_CLIENTS, (char *)(uintptr_t) "/x",
                  (char *)(uintptr_t) "") == -1);
  assert(http_get(MAX_CLIENTS + 4096, (char *)(uintptr_t) "/x",
                  (char *)(uintptr_t) "") == -1);
  assert(http_close_client(-1) == -1);
  assert(http_close_client(MAX_CLIENTS + 4096) == -1);
  assert(http_get(MAX_CLIENTS - 1, (char *)(uintptr_t) "/x",
                  (char *)(uintptr_t) "") == -1); // in range, empty slot
  assert(http_close_client(MAX_CLIENTS - 1) == 0); // closing one is a no-op
}

// get_next_id() is a process-global counter shared with servers and sockets.
// Once it passes MAX_CLIENTS the table cannot hold the handle, and creation
// must SAY SO instead of writing past the end of clients[]. Runs LAST: it
// burns the shared id space that every other handle type draws from.
void test_client_handle_exhaustion(void) {
  int64_t last = 0;
  for (int i = 0; i < MAX_CLIENTS + 8; i++) {
    last = http_create_client((char *)(uintptr_t) "http://127.0.0.1:1", 1);
    if (last < 0) {
      break;
    }
    assert(http_close_client(last) == 0);
  }
  assert(last == -5); // handle table exhausted, nothing written out of bounds
  assert(http_create_client((char *)(uintptr_t) "http://127.0.0.1:1", 1) == -5);
}

// The server table is finite and its exhaustion is REPORTED. The id counter is
// shared with clients, so by this point it is already past the table -- and a
// create that answered with an out-of-range id would write servers[id] outside
// the array, which is exactly the defect the client handles carried.
void test_server_handle_exhaustion(void) {
  assert(http_create_server(SERVER_TEST_PORT,
                            (char *)(uintptr_t) "127.0.0.1") == -3);
  assert(http_create_server(1, (char *)(uintptr_t) "127.0.0.1") == -3);
}

void run_all_http_tests(void) {
  printf("🧪 Starting HTTP Runtime Test Suite\n");
  printf("=====================================\n\n");

  // First, before any thread exists: it counts every live allocation, and a
  // detached server thread an earlier test stopped frees its TLS through the
  // same counted malloc while it exits.
  test_spawn_with_handlers_survives_every_failed_allocation();
  test_http_create_client();
  test_http_create_server();
  test_http_server_lifecycle();
  test_rejection_mapping();
  test_sanitize_log_token();
  test_socket_interrupted();
  test_response_handle_rejection();
  test_client_chunked_response();
  test_client_binary_response_body_bytes();
  test_client_status_line_handling();
  test_client_methods_and_body();
  test_client_large_request_body();
  test_client_peer_closes_during_body();
  test_client_transport_failures();
  test_client_large_response();
  test_client_malformed_chunks();
  test_chunked_decoder();
  test_response_framing();
  test_response_read_bounds();
  test_client_response_allocation_failures(); // arms the alloc injector; runs before anything reallocate-hungry
  test_client_tls_handshake_failure();
  test_client_handle_bounds();
  test_server_rejects_bad_requests();
  test_server_self_stop_from_handler();
  test_server_handle_bounds();
  test_client_gone_follows_the_served_client();
  test_keep_alive_waits_for_its_listeners();
  test_server_serves_a_client_while_another_is_silent();
  test_server_keeps_alive_as_node_does();
  test_server_ends_half_closed_and_pipelined_connections();
  test_server_stop_ends_idle_connections();
  test_server_serves_concurrent_keep_alive_clients();
  test_server_serves_others_while_a_handler_waits();
  test_server_names_statuses_as_node_does();
  test_server_head_is_framed_once_in_the_handlers_order();
  test_server_answers_503_when_a_timed_handler_overruns();
  test_server_write_deadline_closes_a_stalled_response();
  test_live_loopback_exchange();    // full end-to-end request path
  test_post_response_loopback();    // POST body retained behind a handle
  test_client_tls_peer_verification(); // untrusted/wrong-host certs rejected
  test_server_labels_an_unparseable_request();
  test_closure_listener_serves_requests(); // closure bridge, real clients
  test_closure_listen_rejections();        // and its documented refusals
  test_stop_server_with_client_connected(); // foreign stop tears the client down
  // The three below burn finite id spaces and are permanent for the process.
  test_listener_spawn_failure_is_reported();
  test_client_handle_exhaustion();           // burns the shared HTTP id space
  test_server_handle_exhaustion();           // observes that same exhaustion

  printf("🎉 All HTTP runtime tests passed!\n");
  printf("=====================================\n");
}

int main(void) {
  run_all_http_tests();
  return 0;
}

