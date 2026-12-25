// Request reading in the HTTP server [HTTP-SERVER]: bodies split across reads,
// duplicate or malformed lengths, oversized and incomplete bodies, and the
// absolute read deadline, against the scripted sockets of
// http_server_request_mocks.h.
#include "http_server_request_mocks.h"

// Stand in for the accept loop's Fiber: the mocks only compare them.
static char self_loop_fiber;
static char external_loop_fiber;

// One scripted read holding `chunk`, proved against the verdict the server owes
// it; `reason` names the input, so a wrong verdict reports what produced it.
static HttpRequestBuffer read_one(const char *chunk, RequestReadStatus verdict,
                                  const char *reason) {
  HttpRequestBuffer request;
  assert(read_chunks(&chunk, 1, &request) == verdict && reason);
  return request;
}

// The whole input of a case that sends a single read, or none at all.
static void script_single_read(const char *chunk) { reset_receive(&chunk, 1); }

// One request built into `buffer` and proved to fit, so the read below sees a
// whole request rather than a silently truncated one.
static void build_request(char *buffer, size_t capacity, const char *format,
                          ...) {
  va_list arguments;
  va_start(arguments, format);
  int written = vsnprintf(buffer, capacity, format, arguments);
  va_end(arguments);
  assert(written > 0 && (size_t)written < capacity);
}

static void test_split_body_reaches_handler(void) {
  const char *body = "{\"account\":1,\"cents\":100,\"note\":\"split\"}";
  const char *chunks[] = {split_request_headers(body), body};
  reset_receive(chunks, sizeof(chunks) / sizeof(chunks[0]));
  memset(captured_body, 0, sizeof(captured_body));
  reset_server_fixture(NULL);
  server.is_listening = true;
  server.handler = capture_handler;
  // HTTP/1.1 with no Connection header: the connection is kept for the next
  // request once the reply is sent [HTTP-SERVER-CONNECTIONS].
  assert(http_serve_connection(&server, 42));
  assert(strcmp(captured_body, body) == 0);
  assert(receive_index == 2);
  reset_receive(chunks, sizeof(chunks) / sizeof(chunks[0]));
  captured_log[0] = '\0';
  response_writable = false;
  // False hands the connection back to the pool for closure without log I/O.
  assert(!http_serve_connection(&server, 42));
  assert(strcmp(captured_body, body) == 0 && receive_index == 2);
  assert(captured_log[0] == '\0');
  response_writable = true;
  pthread_mutex_destroy(&server.mutex);
}

// Bodies assembled whatever the read boundaries: header and body in one read,
// a header split mid-name, a body across three reads, equal duplicate lengths.
static void test_bodies_assemble_across_reads(void) {
  static struct {
    const char *chunks[4];
    size_t count;
    const char *body;
  } cases[] = {
      {{"POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}"}, 1, "{}"},
      {{"POST / HTTP/1.1\r\nContent-Len", "gth: 2\r\n\r\n{}"}, 2, "{}"},
      {{"POST / HTTP/1.1\r\nContent-Length: 7\r\n\r\n", "{\"a", "\":1", "}"}, 4, "{\"a\":1}"},
      {{"POST / HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\n{}"}, 1, "{}"},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    assert_complete_body(cases[i].chunks, cases[i].count, cases[i].body);
  }
}

// One read the server must refuse, with the verdict it owes: conflicting or
// unparseable lengths and a missing request line are malformed, a body past the
// cap is too large, and any Transfer-Encoding (with or without a length) is
// never accepted as complete (REQUEST_COMPLETE here means "anything else").
static int handler_calls;

static HttpResponse *counting_handler(char *method, char *path, char *headers, char *body) {
  (void)method, (void)path, (void)headers, (void)body;
  handler_calls++;
  static HttpResponse response = {.status = 200, .contentType = "", .streamFd = -1, .isComplete = true};
  return &response;
}

