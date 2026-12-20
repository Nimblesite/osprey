// TLS origin tests, split from http_runtime_tests.c: a real OpenSSL server
// presenting test-generated certificate chains, so peer verification is
// asserted end to end [HTTP-STATUS-CLIENT].
#include "test_loopback.h"
#include "http_client_internal.h"
#include "http_runtime_tests.h"
#include "io_error.h"
#include "http_shared.h"
#include "socket_safety.h"

#include <assert.h>
#include <inttypes.h>
#include <signal.h>
#include <stdatomic.h>
#include <openssl/err.h>
#include <openssl/pem.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>


// ---------------------------------------------------------------------------
// TLS origin: a real OpenSSL server presenting a test-generated certificate
// chain, so peer verification is asserted end to end [HTTP-STATUS-CLIENT].
// ---------------------------------------------------------------------------

#define TLS_PORT test_port(5)

// A self-signed root (basicConstraints CA:TRUE) when issuer is NULL, otherwise
// a leaf signed by that issuer. `san` is an X509V3 value such as
// "IP:127.0.0.1" or "DNS:wrong.example".
static X509 *tls_test_cert(EVP_PKEY *sign_key, X509 *issuer, EVP_PKEY *pub,
                           const char *cn, const char *san) {
  X509 *x = X509_new();
  if (!x) {
    return NULL;
  }
  ASN1_INTEGER_set(X509_get_serialNumber(x), (long)rand());
  X509_gmtime_adj(X509_getm_notBefore(x), -3600);
  X509_gmtime_adj(X509_getm_notAfter(x), 3600);
  X509_NAME *name = X509_NAME_dup(X509_get_subject_name(x));
  X509_NAME_add_entry_by_txt(name, "CN", MBSTRING_ASC,
                             (const unsigned char *)cn, -1, -1, 0);
  X509_set_subject_name(x, name);
  X509_set_issuer_name(x, issuer ? X509_get_subject_name(issuer) : name);
  X509_NAME_free(name);
  X509_set_pubkey(x, pub);
  const char *ext_name = issuer ? "subjectAltName" : "basicConstraints";
  const char *ext_value = issuer ? san : "critical,CA:TRUE";
  X509_EXTENSION *ext = X509V3_EXT_conf(NULL, NULL, ext_name, ext_value);
  if (!ext || X509_add_ext(x, ext, -1) != 1) {
    X509_EXTENSION_free(ext);
    X509_free(x);
    return NULL;
  }
  X509_EXTENSION_free(ext);
  if (X509_sign(x, sign_key, EVP_sha256()) == 0) {
    X509_free(x);
    return NULL;
  }
  return x;
}

typedef struct {
  int listen_fd;
  pthread_t thread;
  SSL_CTX *ctx;
  const char *reply;
  bool abrupt; // close without the close_notify, as a cut connection does
  bool hold_open; // keep the session open after replying, until the client leaves
  unsigned drip_us; // send the reply's TLS records a byte at a time, this far apart
  bool hold_handshake; // wait for release_handshake after accepting, before the handshake
  atomic_bool accepted; // set once the client's connection is accepted
  atomic_bool release_handshake; // set once the test has closed the client
  char request[MAX_HTTP_BUFFER];
} TlsOrigin;

// Feeds origin_read_request_via from the TLS session.
static long tls_receive(void *conn, char *out, size_t capacity) {
  return SSL_read((SSL *)conn, out, (int)capacity);
}

// Writes the reply's records into memory, then puts them on the wire one byte at a
// time: a client's SSL_read can sit inside one record for as long as this goes on.
static void tls_origin_drip(SSL *ssl, int fd, const char *reply, unsigned drip_us) {
  BIO *pending = BIO_new(BIO_s_mem());
  assert(pending != NULL);
  SSL_set0_wbio(ssl, pending); // the session owns it now
  assert(SSL_write(ssl, reply, (int)strlen(reply)) > 0);
  char byte;
  while (BIO_read(pending, &byte, 1) == 1 && osp_socket_send(fd, &byte, 1) == 1) {
    usleep(drip_us);
  }
}

