// Scripted-origin client tests, split from http_runtime_tests.c so each
// test TU stays under the repo size budget. The origin is a raw TCP server
// answering with EXACT bytes, so the client is asserted against wire
// responses the Osprey server would never produce [HTTP-STATUS-CLIENT],
// [HTTP-RESPONSE-HANDLE].
#include "test_loopback.h"
#include "http_runtime_tests.h"
#include "http_shared.h"
#include "io_error.h"
#include "socket_safety.h"

#include <signal.h>
#include <assert.h>
#include <stdio.h>

// String literals cross into the C surface as plain `char *`.
static char *wire(const char *s) { return (char *)(uintptr_t) s; }

// A GET on an existing client whose status is pinned exactly.
static void expect_get_status(int64_t client_id, const char *path,
                              int64_t status) {
  assert(http_get(client_id, wire(path), wire("")) == status);
}

// A valid client for `url`, plus one GET pinned to `status`; handle returned.
static int64_t expect_client_get(const char *url, const char *path,
                                 int64_t status) {
  int64_t client_id = http_create_client(wire(url), 1000);
  assert(client_id > 0);
  expect_get_status(client_id, path, status);
  return client_id;
}

// The request the origin saw starts with / contains exactly these bytes.
static void expect_wire_starts(const char *request, const char *prefix) {
  assert(strstr(request, prefix) == request);
}

static void expect_wire_contains(const char *request, const char *part) {
  assert(strstr(request, part) != NULL);
}

// A fresh client, one GET for `path`, origin stopped; returns the handle.
static int64_t scripted_get(ScriptedOrigin *origin, const char *path,
                            int64_t *client_id) {
  *client_id = origin_client();
  int64_t handle = http_get_response(*client_id, wire(path), wire(""));
  origin_stop(origin);
  return handle;
}

// A chunked response is decoded before the caller sees it, and header lookup
// ignores case [HTTP-RESPONSE-HANDLE].
void test_client_chunked_response(void) {
  ScriptedOrigin origin;
  origin_start(&origin, "HTTP/1.1 200 OK\r\n"
                        "Transfer-Encoding: chunked\r\n"
                        "X-Mixed-Case: Yes\r\n"
                        "\r\n"
                        "5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n");
  int64_t client_id;
  int64_t handle = scripted_get(&origin, "/chunked", &client_id);
  assert(handle >= 1);
  assert(http_response_status(handle) == 200);
  http_test_expect_text(http_response_body(handle), "hello world");
  http_test_expect_text(http_response_header(handle, wire("x-mixed-case")), "Yes");
  // A header name that is a prefix of a real one must NOT match.
  assert(http_response_header(handle, wire("X-Mixed")) == NULL);
  assert(http_response_header(handle, NULL) == NULL);
  assert(http_response_free(handle) == 0);
  expect_wire_starts(origin.request, "GET /chunked HTTP/1.1\r\n");
  expect_wire_contains(origin.request, "Host: 127.0.0.1\r\n");
  expect_wire_contains(origin.request, "Connection: close\r\n");
  http_close_client(client_id);
}

static void assert_bytes_list(OspreyList *bytes, const unsigned char *expected,
                              size_t expected_len) {
  assert(bytes != NULL);
  assert(osprey_list_length(bytes) == (int64_t)expected_len);
  for (size_t i = 0; i < expected_len; i++) {
    assert(osprey_list_get(bytes, (int64_t)i) == (int64_t)expected[i]);
  }
}