static void test_single_reads_are_refused(void) {
  static struct {
    const char *chunk;
    RequestReadStatus verdict;
  } cases[] = {
      {"POST / HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\n{}", REQUEST_MALFORMED},
      {"POST /api/withdraw HTTP/1.1\r\nContent-Length: twelve\r\n\r\n", REQUEST_MALFORMED},
      {"\r\n\r\n", REQUEST_MALFORMED},
      {"POST /api/withdraw HTTP/1.1\r\nContent-Length: 1048577\r\n\r\n", REQUEST_TOO_LARGE},
      {"POST /api/withdraw HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", REQUEST_COMPLETE},
      {"POST /api/withdraw HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 4\r\n\r\n", REQUEST_COMPLETE},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    HttpRequestBuffer request;
    RequestReadStatus got = read_chunks(&cases[i].chunk, 1, &request);
    assert(cases[i].verdict == REQUEST_COMPLETE ? got != REQUEST_COMPLETE : got == cases[i].verdict);
    // A refused length was still read past its header block.
    assert(strstr(cases[i].chunk, "twelve") == NULL || request.header_bytes > 0);
    free(request.data);
  }
  // [HTTP-SERVER] "rejects malformed framing, transfer encoding, timeouts, and
  // oversized requests before invoking the handler"; [HTTP-SERVER-CONNECTIONS]
  // "any rejected request" closes: each refusal ends the connection, handler untouched.
  reset_server_fixture(NULL);
  server.is_listening = true;
  server.handler = counting_handler;
  handler_calls = 0;
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    const char *chunk = cases[i].chunk;
    reset_receive(&chunk, 1);
    assert(!http_serve_connection(&server, 42) && handler_calls == 0);
  }
  pthread_mutex_destroy(&server.mutex);
}

static void test_incomplete_body_is_rejected(void) {
  const char *chunks[] = {"POST /api/withdraw HTTP/1.1\r\n"
                          "Content-Length: 10\r\n\r\n",
                          "{\"x\":1}", NULL};
  reset_receive(chunks, sizeof(chunks) / sizeof(chunks[0]));
  HttpRequestBuffer request;
  assert(read_http_request(42, &request) == REQUEST_INCOMPLETE);
  assert(request.expected_body_bytes == 10);
  assert(request.received_bytes - request.header_bytes == 7);
  free(request.data);
}

static void test_partial_request_waits_with_a_deadline(void) {
  script_single_read("POST /api/withdraw HTTP/1.1\r\n");
  const int results[] = {0};
  set_select_results(results, sizeof(results) / sizeof(results[0]));
  HttpRequestBuffer request;
  assert(read_http_request(42, &request) == REQUEST_TIMED_OUT);
  assert(select_calls > 0);
  free(request.data);
}

static void test_deadline_is_absolute_across_reads(void) {
  script_single_read("POST / HTTP/1.1\r\nContent-Length: 1\r\n\r\n");
  const int results[] = {1, 0};
  const uint64_t times[] = {1000, 1000, 5500};
  set_select_results(results, 2);
  set_monotonic_values(times, 3);
  HttpRequestBuffer request;
  assert(read_http_request(42, &request) == REQUEST_TIMED_OUT);
  assert(select_calls == 2);
  assert(select_timeouts[0] == 5000);
  assert(select_timeouts[1] == 500);
  free(request.data);
}

static void test_logs_are_correlated_and_sanitized(void) {
  HttpRequestBuffer request = {0};
  strcpy(request.method, "\x1b[31mGET");
  strcpy(request.path, "/ok?token=secret\x1b[2J");
  captured_log[0] = '\0';
  http_log_exchange(&request, REQUEST_COMPLETE, 200, 0, true);
  assert(strchr(captured_log, '\x1b') == NULL &&
         strstr(captured_log, "secret") == NULL);
  assert(strstr(captured_log, "request_id=") != NULL);
  assert(strstr(captured_log, "client_request_id=") != NULL);

  // A request too broken to yield a method or a path is still LOGGED, and its
  // placeholders must survive to the line. The first placeholder was "?", which
  // is also the query delimiter this logger truncates at -- so `path=?` was
  // erased back to `path=`, the empty field the placeholder exists to prevent,
  // and every unparseable request logged as though the path had simply been
  // omitted. [HTTP-SERVER]
  HttpRequestBuffer unparseable = {0};
  strcpy(unparseable.method, HTTP_LOG_UNKNOWN);
  strcpy(unparseable.path, HTTP_LOG_UNKNOWN);
  strcpy(unparseable.client_request_id, HTTP_LOG_UNKNOWN);
  captured_log[0] = '\0';
  http_log_exchange(&unparseable, REQUEST_MALFORMED, 400, 34, true);
  assert(strstr(captured_log, "method=" HTTP_LOG_UNKNOWN " ") != NULL);
  assert(strstr(captured_log, "path=" HTTP_LOG_UNKNOWN " ") != NULL &&
         "the path placeholder must reach the log, not be eaten as a query");
  assert(strstr(captured_log, "path= ") == NULL);
}

