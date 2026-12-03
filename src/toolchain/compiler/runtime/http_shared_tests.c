// Assertion-driven tests for the shared HTTP/WebSocket helpers in
// http_shared.c. A failed assert aborts the binary.
//
// This suite OWNS http_shared.c's coverage number: it is the only suite that
// exercises every helper in the unit rather than whichever subset a transport
// happens to reach. Spec anchors:
//   [HTTP-STATUS-CLIENT]          docs/specs/runtime/0014-HTTP.md
//   [BUILTIN-WEBSOCKET-HANDSHAKE] docs/specs/runtime/0015-WebSockets.md
#include "http_shared.h"
#include "test_alloc.h"
#include <assert.h>
#include <ctype.h>
#include <string.h>

// Not in the header: internal to the handshake pipeline, asserted directly so
// its input-validation contract is pinned rather than inferred.
void sha1_websocket(const char *input, unsigned char output[20]);

// Every reply the handshake writes, byte for byte: 129 of them (status line,
// three fields, the 28-character accept, the field end and the blank line).
#define WS_RESPONSE_BYTES 129
#define WS_KEY_INPUT_ROOM 80
#define WS_ACCEPT_PREFIX \
  "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" \
  "Sec-WebSocket-Accept: "

// Every HttpMethod maps to its wire spelling, and an out-of-range enum value
// degrades to GET rather than returning a dangling pointer [HTTP-STATUS-CLIENT].
static void test_http_method_strings(void) {
  assert(strcmp(http_method_to_string(HTTP_GET), "GET") == 0);
  assert(strcmp(http_method_to_string(HTTP_POST), "POST") == 0);
  assert(strcmp(http_method_to_string(HTTP_PUT), "PUT") == 0);
  assert(strcmp(http_method_to_string(HTTP_DELETE), "DELETE") == 0);
  assert(strcmp(http_method_to_string(HTTP_PATCH), "PATCH") == 0);
  assert(strcmp(http_method_to_string(HTTP_HEAD), "HEAD") == 0);
  assert(strcmp(http_method_to_string(HTTP_OPTIONS), "OPTIONS") == 0);
  assert(strcmp(http_method_to_string((HttpMethod)99), "GET") == 0);
}

// One parse_url case: asserts the whole (host, port, path) triple at once so a
// single expectation table drives every scheme and default [HTTP-STATUS-CLIENT].
static void expect_url(const char *url, const char *host, int port,
                       const char *path) {
  char *got_host = NULL;
  char *got_path = NULL;
  int got_port = -1;
  assert(parse_url(url, &got_host, &got_port, &got_path) == 0);
  assert(strcmp(got_host, host) == 0);
  assert(got_port == port);
  assert(strcmp(got_path, path) == 0);
  free(got_host);
  free(got_path);
}

// parse_url over every scheme it recognises, both port forms and both path
// forms; the TLS schemes default to 443 and the plain ones to 80.
static void test_url_parsing(void) {
  expect_url("http://example.com:8080/api/test", "example.com", 8080,
             "/api/test");
  expect_url("http://localhost/test", "localhost", 80, "/test");
  expect_url("http://api.example.com:3000", "api.example.com", 3000, "/");
  expect_url("https://secure.example.com/x", "secure.example.com", 443, "/x");
  expect_url("https://secure.example.com:8443/", "secure.example.com", 8443,
             "/");
  expect_url("ws://127.0.0.1:9001/chat", "127.0.0.1", 9001, "/chat");
  expect_url("wss://ws.example.com/chat", "ws.example.com", 443, "/chat");
  expect_url("example.com:1234/p", "example.com", 1234, "/p"); // no scheme
}