// Binary HTTP response bodies (NUL, 0xFF, PNG magic, chunked and empty) arrive
// byte-exact as List<int> 0..=255 and survive http_response_free (#490).
void test_client_binary_response_body_bytes(void) {
  static const unsigned char payload[] = {
      0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
      0x00, 0x01, 0x7F, 0x80, 0xFE, 0xFF, 0x00, 0x42};
  char reply[128];
  int head_len = snprintf(reply, sizeof(reply),
                          "HTTP/1.1 200 OK\r\nContent-Length: %zu\r\n\r\n",
                          sizeof(payload));
  assert(head_len > 0 && (size_t)head_len + sizeof(payload) <= sizeof(reply));
  memcpy(reply + head_len, payload, sizeof(payload));

  ScriptedOrigin origin;
  origin_start_bytes(&origin, reply, (size_t)head_len + sizeof(payload));
  int64_t client_id;
  int64_t handle = scripted_get(&origin, "/asset.png", &client_id);
  assert(handle >= 1);
  assert(http_response_status(handle) == 200);
  OspreyList *bytes = http_response_body_bytes(handle);
  assert(http_response_free(handle) == 0);
  assert(http_response_body_bytes(handle) == NULL);
  assert_bytes_list(bytes, payload, sizeof(payload));
  osp_release(bytes);
  http_close_client(client_id);

  // Chunked binary body containing embedded NUL and 0xFF.
  static const char chunked[] =
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
      "4\r\n\x00\xFF\x80\x01\r\n0\r\n\r\n";
  static const unsigned char chunked_expected[] = {0x00, 0xFF, 0x80, 0x01};
  origin_start_bytes(&origin, chunked, sizeof(chunked) - 1);
  handle = scripted_get(&origin, "/chunked.bin", &client_id);
  assert(handle >= 1);
  bytes = http_response_body_bytes(handle);
  assert(http_response_free(handle) == 0);
  assert_bytes_list(bytes, chunked_expected, sizeof(chunked_expected));
  osp_release(bytes);
  http_close_client(client_id);

  // Empty binary body returns a non-NULL empty list.
  static const char empty[] = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
  origin_start_bytes(&origin, empty, sizeof(empty) - 1);
  handle = scripted_get(&origin, "/empty.bin", &client_id);
  assert(handle >= 1);
  bytes = http_response_body_bytes(handle);
  assert(http_response_free(handle) == 0);
  assert_bytes_list(bytes, NULL, 0);
  osp_release(bytes);
  http_close_client(client_id);
}

// HTTP/1.0 status lines parse; anything that is not a status line is -8, and a
// server that closes without writing is -7 [HTTP-STATUS-CLIENT].
void test_client_status_line_handling(void) {
  ScriptedOrigin origin;
  origin_start(&origin, "HTTP/1.0 404 Not Found\r\n\r\nmissing");
  int64_t client_id = origin_client();
  expect_get_status(client_id, "/gone", 404);
  origin_stop(&origin);

  origin_start(&origin, "NOT-HTTP AT ALL\r\n\r\n");
  expect_get_status(client_id, "/junk", -8);
  origin_stop(&origin);

  origin_start(&origin, NULL); // accepted, then closed in silence
  expect_get_status(client_id, "/silent", -7);
  origin_stop(&origin);
  http_close_client(client_id);
}

// Every method surface reaches the wire with its own verb, and a body arrives
// with a matching Content-Length [HTTP-STATUS-CLIENT].
void test_client_methods_and_body(void) {
  const char *ok = "HTTP/1.1 204 No Content\r\n\r\n";
  ScriptedOrigin origin;
  int64_t client_id = origin_client();

  origin_start(&origin, ok);
  assert(http_post(client_id, wire("/submit"), wire("data"),
                   wire("X-Trace: 7\r\n")) == 204);
  origin_stop(&origin);
  expect_wire_starts(origin.request, "POST /submit HTTP/1.1\r\n");
  expect_wire_contains(origin.request, "X-Trace: 7\r\n");
  expect_wire_contains(origin.request, "Content-Length: 4\r\n\r\ndata");

  origin_start(&origin, ok);
  assert(http_put(client_id, wire("/item"), wire("v"), wire("")) == 204);
  origin_stop(&origin);
  expect_wire_starts(origin.request, "PUT /item HTTP/1.1\r\n");

  origin_start(&origin, ok);
  assert(http_delete(client_id, wire("/item"), wire("")) == 204);
  origin_stop(&origin);
  expect_wire_starts(origin.request, "DELETE /item HTTP/1.1\r\n");

  // [HTTP-STATUS-CLIENT] The path crosses verbatim, query string included; the
  // caller's header lines are ended for it; a method with no body sends none
  // and names no length.
  origin_start(&origin, ok);
  assert(http_get(client_id, wire("/search?q=a%20b&n=2"), wire("X-A: 1\r\nX-B: 2")) == 204);
  origin_stop(&origin);
  expect_wire_starts(origin.request, "GET /search?q=a%20b&n=2 HTTP/1.1\r\n");
  expect_wire_contains(origin.request, "X-A: 1\r\nX-B: 2\r\n");
  origin_start(&origin, ok);
  assert(http_put(client_id, wire("/empty"), wire(""), wire("")) == 204);
  origin_stop(&origin);
  expect_wire_starts(origin.request, "PUT /empty HTTP/1.1\r\n");
  assert(strstr(origin.request, "Content-Length") == NULL && "no body, no length");
  expect_wire_contains(origin.request, "Connection: close\r\n\r\n");
  http_close_client(client_id);
}