static void test_bridge_request_id_is_parsed_and_sanitized(void) {
  HttpRequestBuffer request =
      read_one("GET / HTTP/1.1\r\nX-Osprey-Request-Id: bridge-\x1b[31m\r\n\r\n",
               REQUEST_COMPLETE, "a bridge request id does not break the read");
  assert(strchr(request.client_request_id, '\x1b') == NULL);
  assert(strncmp(request.client_request_id, "bridge-", 7) == 0);
  captured_log[0] = '\0';
  http_log_exchange(&request, REQUEST_COMPLETE, 200, 0, true);
  assert(strstr(captured_log, request.client_request_id) != NULL);
  free(request.data);
}

static void test_server_request_ids_increase(void) {
  const char *chunks[] = {"GET / HTTP/1.1\r\n\r\n"};
  HttpRequestBuffer first;
  assert(read_chunks(chunks, 1, &first) == REQUEST_COMPLETE);
  uint64_t first_id = first.server_request_id;
  free(first.data);
  HttpRequestBuffer second;
  assert(read_chunks(chunks, 1, &second) == REQUEST_COMPLETE);
  assert(second.server_request_id > first_id);
  free(second.data);
}

static void test_accepted_socket_suppresses_sigpipe(void) {
  socket_sigpipe_suppressed = false;
  setsockopt_result = 0;
#ifdef SO_NOSIGPIPE
  assert(http_configure_client_socket(42));
  assert(socket_sigpipe_suppressed);
  setsockopt_result = -1;
  assert(!http_configure_client_socket(42));
#else
  assert(HTTP_SEND_FLAGS != 0);
#endif
}

static void test_self_stop_defers_server_destruction(void) {
  static char address[] = "127.0.0.1";
  reset_server_fixture(address);
  server.is_listening = true;
  server.loop_scheduled = true;
  server.thread_known = true;
  server.server_fiber = (Fiber *)&self_loop_fiber;
  server.server_thread = pthread_self();
  protect_server_fixture(address);
  assert(http_stop_server(1) == 0);
  assert(protected_frees[0] == address);
  assert(protected_frees[1] == &server);
  pthread_mutex_destroy(&server.mutex);
}

static void test_external_stop_awaits_before_destruction(void) {
  static char address[] = "127.0.0.1";
  reset_server_fixture(address);
  server.server_fiber = (Fiber *)&external_loop_fiber;
  protect_server_fixture(address);
  awaited_fiber = NULL;
  assert(http_stop_server(1) == 0);
  assert(awaited_fiber == (Fiber *)&external_loop_fiber);
  assert(protected_frees[0] == NULL && protected_frees[1] == NULL);
}

static void run_framing_tests(void) {
  test_split_body_reaches_handler();
  test_bodies_assemble_across_reads();
  test_single_reads_are_refused();
  test_incomplete_body_is_rejected();
}

// --- rejection paths [HTTP-SERVER] -------------------------------------------
// "The listener rejects malformed framing, transfer encoding, timeouts, and
// oversized requests before invoking the handler." Each case below drives one
// of those rejections to its RETURN VALUE, because a request the listener
// merely mishandles quietly is one the handler ends up seeing.

// EINTR means "the wait was interrupted, ask again"; every other errno means
// the read is over. Conflating them either spins forever on a dead socket or
// drops a live request on a signal.
static void test_interrupt_detection_is_eintr_and_nothing_else(void) {
  errno = EINTR;
  assert(http_socket_interrupted());
  errno = EBADF;
  assert(!http_socket_interrupted());
  errno = 0;
  assert(!http_socket_interrupted());
}

