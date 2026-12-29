#include "collection_runtime.h"
#include "http_client_internal.h"
#include "http_shared.h"
#include "io_error.h"
#include "memory_refused.h"
#include "string_runtime.h"

#include <errno.h>
#include <pthread.h>

// Generic response-handle implementation, split from the client transport
// (http_client_runtime.c) so each TU stays under the repo size budget.
// Implements [HTTP-RESPONSE-HANDLE].

// ---------------------------------------------------------------------------
// Response-handle API. Implements [HTTP-RESPONSE-HANDLE].
// ---------------------------------------------------------------------------

#define MAX_HTTP_RESPONSES 1024

static const char OP_RESPONSE_HEADER[] = "httpResponseHeader";

typedef struct {
  bool in_use;
  int64_t status;
  HttpBody body;    // framed bytes in libc storage until the handle closes
  char *raw_headers; // header block between status line and blank line (heap)
} HttpClientResponse;

static HttpClientResponse g_http_responses[MAX_HTTP_RESPONSES];
static pthread_mutex_t g_http_resp_mutex = PTHREAD_MUTEX_INITIALIZER;

static bool valid_response_handle(int64_t handle) {
  return handle >= 1 && handle < MAX_HTTP_RESPONSES;
}

// http_request_capture performs the request, retains status/body/headers in a
// heap slot, and returns a 1-based handle (>=1) or a negative error code.
// Implements [HTTP-RESPONSE-FRAMING].
static int64_t http_request_capture(int64_t client_id, int64_t method,
                                    char *path, char *headers, char *body) {
  char *raw = NULL;
  size_t len = 0;
  bool closed = false;
  int64_t rc = http_perform(client_id, method, path, headers, body, &raw, &len, &closed);
  if (rc != 0) {
    return rc;
  }
  const char *sep = NULL;
  int64_t status = 0;
  const char *head = http_checked_head(raw, len, &sep, &status, &rc);
  if (!head) {
    free(raw);
    return rc;
  }
  char *resp_headers = NULL;
  if (!http_copy_response_headers(head, sep, &resp_headers)) {
    free(raw);
    osp_io_error_set("http response", "headers", ENOMEM);
    return -9; // without its headers, a chunked body would pass for a plain one
  }

  // Decode a chunked body so callers see the real payload, not chunk framing.
  const char *body_start = sep + 4;
  HttpBody resp_body;
  rc = http_response_body_of(status, resp_headers, body_start,
                             len - (size_t)(body_start - raw), closed, &resp_body);
  free(raw);
  if (rc != 0) {
    free(resp_headers);
    return rc;
  }

  pthread_mutex_lock(&g_http_resp_mutex);
  int64_t handle = -1;
  for (int64_t i = 1; i < MAX_HTTP_RESPONSES; i++) {
    if (!g_http_responses[i].in_use) {
      g_http_responses[i].in_use = true;
      g_http_responses[i].status = status;
      g_http_responses[i].body = resp_body;
      g_http_responses[i].raw_headers = resp_headers;
      handle = i;
      break;
    }
  }
  pthread_mutex_unlock(&g_http_resp_mutex);

  if (handle < 0) {
    free(resp_body.data);
    free(resp_headers);
    osp_io_error_text("http response", "table", "response handle table full");
    return -10; // response table full
  }
  return handle;
}

int64_t http_get_response(int64_t client_id, char *path, char *headers) {
  return http_request_capture(client_id, HTTP_GET, path, headers, NULL);
}

// POST twin of http_get_response: the request body is sent and the response
// body/headers are retained behind the returned handle [HTTP-RESPONSE-HANDLE].
int64_t http_post_response(int64_t client_id, char *path, char *body,
                           char *headers) {
  return http_request_capture(client_id, HTTP_POST, path, headers, body);
}

static void unknown_response(const char *op) {
  osp_io_error_text(op, "handle", "no response with that handle");
}

int64_t http_response_status(int64_t handle) {
  if (!valid_response_handle(handle)) {
    unknown_response("httpResponseStatus");
    return -1;
  }
  pthread_mutex_lock(&g_http_resp_mutex);
  bool known = g_http_responses[handle].in_use;
  int64_t status = known ? g_http_responses[handle].status : -1;
  pthread_mutex_unlock(&g_http_resp_mutex);
  if (!known) {
    unknown_response("httpResponseStatus");
  }
  return status;
}

// One fresh copy of a stored body, built outside the response lock from a raw
// snapshot so managed allocations never run while g_http_resp_mutex is held.
typedef void *(*BodyCopy)(HttpBody body);