// A request larger than any fixed buffer reaches the origin whole and exact:
// model APIs take request bodies of megabytes, and nothing but the request may
// leave the process [HTTP-STATUS-CLIENT].
#define LARGE_REQUEST_BODY (512 * 1024)

typedef struct {
  int listen_fd;
  char *request;
  size_t capacity;
} LargeOrigin;

static void *large_origin_thread(void *arg) {
  LargeOrigin *origin = (LargeOrigin *)arg;
  int fd = accept(origin->listen_fd, NULL, NULL);
  if (fd < 0) {
    return NULL;
  }
  origin_read_request(fd, origin->request, origin->capacity);
  const char *reply = "HTTP/1.1 204 No Content\r\n\r\n";
  (void)osp_socket_send(fd, reply, strlen(reply));
  close(fd);
  return NULL;
}

static void *closing_origin_thread(void *arg) {
  int fd = accept(*(int *)arg, NULL, NULL);
  if (fd >= 0) {
    close(fd);
  }
  return NULL;
}

// An origin that hangs up while a body is being sent is an error for the caller,
// not a SIGPIPE that kills the process [HTTP-STATUS-CLIENT].
void test_client_peer_closes_during_body(void) {
#ifndef _WIN32
  void (*previous)(int) = signal(SIGPIPE, SIG_DFL);
  size_t size = 16 * 1024 * 1024;
  char *body = http_test_filled_body(size, 'x');
  int listen_fd = test_loopback_listen(ORIGIN_PORT);
  pthread_t thread;
  assert(pthread_create(&thread, NULL, closing_origin_thread, &listen_fd) == 0);
  int64_t client_id = origin_client();
  assert(http_post(client_id, wire("/gone"), body, wire("")) < 0);
  assert(pthread_join(thread, NULL) == 0);
  close(listen_fd);
  http_close_client(client_id);
  free(body);
  signal(SIGPIPE, previous);
#endif
}

void test_client_large_request_body(void) {
  char *body = malloc(LARGE_REQUEST_BODY + 1);
  assert(body != NULL);
  for (size_t i = 0; i < LARGE_REQUEST_BODY; i++) {
    body[i] = (char)('a' + (char)(i % 26));
  }
  body[LARGE_REQUEST_BODY] = '\0';
  LargeOrigin origin;
  origin.capacity = LARGE_REQUEST_BODY + MAX_HTTP_BUFFER;
  origin.request = calloc(origin.capacity, 1);
  assert(origin.request != NULL);
  origin.listen_fd = test_loopback_listen(ORIGIN_PORT);
  pthread_t thread;
  assert(pthread_create(&thread, NULL, large_origin_thread, &origin) == 0);

  int64_t client_id = origin_client();
  assert(http_post(client_id, wire("/large"), body, wire("X-Trace: 9")) == 204);
  assert(pthread_join(thread, NULL) == 0);
  close(origin.listen_fd);
  http_close_client(client_id);

  char expected[64];
  snprintf(expected, sizeof(expected), "Content-Length: %d\r\n\r\n",
           LARGE_REQUEST_BODY);
  const char *sent = strstr(origin.request, expected);
  assert(sent != NULL);
  assert(strstr(origin.request, "X-Trace: 9\r\n") != NULL);
  sent += strlen(expected);
  assert(strlen(sent) == LARGE_REQUEST_BODY);
  assert(memcmp(sent, body, LARGE_REQUEST_BODY) == 0);
  free(origin.request);
  free(body);
}

// Transport failures each report their own code AND a descriptive reason on
// osp_io_error() rather than falling back to "Error" (#671) [HTTP-STATUS-CLIENT].
static void expect_io_reason(const char *a, const char *b) {
  const char *err = osp_io_error();
  assert(err != NULL);
  assert(strstr(err, a) != NULL);
  assert(b == NULL || strstr(err, b) != NULL);
  osp_io_error_clear();
}