// Log tokens are attacker-controlled: a request id with a newline in it would
// otherwise forge a whole log line. Every byte outside printable ASCII becomes
// '_', the token is NUL-terminated within the capacity given, and a capacity of
// zero writes NOTHING rather than a stray terminator into a caller's buffer.
static void test_log_token_sanitizing_covers_its_boundaries(void) {
  char out[8];
  memset(out, 'x', sizeof(out));
  sanitize_log_token("abc", out, 0);
  assert(out[0] == 'x' && "a zero capacity is not room for a terminator");

  sanitize_log_token(NULL, out, sizeof(out));
  assert(out[0] == '\0' && "no token is the empty token");

  sanitize_log_token("a b\tc\x7f", out, sizeof(out));
  assert(strcmp(out, "a_b_c_") == 0 && "space, tab and DEL are all unsafe");

  sanitize_log_token("abcdefghij", out, 4);
  assert(strcmp(out, "abc") == 0 && "the terminator fits inside the capacity");
}

// Header NAMES: a line with no colon, a line whose colon is first, and a name
// containing a space are all malformed. A name that merely resembles a framing
// header is not that header -- matching it would let `Xontent-Length` set the
// body length.
static void test_malformed_header_names_are_rejected(void) {
  static const char *const malformed[] = {
      "POST / HTTP/1.1\r\nNoColonHere\r\n\r\n",
      "POST / HTTP/1.1\r\n: value\r\n\r\n",
      "POST / HTTP/1.1\r\nBad Header: x\r\n\r\n",
  };
  for (size_t i = 0; i < sizeof malformed / sizeof malformed[0]; i++) {
    free(read_one(malformed[i], REQUEST_MALFORMED,
                  "a header name without a colon or value is malformed")
             .data);
  }

  // Same length as "Content-Length", one letter different: it must NOT set the
  // body length, so the request completes with an empty body.
  HttpRequestBuffer request = read_one(
      "POST / HTTP/1.1\r\nXontent-Length: 2\r\n\r\n", REQUEST_COMPLETE,
      "a near-miss header name is not that header");
  assert(request.expected_body_bytes == 0);
  assert(strcmp(request.body, "") == 0);
  free(request.data);
}

// Optional whitespace around a header value is not part of the value: RFC 9110
// allows it, so trimming it is what makes `Content-Length: 2  ` mean 2 rather
// than malformed.
static void test_header_values_tolerate_surrounding_space(void) {
  HttpRequestBuffer request = read_one(
      "POST / HTTP/1.1\r\nContent-Length:   2  \r\n\r\n{}", REQUEST_COMPLETE,
      "surrounding space is not part of a header value");
  assert(request.expected_body_bytes == 2);
  assert(strcmp(request.body, "{}") == 0);
  free(request.data);
}

// [HTTP-SERVER-CONNECTIONS] The verdict on the connection after this request:
// HTTP/1.1 keeps it unless a `Connection` token says close, HTTP/1.0 closes it
// unless one says keep-alive, and bytes sent past the request always close it.
static void assert_keeps(const char *text, bool keeps) {
  HttpRequestBuffer request = read_one(text, REQUEST_COMPLETE, text);
  assert(request.keep_alive == keeps);
  free(request.data);
}

static void test_connection_header_decides_keep_alive(void) {
  assert_keeps("GET / HTTP/1.1\r\nHost: x\r\n\r\n", true);
  assert_keeps("GET / HTTP/1.1\r\nConnection: close\r\n\r\n", false);
  assert_keeps("GET / HTTP/1.1\r\nconnection:  Keep-Alive , CLOSE\r\n\r\n", false);
  assert_keeps("GET / HTTP/1.1\r\nConnection: upgrade, closed\r\n\r\n", true);
  assert_keeps("GET / HTTP/1.0\r\n\r\n", false);
  assert_keeps("GET / HTTP/1.0\r\nConnection: x, keep-alive\r\n\r\n", true);
  assert_keeps("GET / HTTP/1.0\r\nConnection: keep-alive, close\r\n\r\n", false);
  assert_keeps("GET /a HTTP/1.1\r\n\r\nGET /b HTTP/1.1\r\n\r\n", false);
  assert_keeps("POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}", true);
  assert_keeps("POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}G", false);
}

