// Exercise deadline setup with a raw C callback in the HTTP test suites.
int64_t http_listen_timed(int64_t server_id, HttpRequestHandler handler,
                         int64_t deadline_ms) {
  return listen_with_deadline(server_id, handler, true, deadline_ms);
}