static void *tls_origin_thread(void *arg) {
  TlsOrigin *origin = (TlsOrigin *)arg;
  int fd = accept(origin->listen_fd, NULL, NULL);
  if (fd < 0) {
    return NULL;
  }
  (void)osp_socket_configure_no_sigpipe(fd); // the client may leave mid-reply
  atomic_store(&origin->accepted, true);
  while (origin->hold_handshake && !atomic_load(&origin->release_handshake)) {
    usleep(1000);
  }
  SSL *ssl = SSL_new(origin->ctx);
  if (ssl) {
    SSL_set_fd(ssl, fd);
    if (SSL_accept(ssl) == 1) {
      origin_read_request_via(ssl, tls_receive, origin->request,
                              sizeof(origin->request));
      if (origin->drip_us) {
        tls_origin_drip(ssl, fd, origin->reply, origin->drip_us);
      } else if (origin->reply) {
        SSL_write(ssl, origin->reply, (int)strlen(origin->reply));
      }
      char byte;
      while (origin->hold_open && SSL_read(ssl, &byte, 1) > 0) {
      }
    }
    if (!origin->abrupt) {
      SSL_shutdown(ssl); // the close_notify that says nothing was cut off
    }
    SSL_free(ssl);
  }
  close(fd);
  return NULL;
}

static void tls_origin_start(TlsOrigin *origin, X509 *leaf, EVP_PKEY *leaf_key,
                             const char *reply) {
  memset(origin, 0, sizeof(*origin));
  origin->reply = reply;
  origin->ctx = SSL_CTX_new(TLS_server_method());
  assert(origin->ctx != NULL);
  assert(SSL_CTX_use_certificate(origin->ctx, leaf) == 1);
  assert(SSL_CTX_use_PrivateKey(origin->ctx, leaf_key) == 1);
  origin->listen_fd = test_loopback_listen(TLS_PORT);
  assert(pthread_create(&origin->thread, NULL, tls_origin_thread, origin) == 0);
}

static void tls_origin_stop(TlsOrigin *origin) {
  assert(pthread_join(origin->thread, NULL) == 0);
  close(origin->listen_fd);
  SSL_CTX_free(origin->ctx);
}

// One https:// client aimed at the TLS origin on TLS_PORT for `host`.
static int64_t tls_client(const char *host) {
  char url[128];
  snprintf(url, sizeof(url), "https://%s:%d", host, TLS_PORT);
  int64_t client_id = http_create_client(url, 3000);
  assert(client_id > 0);
  return client_id;
}

// Publishes the test CA through SSL_CERT_FILE -- the trust channel a user of
// the client runtime already has. Returns the heap path of the CA bundle.
static char *tls_ca_file_publish(X509 *ca) {
  const char *dir = getenv("TMPDIR");
  char path[512];
  snprintf(path, sizeof(path), "%s/osprey-tls-ca-%d.pem",
           (dir && *dir) ? dir : "/tmp", (int)getpid());
  BIO *bio = BIO_new_file(path, "w");
  assert(bio != NULL);
  assert(PEM_write_bio_X509(bio, ca) == 1);
  BIO_free(bio);
  assert(setenv("SSL_CERT_FILE", path, 1) == 0);
  return strdup(path);
}

// Restores SSL_CERT_FILE to the ORIGINAL value captured before any mutation
// (`prev`, NULL meaning it was unset) and removes the published bundle. No
// temporary environment variable: the original travels by argument, so it
// cannot be clobbered by the mutation it survives.
static void tls_ca_file_restore(char *path, const char *prev) {
  if (prev && *prev) {
    assert(setenv("SSL_CERT_FILE", prev, 1) == 0);
  } else {
    assert(unsetenv("SSL_CERT_FILE") == 0);
  }
  unlink(path);
  free(path);
}