// A client request id longer than the field is TRUNCATED, never written past
// the end of it. The truncation is the interesting half: the field is a fixed
// array inside the request buffer, and a memcpy sized by the header would
// overwrite everything after it.
static void test_over_long_client_request_id_is_truncated(void) {
  char headers[256];
  char identifier[HTTP_CLIENT_REQUEST_ID_BYTES * 2];
  memset(identifier, 'a', sizeof(identifier) - 1U);
  identifier[sizeof(identifier) - 1U] = '\0';
  build_request(headers, sizeof(headers),
                "POST / HTTP/1.1\r\nX-Osprey-Request-Id: %s\r\n\r\n",
                identifier);

  HttpRequestBuffer request = read_one(headers, REQUEST_COMPLETE,
                                       "an over-long request id is accepted");
  assert(strlen(request.client_request_id) == HTTP_CLIENT_REQUEST_ID_BYTES - 1U);
  assert(request.client_request_id[0] == 'a');
  free(request.data);
}

// Oversize is rejected in TWO distinct places, and only one of them was
// exercised: a header block past MAX_HTTP_HEADER_BYTES that nonetheless ends
// properly, and a well-formed Content-Length that no buffer could hold once the
// headers are accounted for.
static void test_oversized_headers_and_body_are_rejected(void) {
  static char huge[MAX_HTTP_HEADER_BYTES + 128U];
  int prefix = snprintf(huge, sizeof(huge), "POST / HTTP/1.1\r\nX-Pad: ");
  assert(prefix > 0);
  size_t padding = sizeof(huge) - (size_t)prefix - 5U;
  memset(huge + prefix, 'p', padding);
  memcpy(huge + (size_t)prefix + padding, "\r\n\r\n", 5U);

  free(read_one(huge, REQUEST_TOO_LARGE,
                "a complete but over-long header block is still too large")
           .data);

  char body_headers[128];
  build_request(body_headers, sizeof(body_headers),
                "POST / HTTP/1.1\r\nContent-Length: %u\r\n\r\n",
                MAX_HTTP_REQUEST_BYTES);
  free(read_one(body_headers, REQUEST_TOO_LARGE,
                "headers plus body must fit the buffer, not just the body")
           .data);
}

// A request line field too long for its buffer is refused. Cut short, a long
// path would reach the handler as a different, valid-looking path. [HTTP-SERVER]
static void test_request_line_fields_are_whole_or_refused(void) {
  static char target[HTTP_REQUEST_PATH_BYTES + 1];
  static char wire[HTTP_REQUEST_PATH_BYTES + 128];
  static const struct {
    size_t path_bytes;
    RequestReadStatus verdict;
  } cases[] = {{1, REQUEST_COMPLETE},
               {256, REQUEST_COMPLETE},
               {HTTP_REQUEST_PATH_BYTES - 1, REQUEST_COMPLETE},
               {HTTP_REQUEST_PATH_BYTES, REQUEST_TOO_LARGE}};
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    memset(target, 'a', cases[i].path_bytes);
    target[0] = '/';
    target[cases[i].path_bytes] = '\0';
    build_request(wire, sizeof(wire), "GET %s HTTP/1.1\r\n\r\n", target);
    HttpRequestBuffer request = read_one(wire, cases[i].verdict, "a path is delivered whole or refused");
    assert(cases[i].verdict != REQUEST_COMPLETE || strcmp(request.path, target) == 0);
    free(request.data);
  }
  HttpRequestBuffer request = read_one("GET / HTTP/1.1\r\n\r\n", REQUEST_COMPLETE, "a short method is read");
  assert(strcmp(request.method, "GET") == 0);
  free(request.data);
  free(read_one("ABCDEFGHIJKLMNOP / HTTP/1.1\r\n\r\n", REQUEST_TOO_LARGE,
                "a sixteen byte method is refused, not cut to fifteen")
           .data);
}

