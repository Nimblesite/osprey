#ifndef HTTP_CLIENT_INTERNAL_H
#define HTTP_CLIENT_INTERNAL_H

#include <openssl/ssl.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

// Private interface shared by the client transport TU
// (http_client_runtime.c) and the generic response-handle TU
// (http_client_response.c). Not part of the Osprey-visible builtin surface.

// What the client will read of one response. Implements [HTTP-RESPONSE-FRAMING].
#define HTTP_MAX_RESPONSE_BYTES ((size_t)64 * 1024 * 1024)
#define HTTP_READ_BOUND_FACTOR 10 // times the client's timeout: the whole request
#define HTTP_READ_BOUND_UNTIMED_MS ((int64_t)10 * 60 * 1000) // with a timeout of 0

// Where a walk over a chunked body has got to, within the whole response.
typedef struct {
  size_t pos;      // start of the line or chunk data awaited
  size_t searched; // how far the awaited line has been searched for its end
  size_t size;     // the chunk data awaited, when not 0
  bool in_trailers;
} ChunkWalk;

typedef enum { FRAME_HEAD, FRAME_CHUNKS, FRAME_LENGTH, FRAME_CLOSE } FramePhase;

// Where the search for the end of a response's framing has got to. Zero to start.
typedef struct {
  FramePhase phase;
  size_t head;      // start of the head awaited
  size_t searched;  // how far that head has been searched for its blank line
  size_t frame_end; // FRAME_LENGTH: where the response ends
  ChunkWalk chunks;
} HttpFrameScan;

bool http_frame_complete(HttpFrameScan *scan, const char *raw, size_t len, size_t *frame_end);
bool http_chunks_complete(ChunkWalk *walk, const char *raw, size_t len, size_t *frame_end);
const char *http_find_crlf(const char *p, const char *end);
bool http_has_control_byte(const char *p, const char *end);

// One request's connection and the deadline the whole request keeps, defined in
// http_client_transport.c [HTTP-RESPONSE-FRAMING].
typedef struct {
  SSL_CTX *ctx;
  SSL *ssl;
  int sock;
  int timeout_ms;      // each wait for the peer; none when 0
  int64_t deadline_ms; // the whole request, on the monotonic clock
  const char *host;    // target host for error messages (#671)
} Transport;

typedef enum { TURN_READY, TURN_TIMED_OUT, TURN_OVERDUE } TurnWait;

Transport transport_open(int timeout_ms, const char *host);
int64_t transport_fail_text(const char *op, const char *target, const char *reason, int64_t code);
int64_t transport_fail_errno(const char *op, const char *target, int err, int64_t code);
void transport_report_timeout(const char *op, const char *host, int timeout_ms);
void transport_report_socket_error(const char *op, const char *host, int err, int timeout_ms);
int64_t transport_connect(Transport *t, const char *host, int port);
int64_t transport_secure(Transport *t, char *host);
int64_t transport_send_all(const Transport *t, const char *buf, size_t len);
ssize_t transport_recv(const Transport *t, char *buf, int cap);
bool transport_closed(const Transport *t, ssize_t n);
short transport_wants(const Transport *t, ssize_t n, short direction);
TurnWait transport_wait(const Transport *t, short events);
void transport_close(const Transport *t);
#ifdef _WIN32
int osp_tls_load_windows_roots(SSL_CTX *ctx);
#endif

// Performs the request over http:// or https:// and returns the raw response, up
// to the end of its framing, in a freshly allocated, NUL-terminated buffer (caller
// frees *out_raw). *out_closed says the peer closed in good order, not that a read
// failed or timed out, or that the framing ended first. Returns 0 on success or a
// negative error code.
int64_t http_perform(int64_t client_id, int64_t method, char *path,
                     char *headers, char *body, char **out_raw,
                     size_t *out_len, bool *out_closed);

// Returns the numeric status from an HTTP status line, or -8.
int64_t http_parse_status_line(const char *raw);
const char *http_final_response(const char *raw);
const char *http_checked_head(const char *raw, size_t len, const char **sep,
                              int64_t *status, int64_t *rc);
bool http_copy_response_headers(const char *head, const char *sep, char **out);
typedef struct { char *data; size_t length; } HttpBody;

int64_t http_response_body_of(int64_t status, const char *headers, const char *body,
                              size_t body_len, bool closed, HttpBody *out);

// Reports whether the response header block declares
// Transfer-Encoding: chunked (case-insensitive header name).
bool http_header_is_chunked(const char *headers);

// Decodes the len bytes of an HTTP/1.1 chunked body: returns a freshly allocated,
// NUL-terminated decoded body (caller frees), or NULL with *malformed saying what
// is wrong with the framing, or NULL with *malformed NULL when out of memory.
char *http_decode_chunked(const char *body, size_t len, size_t *decoded_len,
                          const char **malformed);

#endif // HTTP_CLIENT_INTERNAL_H