// A fresh RSA key plus the leaf certificate `tls_test_cert` issues over it;
// the caller frees both members.
typedef struct {
  EVP_PKEY *key;
  X509 *cert;
} TlsLeaf;

static TlsLeaf tls_leaf_issue(EVP_PKEY *ca_key, X509 *ca, const char *cn,
                              const char *san) {
  TlsLeaf pair;
  pair.key = EVP_RSA_gen(2048);
  pair.cert = tls_test_cert(ca_key, ca, pair.key, cn, san);
  assert(pair.cert != NULL);
  return pair;
}

// Serves `cert` with a reply the client must never see, then asserts a GET
// is refused with the TLS error (-12) and tears the origin down.
static void tls_assert_refused(TlsLeaf pair, const char *host) {
  TlsOrigin origin;
  tls_origin_start(&origin, pair.cert, pair.key,
                   "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nbad");
  int64_t client_id = tls_client(host);
  osp_io_error_clear();
  assert(http_get(client_id, (char *)(uintptr_t) "/x",
                  (char *)(uintptr_t) "") == -12);
  assert(osp_io_error() != NULL && strstr(osp_io_error(), "http tls:") != NULL &&
         strstr(osp_io_error(), host) != NULL);
  osp_io_error_clear();
  tls_origin_stop(&origin);
  X509_free(pair.cert);
  EVP_PKEY_free(pair.key);
  http_close_client(client_id);
}

// A leaf cert for `san` behind the issuer must be refused with the TLS error
// when it is for the WRONG identity (or the issuer is untrusted, ca NULL).
static void tls_expect_rejected(EVP_PKEY *ca_key, X509 *ca, const char *cn,
                                const char *san, const char *host) {
  tls_assert_refused(tls_leaf_issue(ca_key, ca, cn, san), host);
}

// Serves `reply` behind a leaf cert VALID for `host`, and asserts the full
// response-handle round trip: status, body, and the request the origin saw.
static void tls_expect_served(EVP_PKEY *ca_key, X509 *ca, const char *cn,
                              const char *san, const char *host,
                              const char *expect_body) {
  TlsLeaf pair = tls_leaf_issue(ca_key, ca, cn, san);
  char reply[128];
  snprintf(reply, sizeof(reply), "HTTP/1.1 200 OK\r\nContent-Length: %zu\r\n\r\n%s",
           strlen(expect_body), expect_body);
  TlsOrigin origin;
  tls_origin_start(&origin, pair.cert, pair.key, reply);
  int64_t client_id = tls_client(host);
  osp_io_error_clear();
  int64_t handle = http_get_response(client_id, (char *)(uintptr_t) "/x",
                                     (char *)(uintptr_t) "");
  if (handle < 1) {
    const char *error = osp_io_error();
    fprintf(stderr, "TLS round trip to %s returned %" PRId64 ": %s\n",
            host, handle, error ? error : "no runtime error recorded");
  }
  assert(handle >= 1);
  assert(http_response_status(handle) == 200);
  char *body = http_response_body(handle);
  assert(body != NULL && strcmp(body, expect_body) == 0);
  osp_release(body);
  assert(http_response_free(handle) == 0);
  tls_origin_stop(&origin);
  assert(strncmp(origin.request, "GET /x HTTP/1.1", 15) == 0);
  X509_free(pair.cert);
  EVP_PKEY_free(pair.key);
  http_close_client(client_id);
}

// GET /x through client_id from the started origin, then stop both; returns the handle.
static int64_t tls_fetch(TlsOrigin *origin, int64_t client_id) {
  int64_t handle = http_get_response(client_id, (char *)(uintptr_t) "/x",
                                     (char *)(uintptr_t) "");
  tls_origin_stop(origin);
  http_close_client(client_id);
  return handle;
}

typedef struct {
  int64_t client;
  int64_t handle;
} InFlightGet;