// Every parse_url rejection: no URL, an unusable port and an empty host.
static void test_url_rejections(void) {
  char *host = NULL;
  char *path = NULL;
  int port = -1;
  assert(parse_url(NULL, &host, &port, &path) == -1);
  assert(parse_url("http://example.com:0/x", &host, &port, &path) == -1);
  assert(parse_url("http://example.com:70000/x", &host, &port, &path) == -1);
  assert(parse_url("http://example.com:notanumber/x", &host, &port, &path) ==
         -1);
  assert(parse_url("http://:8080/x", &host, &port, &path) == -1);
  assert(parse_url("http:///x", &host, &port, &path) == -1);
  assert(parse_url("http://", &host, &port, &path) == -1);
  // [HTTP-STATUS-CLIENT] The port's edges, an empty URL, a path with its query
  // and fragment, and the TLS schemes' default with no path.
  assert(parse_url("", &host, &port, &path) == -1);
  assert(parse_url("http://example.com:65536/x", &host, &port, &path) == -1);
  assert(parse_url("http://example.com:-1/x", &host, &port, &path) == -1);
  expect_url("http://example.com:65535/x", "example.com", 65535, "/x");
  expect_url("http://example.com:1/x", "example.com", 1, "/x");
  expect_url("http://example.com/a/b?q=1#f", "example.com", 80, "/a/b?q=1#f");
  expect_url("https://example.com", "example.com", 443, "/");
  expect_url("wss://example.com:1/", "example.com", 1, "/");
  expect_url("ws://127.0.0.1", "127.0.0.1", 80, "/");
}

// base64_encode against the RFC 4648 vectors, plus non-ASCII bytes.
static void test_base64_vectors(void) {
  const char *vec[][2] = {{"", ""},           {"f", "Zg=="},
                          {"fo", "Zm8="},     {"foo", "Zm9v"},
                          {"foob", "Zm9vYg=="}, {"fooba", "Zm9vYmE="},
                          {"foobar", "Zm9vYmFy"}};
  for (size_t i = 0; i < sizeof(vec) / sizeof(vec[0]); i++) {
    char *out =
        base64_encode((const unsigned char *)vec[i][0], strlen(vec[i][0]));
    assert(out != NULL);
    assert(strcmp(out, vec[i][1]) == 0);
    free(out);
  }
  const unsigned char raw[] = {0x00, 0x01, 0xFE, 0xFF};
  char *bin = base64_encode(raw, sizeof(raw));
  assert(bin != NULL && strcmp(bin, "AAH+/w==") == 0);
  free(bin);
}

// A websocket key is base64 of 16 random bytes: exactly 24 chars, '=='-padded,
// and two draws differ [BUILTIN-WEBSOCKET-HANDSHAKE].
static void test_websocket_key(void) {
  char *k1 = generate_websocket_key();
  char *k2 = generate_websocket_key();
  assert(k1 != NULL && k2 != NULL);
  assert(strlen(k1) == 24 && strlen(k2) == 24);
  assert(strcmp(k1 + 22, "==") == 0);
  assert(strcmp(k1, k2) != 0);
  free(k1);
  free(k2);
}

// sha1_websocket zeroes its output — never leaves it uninitialised — for every
// input it refuses: no input, the empty key, and a key past the 4096-byte cap.
static void test_sha1_input_validation(void) {
  unsigned char out[20];
  const unsigned char zero[20] = {0};
  memset(out, 0xAB, sizeof(out));
  sha1_websocket(NULL, out);
  assert(memcmp(out, zero, sizeof(out)) == 0);
  sha1_websocket("dGhlIHNhbXBsZSBub25jZQ==", NULL); // no digest sink: no fault
  memset(out, 0xAB, sizeof(out));
  sha1_websocket("", out);
  assert(memcmp(out, zero, sizeof(out)) == 0);
  static char oversized[5000];
  memset(oversized, 'k', sizeof(oversized) - 1);
  oversized[sizeof(oversized) - 1] = '\0';
  memset(out, 0xAB, sizeof(out));
  sha1_websocket(oversized, out);
  assert(memcmp(out, zero, sizeof(out)) == 0);
  // The RFC 6455 §1.3 sample key hashes to a non-zero digest.
  sha1_websocket("dGhlIHNhbXBsZSBub25jZQ==", out);
  assert(memcmp(out, zero, sizeof(out)) != 0);
}