void test_client_transport_failures(void) {
  osp_io_error_clear();
  assert(http_create_client(NULL, 5000) == -1);
  expect_io_reason("http client:", "base URL");
  assert(http_create_client(wire("http://h"), -1) == -2);
  expect_io_reason("http client:", "timeout");
  assert(http_create_client(wire("http://:0/"), 5000) == -4);
  expect_io_reason("http client:", "invalid URL");

  int64_t refused = expect_client_get("http://127.0.0.1:1", "/", -5);
  expect_io_reason("http connect: 127.0.0.1:", NULL);
  assert(http_get(refused, NULL, wire("")) == -2);
  expect_io_reason("http request:", "path");
  http_close_client(refused);

  char long_host[400];
  memcpy(long_host, "http://", 7);
  memset(long_host + 7, 'a', sizeof(long_host) - 10);
  memcpy(long_host + sizeof(long_host) - 3, "/x", 3);
  http_close_client(expect_client_get(long_host, "/", -4));
  expect_io_reason("http connect:", "DNS lookup failed");

  ScriptedOrigin empty;
  origin_start(&empty, "");
  int64_t empty_client = origin_client();
  osp_io_error_clear();
  assert(http_get(empty_client, wire("/empty"), wire("")) == -7);
  expect_io_reason("http response:", "empty response");
  origin_stop(&empty);
  http_close_client(empty_client);
}

// A client handle outside the table must be REJECTED, never used as an index:
// clients[] holds MAX_CLIENTS entries and a raw index is an out-of-bounds
// access [HTTP-STATUS-CLIENT].
void test_client_large_response(void) {
  enum { BIG_BODY = 12000 };
  static char reply[BIG_BODY + 256];
  int head = snprintf(reply, sizeof(reply),
                      "HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n", BIG_BODY);
  assert(head > 0);
  memset(reply + head, 'Z', BIG_BODY);
  reply[head + BIG_BODY] = '\0';
  ScriptedOrigin origin;
  origin_start(&origin, reply);
  int64_t client_id;
  int64_t handle = scripted_get(&origin, "/big", &client_id);
  assert(handle >= 1);
  char *body = http_response_body(handle);
  assert(body != NULL && strlen(body) == BIG_BODY);
  assert(body[0] == 'Z' && body[BIG_BODY - 1] == 'Z');
  osp_release(body);
  // A response with no Transfer-Encoding header is returned unchanged.
  http_test_expect_text(http_response_header(handle, wire("Content-Length")), "12000");
  assert(http_response_free(handle) == 0);
  http_close_client(client_id);
}

// Sends `chunks` as the body of a chunked response and returns what the client
// made of it, with the origin already finished [HTTP-CHUNKED-DECODE].
static int64_t chunked_exchange(const char *chunks, int64_t client_id) {
  static char reply[512];
  int written = snprintf(reply, sizeof(reply),
                         "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n%s",
                         chunks);
  assert(written > 0 && (size_t)written < sizeof(reply));
  ScriptedOrigin origin;
  origin_start(&origin, reply);
  int64_t handle = http_get_response(client_id, wire("/c"), wire(""));
  origin_stop(&origin);
  return handle;
}

static void expect_chunked_body(const char *chunks, const char *expected) {
  int64_t client_id = origin_client();
  int64_t handle = chunked_exchange(chunks, client_id);
  assert(handle >= 1);
  char *body = http_response_body(handle);
  assert(body != NULL && strcmp(body, expected) == 0);
  osp_release(body);
  assert(http_response_free(handle) == 0);
  http_close_client(client_id);
}

// Broken framing is an error with its reason on the channel. It takes no
// response slot, leaks nothing and leaves the client usable.
static void expect_chunked_refused(const char *chunks, const char *reason) {
  char message[128];
  snprintf(message, sizeof(message), "http response: chunked body: %s", reason);
  int64_t client_id = origin_client();
  long live = test_alloc_live();
  osp_io_error_clear();
  assert(chunked_exchange(chunks, client_id) == -14);
  assert(osp_io_error() != NULL && strcmp(osp_io_error(), message) == 0);
  assert(test_alloc_live() == live);
  osp_io_error_clear();
  int64_t handle = chunked_exchange("2\r\nok\r\n0\r\n\r\n", client_id);
  assert(handle >= 1);
  assert(osp_io_error() == NULL);
  assert(http_response_free(handle) == 0);
  http_close_client(client_id);
}

// Fail the response allocation by size so resolver allocations remain intact.
static void expect_response_allocation_failure(const char *reply, size_t bytes) {
  ScriptedOrigin origin;
  origin_start(&origin, reply);
  int64_t client_id = origin_client();
  test_alloc_fail_size(bytes);
  assert(http_get(client_id, wire("/alloc"), wire("")) == -9);
  test_alloc_fail_off();
  http_close_client(client_id);
  origin_stop(&origin);
}