static void *tls_in_flight_get(void *arg) {
  InFlightGet *get = (InFlightGet *)arg;
  get->handle = http_get_response(get->client, (char *)(uintptr_t) "/x", (char *)(uintptr_t) "");
  return NULL;
}

// #415: closing a client while its request waits on the TLS handshake must not
// free what the request still reads (the SNI name, the Host header). The request
// finishes against the values it started with, and the origin sees an intact Host.
static void tls_expect_close_mid_request(EVP_PKEY *ca_key, X509 *ca) {
  TlsLeaf pair = tls_leaf_issue(ca_key, ca, "loopback", "IP:127.0.0.1");
  TlsOrigin origin;
  tls_origin_start(&origin, pair.cert, pair.key, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
  origin.hold_handshake = true; // read only once the client below connects
  InFlightGet get = {tls_client("127.0.0.1"), 0};
  pthread_t requester;
  assert(pthread_create(&requester, NULL, tls_in_flight_get, &get) == 0);
  int accepted_waits = 0;
  while (!atomic_load(&origin.accepted) && accepted_waits < 5000) {
    usleep(1000);
    accepted_waits++;
  }
  assert(atomic_load(&origin.accepted) && "TLS origin must accept the client");
  assert(http_close_client(get.client) == 0);
  for (int i = 0; i < 64; i++) { // reuse the freed blocks, as other threads would
    char *churn = malloc(16);
    assert(churn != NULL);
    memset(churn, 'X', 15);
    churn[15] = '\0';
    free(churn);
  }
  atomic_store(&origin.release_handshake, true);
  assert(pthread_join(requester, NULL) == 0);
  tls_origin_stop(&origin);
  assert(get.handle >= 1);
  assert(http_response_status(get.handle) == 200);
  assert(http_response_free(get.handle) == 0);
  assert(strstr(origin.request, "\r\nHost: 127.0.0.1\r\n") != NULL);
  assert(http_get_response(get.client, (char *)(uintptr_t) "/x", (char *)(uintptr_t) "") == -1);
  X509_free(pair.cert);
  EVP_PKEY_free(pair.key);
}

// One exact reply over a trusted TLS connection, returning what the client made of
// it. The caller frees any handle.
static int64_t tls_exchange(EVP_PKEY *key, X509 *leaf, const char *reply, bool abrupt) {
  TlsOrigin origin;
  tls_origin_start(&origin, leaf, key, reply);
  origin.abrupt = abrupt; // read only once the request below has arrived
  return tls_fetch(&origin, tls_client("127.0.0.1"));
}

static void tls_expect_body(EVP_PKEY *key, X509 *leaf, const char *reply, bool abrupt,
                            const char *expected) {
  int64_t handle = tls_exchange(key, leaf, reply, abrupt);
  assert(handle >= 1);
  char *body = http_response_body(handle);
  assert(body != NULL && strcmp(body, expected) == 0);
  osp_release(body);
  assert(http_response_free(handle) == 0);
}

// With no length to check against, only the close_notify says a body is whole: a
// peer on the wire can forge the TCP close, not this [HTTP-RESPONSE-FRAMING].
static void tls_expect_truncation_refused(EVP_PKEY *key, X509 *leaf) {
  static const char unframed[] = "HTTP/1.1 200 OK\r\n\r\nhalf a bo";
  tls_expect_body(key, leaf, unframed, false, "half a bo");
  osp_io_error_clear();
  assert(tls_exchange(key, leaf, unframed, true) == -14);
  assert(strcmp(osp_io_error(), "http response: body: truncated") == 0);
  osp_io_error_clear();
  tls_expect_body(key, leaf, unframed, false, "half a bo");
  tls_expect_body(key, leaf, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", true, "ok");
  tls_expect_body(key, leaf,
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n", true, "ok");
  assert(tls_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nok", true) == -14);
  osp_io_error_clear();
}

static void *raw_hangup_serve(void *arg) {
  int fd = accept(*(int *)arg, NULL, NULL);
  if (fd >= 0) close(fd);
  return NULL;
}

// Peer closing during TLS handshake returns a TLS error, never SIGPIPE (#671).
static void tls_expect_peer_gone_during_handshake(int64_t cid) {
  int lfd = test_loopback_listen(TLS_PORT);
  pthread_t tid;
  assert(pthread_create(&tid, NULL, raw_hangup_serve, &lfd) == 0);
  osp_io_error_clear();
  assert(http_get(cid, (char *)(uintptr_t) "/hangup", (char *)(uintptr_t) "") == -12);
  assert(strstr(osp_io_error(), "http tls") != NULL);
  pthread_join(tid, NULL);
  close(lfd);
  osp_io_error_clear();
}

// An https:// origin that hangs up while a body is being sent is an error for the
// caller, not a SIGPIPE that kills the process. OpenSSL writes the socket with
// write(), which MSG_NOSIGNAL never reaches, so Linux needs its own guard (#351)
// [HTTP-STATUS-CLIENT].
static void tls_expect_peer_gone_during_body(EVP_PKEY *ca_key, X509 *ca) {
  void (*previous)(int) = signal(SIGPIPE, SIG_DFL);
  size_t size = 16 * 1024 * 1024;
  char *body = http_test_filled_body(size, 'x');
  TlsLeaf pair = tls_leaf_issue(ca_key, ca, "loopback", "IP:127.0.0.1");
  TlsOrigin origin;
  tls_origin_start(&origin, pair.cert, pair.key, NULL);
  origin.abrupt = true; // read only once the request head has arrived
  int64_t client_id = tls_client("127.0.0.1");
  assert(http_post(client_id, (char *)(uintptr_t) "/gone", body, (char *)(uintptr_t) "") < 0);
  tls_origin_stop(&origin);
  tls_expect_peer_gone_during_handshake(client_id);
  assert(http_close_client(client_id) == 0);
  free(body);
  X509_free(pair.cert);
  EVP_PKEY_free(pair.key);
  signal(SIGPIPE, previous);
}

static int64_t tls_bounded_exchange(EVP_PKEY *key, X509 *leaf, const char *reply,
                                    int64_t timeout_ms, bool hold_open, unsigned drip_us) {
  TlsOrigin origin;
  tls_origin_start(&origin, leaf, key, reply);
  origin.hold_open = hold_open; // read only once the request below has arrived
  origin.drip_us = drip_us;
  int64_t client_id = http_create_client(TEST_URL("https", TLS_PORT), timeout_ms);
  assert(client_id > 0);
  return tls_fetch(&origin, client_id);
}

// TLS reads to the same bounds. A record dripped a byte at a time never returns from
// a blocking SSL_read, so this is what proves the bound isn't only checked between
// reads [HTTP-RESPONSE-FRAMING].
static void tls_expect_read_bounds(EVP_PKEY *key, X509 *leaf) {
  uint64_t started = osp_monotonic_ms();
  int64_t handle = tls_bounded_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", 20000, true, 0);
  assert(handle >= 1 && http_response_status(handle) == 200);
  assert(http_response_free(handle) == 0);
  handle = tls_bounded_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n", 20000, true, 0);
  assert(handle >= 1);
  assert(http_response_free(handle) == 0);
  assert((int64_t)(osp_monotonic_ms() - started) < 20000);

  osp_io_error_clear();
  started = osp_monotonic_ms();
  assert(tls_bounded_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", 100, false, 40000) == -16);
  int64_t took = (int64_t)(osp_monotonic_ms() - started);
  assert(took >= 100 * HTTP_READ_BOUND_FACTOR - 100);
  assert(strcmp(osp_io_error(), "http response: read: over the time limit") == 0);
  osp_io_error_clear();
  assert(tls_bounded_exchange(key, leaf,
      "HTTP/1.0 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nok", 3000, false, 0) == -14);
  assert(strcmp(osp_io_error(), "http response: head: Transfer-Encoding on HTTP/1.0") == 0);
  osp_io_error_clear();
}

// TLS is only a different pipe: hostile framing arriving through it is decoded or
// refused exactly as in the clear [HTTP-CHUNKED-DECODE], [HTTP-RESPONSE-FRAMING].
static void tls_expect_framing_enforced(EVP_PKEY *ca_key, X509 *ca) {
  TlsLeaf pair = tls_leaf_issue(ca_key, ca, "127.0.0.1", "IP:127.0.0.1");
  EVP_PKEY *key = pair.key;
  X509 *leaf = pair.cert;
  int64_t handle = tls_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
      "5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n", false);
  http_test_expect_reply(handle, "hello world");
  assert(tls_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n7FFFFFFF\r\nhi\r\n", false) == -14);
  assert(tls_exchange(key, leaf,
      "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel", false) == -14);
  assert(tls_exchange(key, leaf, "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhel", false) == -14);
  assert(tls_exchange(key, leaf, "HTTP/1.1 -14 X\r\n\r\nhel", false) == -8);
  tls_expect_truncation_refused(key, leaf);
  tls_expect_read_bounds(key, leaf);
  osp_io_error_clear();
  X509_free(leaf);
  EVP_PKEY_free(key);
}

// A https:// request must accept ONLY a certificate that is (a) issued by a
// trusted CA and (b) valid for the identity dialed -- an IP literal OR a DNS
// name such as localhost. An untrusted issuer, a wrong host or a wrong DNS
// name must be rejected as a TLS error, never silently served
// [HTTP-STATUS-CLIENT].
void test_client_tls_peer_verification(void) {
  printf("Testing TLS peer verification...\n");

  // 0. Capture the ORIGINAL trust environment BEFORE the untrusted case
  // clears it -- otherwise every later "restore" restores the mutation.
  const char *saved_env = getenv("SSL_CERT_FILE");
  char *saved = saved_env ? strdup(saved_env) : NULL;

  // 1. Untrusted issuer: self-signed leaf, no CA published anywhere.
  EVP_PKEY *rogue_key = EVP_RSA_gen(2048);
  X509 *rogue = tls_test_cert(rogue_key, NULL, rogue_key, "rogue",
                              "IP:127.0.0.1");
  assert(rogue != NULL);
  tls_assert_refused((TlsLeaf){rogue_key, rogue}, "127.0.0.1");

  // 2. Trusted CA, so every leaf below chains to a published root.
  EVP_PKEY *ca_key = EVP_RSA_gen(2048);
  X509 *ca = tls_test_cert(ca_key, NULL, ca_key, "Osprey Test Root", NULL);
  assert(ca != NULL);
  char *ca_file = tls_ca_file_publish(ca);

  // 2a. Wrong host: trusted issuer, but the SAN is a DNS name, not the dialed
  // IP. 2b. Wrong DNS name: dialed localhost, SAN says something else.
  tls_expect_rejected(ca_key, ca, "wrong", "DNS:wrong.example", "127.0.0.1");
  tls_expect_rejected(ca_key, ca, "not-localhost", "DNS:other.example",
                      "localhost");

  // 2c/2d. The two accepted paths: SAN matches the dialed IP literal, and SAN
  // matches the dialed DNS name (localhost).
  tls_expect_served(ca_key, ca, "loopback", "IP:127.0.0.1", "127.0.0.1",
                    "trust");
  tls_expect_served(ca_key, ca, "local", "DNS:localhost", "localhost",
                    "dns-ok");
  tls_expect_framing_enforced(ca_key, ca);
  tls_expect_close_mid_request(ca_key, ca);
  tls_expect_peer_gone_during_body(ca_key, ca);
  X509_free(ca);
  EVP_PKEY_free(ca_key);
  tls_ca_file_restore(ca_file, saved);
  free(saved);
  printf("✅ TLS peer verification passed!\n\n");
}