// The RFC 6455 §1.3 sample handshake: the accept token for the sample key is
// pinned in the spec itself — the strongest possible golden for the SHA-1 +
// base64 accept pipeline [BUILTIN-WEBSOCKET-HANDSHAKE].
static void test_handshake_response_rfc6455(void) {
  char *resp = create_websocket_handshake_response("dGhlIHNhbXBsZSBub25jZQ==");
  assert(resp != NULL);
  assert(strstr(resp, "HTTP/1.1 101 Switching Protocols\r\n") == resp);
  assert(strstr(resp, "Upgrade: websocket") != NULL);
  assert(strstr(resp, "Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=") !=
         NULL);
  free(resp);
}

// The handshake refuses every key it cannot trust: absent, the wrong length,
// or carrying a byte outside the base64 alphabet.
static void test_handshake_key_rejections(void) {
  assert(create_websocket_handshake_response(NULL) == NULL);
  assert(create_websocket_handshake_response("") == NULL);
  assert(create_websocket_handshake_response("too-short") == NULL);
  assert(create_websocket_handshake_response(
             "dGhlIHNhbXBsZSBub25jZQ==extra") == NULL);
  assert(create_websocket_handshake_response("dGhlIHNhbXBsZSBub25j!Q==") ==
         NULL);
  assert(create_websocket_handshake_response("dGhlIHNhbXBsZSBub25j Q==") ==
         NULL);
}

// get_next_id hands out strictly increasing, never-reused handles.
static void test_next_id_monotonic(void) {
  int64_t first = get_next_id();
  int64_t second = get_next_id();
  assert(first > 0);
  assert(second == first + 1);
}

static bool is_base64_char(char c) {
  return isalnum((unsigned char)c) || c == '+' || c == '/' || c == '=';
}

// [BUILTIN-WEBSOCKET-HANDSHAKE] "A key is accepted only when it is exactly 24
// base64 characters": every character class at that length is a key, and no
// other length or byte is. Each 101 is the whole response, released whole.
static void test_handshake_key_is_exactly_24_base64_characters(void) {
  static const char *const keys[] = {
      "dGhlIHNhbXBsZSBub25jZQ==", "ABCDEFGHIJKLMNOPQRSTUVWX", "abcdefghijklmnopqrstuvwx",
      "012345678901234567890123", "+/+/+/+/+/+/+/+/+/+/+/+/", "Aa0+/Aa0+/Aa0+/Aa0+/Aa==",
  };
  long live = osp_alloc_live();
  for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++) {
    char *response = create_websocket_handshake_response(keys[i]);
    assert(response != NULL && strlen(response) == WS_RESPONSE_BYTES);
    assert(strncmp(response, WS_ACCEPT_PREFIX, sizeof(WS_ACCEPT_PREFIX) - 1) == 0);
    const char *accept = response + sizeof(WS_ACCEPT_PREFIX) - 1;
    assert(strlen(accept) == 32 && accept[28] == '\r' && accept[30] == '\r' && accept[31] == '\n');
    // 20 digest bytes encode to 27 data characters and one pad.
    for (size_t j = 0; j < 27; j++) {
      assert(is_base64_char(accept[j]) && accept[j] != '=');
    }
    assert(accept[27] == '=');
    free(response);
  }
  static const char *const refused[] = {
      "dGhlIHNhbXBsZSBub25jZQ=", "dGhlIHNhbXBsZSBub25jZQ===", "dGhlIHNhbXBsZSBub25jZQ==\x7f",
      "dGhlIHNhbXBsZSBub25jZQ-=", "dGhlIHNhbXBsZSBub25jZQ_=", "dGhlIHNhbXBsZSBub25jZ \r\n",
      "                        ", "\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9\xc3\xa9",
  };
  for (size_t i = 0; i < sizeof(refused) / sizeof(refused[0]); i++) {
    assert(create_websocket_handshake_response(refused[i]) == NULL);
  }
  assert(osp_alloc_live() == live && "every 101 is released; every refusal allocates nothing");
}