static void snapshot_body(HttpBody src, HttpBody *dst) {
  size_t bytes = src.length > 0 ? src.length : 1;
  dst->data = osp_alloc_checked(malloc(bytes), "http response body", bytes);
  if (src.length > 0) {
    memcpy(dst->data, src.data, src.length);
  }
  dst->length = src.length;
}

// The copy `copy` makes of the body at `handle`, so it survives
// http_response_free; NULL, with the reason recorded for `op`, only for an
// unknown or freed handle. A refused copy ends the run [MEM-REFUSED-STOP].
static void *copy_response_body(int64_t handle, BodyCopy copy, const char *op) {
  HttpBody snap = {0};
  pthread_mutex_lock(&g_http_resp_mutex);
  bool open = valid_response_handle(handle) && g_http_responses[handle].in_use;
  if (open) {
    snapshot_body(g_http_responses[handle].body, &snap);
  }
  pthread_mutex_unlock(&g_http_resp_mutex);
  if (!open) {
    unknown_response(op);
    return NULL;
  }
  void *out = copy(snap);
  free(snap.data);
  return out;
}

static void *body_text(HttpBody body) {
  return osp_string_dup_for_compiled(body.data, body.length);
}

// Every byte as a List<int> element 0..=255, NUL included.
static void *body_bytes(HttpBody body) {
  unsigned char *data;
  OspreyList *list = osprey_list_byte_buffer(body.length, &data);
  if (body.length) memcpy(data, body.data, body.length);
  return list;
}

// Returns a fresh copy of the body so it survives http_response_free.
char *http_response_body(int64_t handle) {
  return copy_response_body(handle, body_text, "httpResponseBody");
}

// [BUILTIN-HTTP-RESPONSE-BYTES] The body as a fresh List<int> of bytes
// 0..=255, so a binary body, NUL included, arrives exactly. NULL for an unknown
// or freed handle.
OspreyList *http_response_body_bytes(int64_t handle) {
  return copy_response_body(handle, body_bytes, "httpResponseBodyBytes");
}

// The value of the first field named `name` in a head, a fresh copy: the names
// read in any case and the value trimmed, as RFC 9110 5.1 and 5.5 read them
// [HTTP-FIELDS]. NULL when there is none; a refused copy ends
// the run [MEM-REFUSED-STOP].
static char *find_header_value(const char *headers, const char *name,
                               size_t *out_len) {
  if (!headers || !name) {
    return NULL;
  }
  size_t cursor = 0;
  HttpField field;
  while (http_next_field(headers, strlen(headers), &cursor, &field)) {
    if (http_text_is(field.name, field.name_len, name)) {
      size_t bytes = field.value_len + 1;
      char *out = osp_alloc_checked(malloc(bytes), OP_RESPONSE_HEADER, bytes);
      memcpy(out, field.value, field.value_len);
      out[field.value_len] = '\0';
      *out_len = field.value_len;
      return out;
    }
  }
  return NULL;
}

char *http_response_header(int64_t handle, char *name) {
  pthread_mutex_lock(&g_http_resp_mutex);
  char *raw = NULL;
  size_t raw_len = 0;
  bool open = valid_response_handle(handle) && g_http_responses[handle].in_use;
  if (open) {
    raw = find_header_value(g_http_responses[handle].raw_headers, name, &raw_len);
  }
  pthread_mutex_unlock(&g_http_resp_mutex);
  if (!open) {
    unknown_response(OP_RESPONSE_HEADER);
    return NULL;
  }
  if (!raw) {
    osp_io_error_text(OP_RESPONSE_HEADER, name, "the response has no such header");
    return NULL;
  }
  char *out = osp_string_dup_for_compiled(raw, raw_len);
  free(raw);
  return out;
}

// Frees a response slot. Returns 0 on success, -1 on invalid/double free.
int64_t http_response_free(int64_t handle) {
  if (!valid_response_handle(handle)) {
    return -1;
  }
  pthread_mutex_lock(&g_http_resp_mutex);
  int64_t rc = -1;
  if (g_http_responses[handle].in_use) {
    free(g_http_responses[handle].body.data);
    free(g_http_responses[handle].raw_headers);
    g_http_responses[handle].body = (HttpBody){0};
    g_http_responses[handle].raw_headers = NULL;
    g_http_responses[handle].in_use = false;
    rc = 0;
  }
  pthread_mutex_unlock(&g_http_resp_mutex);
  return rc;
}