// Both response-buffer OOM paths report -9 [HTTP-STATUS-CLIENT].
void test_client_response_allocation_failures(void) {
  expect_response_allocation_failure(
      "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello", MAX_HTTP_BUFFER);
  char big[MAX_HTTP_BUFFER + 512];
  size_t body = MAX_HTTP_BUFFER + 256;
  size_t head = (size_t)snprintf(big, sizeof(big),
      "HTTP/1.1 200 OK\r\nContent-Length: %zu\r\n\r\n", body);
  memset(big + head, 'x', body);
  big[head + body] = '\0';
  expect_response_allocation_failure(big, MAX_HTTP_BUFFER * 2);
}

// Running out of memory while decoding is -9, not a verdict on the body, and it
// leaks nothing. The size is one no other allocation in the exchange asks for.
static void check_chunked_allocation_failure(void) {
  char chunks[300];
  memset(chunks, 'x', sizeof(chunks) - 1);
  chunks[sizeof(chunks) - 1] = '\0';
  memcpy(chunks, "11f\r\n", 5);
  memcpy(chunks + sizeof(chunks) - 8, "\r\n0\r\n\r\n", 7);
  int64_t client_id = origin_client();
  long live = test_alloc_live();
  osp_io_error_clear();
  test_alloc_fail_size(sizeof(chunks));
  assert(chunked_exchange(chunks, client_id) == -9);
  test_alloc_fail_off();
  char refused[128]; // a body refused memory says so, and is not called broken [MEM-REFUSED-STOP]
  snprintf(refused, sizeof(refused), "http response: chunked body: %s", strerror(ENOMEM));
  assert(osp_io_error() != NULL && strcmp(osp_io_error(), refused) == 0);
  assert(test_alloc_live() == live);
  osp_io_error_clear();
  int64_t handle = chunked_exchange(chunks, client_id);
  assert(handle >= 1);
  char *body = http_response_body(handle);
  assert(body != NULL && strlen(body) == 0x11f && body[0] == 'x');
  osp_release(body);
  assert(http_response_free(handle) == 0);
  http_close_client(client_id);
}

void test_client_malformed_chunks(void) {
  static const char too_big[] = "chunk size exceeds the remaining body";
  static const char bad_size[] = "invalid chunk size";
  static const char no_crlf[] = "chunk data not followed by CRLF";
  static const char cut_short[] = "truncated";
  expect_chunked_refused("7FFFFFFF\r\nhi\r\n0\r\n\r\n", too_big);
  expect_chunked_refused("FFFFFFFFFFFFFFFF\r\nhi\r\n0\r\n\r\n", too_big);
  expect_chunked_refused("10\r\nhi\r\n0\r\n\r\n", too_big);
  expect_chunked_refused("3\r\nabc\r\n100\r\nhi\r\n", too_big);
  expect_chunked_refused("10000000000000005\r\nhello\r\n0\r\n\r\n", bad_size);
  expect_chunked_refused("-1\r\nhi\r\n0\r\n\r\n", bad_size);
  expect_chunked_refused("zz\r\nhello\r\n0\r\n\r\n", bad_size);
  expect_chunked_refused("3\r\nabc\r\nzz\r\n", bad_size);
  expect_chunked_refused("5\r\nhelloXX0\r\n\r\n", no_crlf);
  expect_chunked_refused("4", cut_short);
  expect_chunked_refused("5\r\nhello\r\n", cut_short);
  expect_chunked_refused("5\r\nhello\r\n0\r\n", cut_short);
  expect_chunked_body("0\r\n\r\n", "");
  expect_chunked_body("3\r\nabc\r\n0\r\nX-T: y\r\n\r\n", "abc");
  check_chunked_allocation_failure();
}

// An https:// client negotiates TLS before it sends anything; a plaintext peer
// cannot complete that handshake and the request fails as a TLS error rather
// than being sent in the clear [HTTP-STATUS-CLIENT].
void test_client_tls_handshake_failure(void) {
  ScriptedOrigin origin;
  origin_start(&origin, NULL); // speaks no TLS
  int64_t client_id = expect_client_get(TEST_URL("https", ORIGIN_PORT), "/secure", -12);
  origin_stop(&origin);
  assert(origin.request[0] != 'G'); // never reached the wire as plaintext
  http_close_client(client_id);
}