// [BUILTIN-WEBSOCKET-HANDSHAKE] "The client generates its own key as base64 of
// 16 random bytes": 22 data characters, canonically encoding 128 bits, then two
// '='; a key the server accepts; and never one drawn before.
static void test_client_key_is_sixteen_fresh_bytes(void) {
  static const char alphabet[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  enum { DRAWS = 64 };
  static char *drawn[DRAWS];
  for (int i = 0; i < DRAWS; i++) {
    drawn[i] = generate_websocket_key();
    assert(drawn[i] != NULL && strlen(drawn[i]) == 24);
    for (int j = 0; j < 22; j++) {
      const char *at = strchr(alphabet, drawn[i][j]);
      assert(at != NULL && "a data character is one of the 64");
      if (j == 21) {
        assert((at - alphabet) % 16 == 0 && "the last data character carries 2 bits, not 6");
      }
    }
    assert(drawn[i][22] == '=' && drawn[i][23] == '=');
    char *response = create_websocket_handshake_response(drawn[i]);
    assert(response != NULL && "the client's own key is one the server accepts");
    free(response);
    for (int j = 0; j < i; j++) {
      assert(strcmp(drawn[i], drawn[j]) != 0 && "fresh bytes every time");
    }
  }
  for (int i = 0; i < DRAWS; i++) {
    free(drawn[i]);
  }
}

// [BUILTIN-WEBSOCKET-HANDSHAKE] "RFC 9110 5.1 makes every field name
// case-insensitive; RFC 6455 4.2.1 wants `Upgrade` to list `websocket` and
// `Connection` to list the token `Upgrade`, in any case and among any others.
// Repeated lines all count." Lines that are not fields are passed over, the
// blank line ends the request's head, and the first key is the key.
static HttpUpgrade upgrade_of(const char *head) { return http_read_upgrade(head, strlen(head)); }

static void test_upgrade_request_is_read_as_the_rfcs_allow(void) {
  static const char *const handshakes[] = {
      "GET / HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: k\r\n\r\n",
      "GET / HTTP/1.1\r\nupgrade: WebSocket\r\nconnection: upgrade\r\nsec-websocket-key: k\r\n\r\n",
      "GET / HTTP/1.1\r\nUpgrade: h2c, websocket\r\nConnection: keep-alive, Upgrade\r\nSec-WebSocket-Key: k\r\n\r\n",
      "GET / HTTP/1.1\r\nUpgrade: websocket \r\nConnection: close\r\nConnection: Upgrade\r\nSec-WebSocket-Key: k \r\n\r\n",
      "GET / HTTP/1.1\r\nUpgrade: h2c\r\nUPGRADE: WEBSOCKET\r\nConnection: Upgrade\r\nSec-WebSocket-Key: k\r\n\r\n",
      "GET / HTTP/1.1\r\nUpgrade:\twebsocket\r\nConnection:\tUpgrade\t\r\nSec-WebSocket-Key:\tk\t\r\n\r\n",
      "GET / HTTP/1.1\nUpgrade: websocket\nConnection: Upgrade\nSec-WebSocket-Key: k\n\n",
      // One head, spelled on one literal: the compiler reads two adjacent literals as a slip.
      "GET http://h/x HTTP/1.1\r\nno colon\r\n: empty name\r\nUpgradeX: websocket\r\nConnection-Extra: Upgrade\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: k\r\n\r\n",
  };
  for (size_t i = 0; i < sizeof(handshakes) / sizeof(handshakes[0]); i++) {
    HttpUpgrade upgrade = upgrade_of(handshakes[i]);
    assert(upgrade.upgrade && upgrade.connection && "a handshake in any spelling");
    assert(upgrade.key_len == 1 && strncmp(upgrade.key, "k", 1) == 0 && "the value's blanks are trimmed");
  }
  HttpUpgrade first = upgrade_of("GET / HTTP/1.1\r\nSec-WebSocket-Key: first\r\nSec-WebSocket-Key: second\r\n\r\n");
  assert(first.key_len == 5 && strncmp(first.key, "first", 5) == 0 && "the first key is the key");
  static const struct {
    const char *head;
    bool upgrade;
    bool connection;
  } not_a_handshake[] = {
      {"GET / HTTP/1.1\r\nUpgrade: websocket\r\n\r\n", true, false},
      {"GET / HTTP/1.1\r\nConnection: Upgrade\r\n\r\n", false, true},
      {"GET / HTTP/1.1\r\nUpgrade: h2c\r\nConnection: Upgrade\r\n\r\n", false, true},
      {"GET / HTTP/1.1\r\nUpgrade: websocketx\r\nConnection: Upgrades\r\n\r\n", false, false},
      {"GET / HTTP/1.1\r\nUpgrade websocket\r\nConnection Upgrade\r\n\r\n", false, false},
      {"GET / HTTP/1.1\r\nX-Upgrade: websocket\r\nX-Connection: Upgrade\r\n\r\n", false, false},
      {"GET / HTTP/1.1\r\n\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n", false, false},
      {"", false, false},
  };
  for (size_t i = 0; i < sizeof(not_a_handshake) / sizeof(not_a_handshake[0]); i++) {
    HttpUpgrade upgrade = upgrade_of(not_a_handshake[i].head);
    assert(upgrade.upgrade == not_a_handshake[i].upgrade);
    assert(upgrade.connection == not_a_handshake[i].connection);
    assert(upgrade.key_len == 0 && strcmp(upgrade.key, "") == 0 && "a request with no key has none");
  }
}

// [BUILTIN-WEBSOCKET-HANDSHAKE] "Any refusal ... yields no response rather than
// a partial one": no Connection: Upgrade, no key, or a key too long to be one
// is no response; a complete upgrade is the RFC's 101 with its accept token.
static void test_accept_response_needs_a_complete_upgrade(void) {
  static const char key[] = "dGhlIHNhbXBsZSBub25jZQ==";
  HttpUpgrade upgrade = {.upgrade = true, .connection = true, .key = key, .key_len = sizeof(key) - 1};
  char *response = create_websocket_accept_response(&upgrade);
  assert(response != NULL && strstr(response, "Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n") != NULL);
  free(response);
  upgrade.connection = false;
  assert(create_websocket_accept_response(&upgrade) == NULL && "no Connection: Upgrade");
  upgrade.connection = true;
  upgrade.key_len = 0;
  assert(create_websocket_accept_response(&upgrade) == NULL && "no key");
  static const char long_key[WS_KEY_INPUT_ROOM] = "dGhlIHNhbXBsZSBub25jZQ==x"; // 25 characters, padded
  upgrade.key = long_key;
  upgrade.key_len = 65;
  assert(create_websocket_accept_response(&upgrade) == NULL && "a value too long to be a key");
  upgrade.key_len = 25;
  assert(create_websocket_accept_response(&upgrade) == NULL && "25 characters are not a key");
}

#include "http_shared_spec_tests.h"

int main(void) {
  test_http_method_strings();
  test_url_parsing();
  test_url_rejections();
  test_base64_vectors();
  test_websocket_key();
  test_sha1_input_validation();
  test_handshake_response_rfc6455();
  test_handshake_key_rejections();
  test_next_id_monotonic();
  test_handshake_key_is_exactly_24_base64_characters();
  test_client_key_is_sixteen_fresh_bytes();
  test_upgrade_request_is_read_as_the_rfcs_allow();
  test_accept_response_needs_a_complete_upgrade();
  run_http_shared_spec_tests();
  printf("✅ http_shared tests passed\n");
  return 0;
}
