#ifndef HTTP_SERVER_INTERNAL_H
#define HTTP_SERVER_INTERNAL_H

#include "http_shared.h"
#include "socket_safety.h"

#define MAX_HTTP_REQUEST_BYTES (1024U * 1024U)
#define MAX_HTTP_HEADER_BYTES (32U * 1024U)
#define HTTP_REQUEST_TIMEOUT_MS 5000U
#define HTTP_WRITE_TIMEOUT_MS 5000U
// Node.js closes a keep-alive connection that sends nothing for 5 seconds,
// and says so in every kept reply (`Keep-Alive: timeout=5`).
#define POOL_KEEP_ALIVE_MS 5000U
#define HTTP_CLIENT_REQUEST_ID_BYTES 64U

/* What a request-log field says when its value could not be read: a method and
   path that never parsed, or a client id the request never sent. An EMPTY field
   is indistinguishable from a missing one in a log line, which is the whole
   reason a placeholder exists.

   It must not contain '?' or '#'. `make_log_labels` truncates the path at the
   first of those to drop the query string, so a "?" placeholder was eaten right
   back to the empty field it was standing in for -- the log read
   `method=? path=` for every unparseable request. */
#define HTTP_LOG_UNKNOWN "-"

#define HTTP_SEND_FLAGS OSPREY_SOCKET_SEND_FLAGS
#ifdef _WIN32
#define HTTP_RESPONSE_SEND_FLAGS HTTP_SEND_FLAGS
#else
#define HTTP_RESPONSE_SEND_FLAGS (HTTP_SEND_FLAGS | MSG_DONTWAIT)
#endif

typedef enum {
  REQUEST_COMPLETE,
  REQUEST_INCOMPLETE,
  REQUEST_MALFORMED,
  REQUEST_TOO_LARGE,
  REQUEST_READ_FAILED,
  REQUEST_TIMED_OUT,
  REQUEST_UNSUPPORTED_FRAMING
} RequestReadStatus;

// The longest request path the server hands a handler. RFC 9112 section 3 asks
// for request lines of at least 8000 bytes. The scan widths must match the
// buffers in HttpRequestBuffer, one byte less for the NUL.
#define HTTP_REQUEST_PATH_BYTES 8192
#define HTTP_REQUEST_METHOD_SCAN "%15s"
#define HTTP_REQUEST_PATH_SCAN "%8191s"

typedef struct {
  char *data;
  char method[16];
  char path[HTTP_REQUEST_PATH_BYTES];
  char client_request_id[HTTP_CLIENT_REQUEST_ID_BYTES];
  char *headers;
  char *body;
  uint64_t server_request_id;
  size_t received_bytes;
  size_t header_bytes;
  size_t expected_body_bytes;
  bool keep_alive; // the connection serves another request after this one
} HttpRequestBuffer;

bool http_socket_interrupted(void);
void http_serving_client(int client_fd);
int64_t http_client_gone(void);
RequestReadStatus read_http_request(int socket_fd, HttpRequestBuffer *request);
void sanitize_log_token(const char *input, char *output, size_t capacity);
bool http_configure_client_socket(int socket_fd);
bool http_send_response(int client_fd, int64_t status, const char *headers,
                        const char *body, size_t body_bytes, bool keep_alive);
void http_log_exchange(const HttpRequestBuffer *request,
                       RequestReadStatus read_status, int64_t status,
                       size_t response_bytes, bool sent);
int64_t http_rejection_status(RequestReadStatus status);
const char *http_rejection_body(RequestReadStatus status);

#endif