// The wait before a read has three failure modes and they are NOT the same
// answer: a descriptor select cannot watch, a deadline already spent, and a
// select that failed for a reason other than a signal.
static void test_unreadable_descriptor_and_timeout_are_distinguished(void) {
  HttpRequestBuffer request;

  script_single_read(NULL);
  assert(read_http_request(-1, &request) == REQUEST_READ_FAILED &&
         "a descriptor select cannot watch is a read failure, not a timeout");
  assert(select_calls == 0 && "and it is refused before select is consulted");
  free(request.data);

  // The deadline is absolute: the clock reads past it before the first select.
  const uint64_t spent[] = {1000U, 1000U + HTTP_REQUEST_TIMEOUT_MS};
  script_single_read(NULL);
  set_monotonic_values(spent, sizeof(spent) / sizeof(spent[0]));
  assert(read_http_request(42, &request) == REQUEST_TIMED_OUT);
  assert(select_calls == 0 && "an expired deadline never waits");
  free(request.data);

  // A select that failed for a reason other than EINTR ends the read.
  const int failed[] = {-1};
  script_single_read(NULL);
  set_select_results(failed, 1);
  select_errno = EBADF;
  assert(read_http_request(42, &request) == REQUEST_READ_FAILED);
  free(request.data);

  // EINTR is retried, and the retry succeeds: the request is read normally.
  const int interrupted_then_ready[] = {-1, 1};
  script_single_read("POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}");
  set_select_results(interrupted_then_ready,
                     sizeof(interrupted_then_ready) / sizeof(int));
  select_errno = EINTR;
  assert(read_http_request(42, &request) == REQUEST_COMPLETE);
  assert(select_calls == 2 && "the interrupted wait was retried, not abandoned");
  assert(strcmp(request.body, "{}") == 0);
  free(request.data);
  select_errno = 0;
}

// A socket that ERRORS mid-request is a read failure; one that merely ends is
// an incomplete request. Answering the same way for both would let a client
// truncate a body and have the handler see it as whole.
static void test_socket_error_and_close_differ(void) {
  // No chunk left: the mock recv reports -1, the way a broken socket does.
  free(read_one("POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\n",
                REQUEST_READ_FAILED,
                "a socket error mid-request is a read failure")
           .data);

  // A clean end-of-stream partway through a body is incomplete, not an error.
  const char *closed[] = {"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab", NULL};
  HttpRequestBuffer request;
  assert(read_chunks(closed, 2, &request) == REQUEST_INCOMPLETE);
  free(request.data);
}

// [HTTP-SERVER-CLIENT-GONE] A ready descriptor can carry data or EOF.
static void test_serving_client_disconnect(void) {
  assert(http_client_gone() == 0);
#ifndef _WIN32
  http_serving_client(FD_SETSIZE);
  assert(http_client_gone() == 0);
#endif
  const char *data_then_close[] = {"x", NULL};
  const int readiness[] = {0, 1, 1, 1};
  reset_receive(data_then_close, 2);
  set_select_results(readiness, 4);
  http_serving_client(42);
  receive_flags = MSG_PEEK;
  assert(http_client_gone() == 0 && receive_index == 0);
  assert(http_client_gone() == 0 && receive_index == 1);
  assert(http_client_gone() == 1 && receive_index == 2);
  assert(http_client_gone() == 1); // A failed peek also indicates disconnect.
  receive_flags = 0;
  http_serving_client(-1);
  assert(http_client_gone() == 0 && select_calls == 4);
}

static void run_hardening_tests(void) {
  test_partial_request_waits_with_a_deadline();
  test_deadline_is_absolute_across_reads();
  test_logs_are_correlated_and_sanitized();
  test_bridge_request_id_is_parsed_and_sanitized();
  test_server_request_ids_increase();
  test_accepted_socket_suppresses_sigpipe();
  test_self_stop_defers_server_destruction();
  test_external_stop_awaits_before_destruction();
  test_interrupt_detection_is_eintr_and_nothing_else();
  test_log_token_sanitizing_covers_its_boundaries();
  test_malformed_header_names_are_rejected();
  test_header_values_tolerate_surrounding_space();
  test_connection_header_decides_keep_alive();
  test_over_long_client_request_id_is_truncated();
  test_oversized_headers_and_body_are_rejected();
  test_request_line_fields_are_whole_or_refused();
  test_unreadable_descriptor_and_timeout_are_distinguished();
  test_socket_error_and_close_differ();
  test_serving_client_disconnect();
}

int main(void) {
  run_framing_tests();
  run_hardening_tests();
  return 0;
}
