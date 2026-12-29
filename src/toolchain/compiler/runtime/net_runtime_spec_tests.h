// Spec-driven permutations for the TLS session and the local address, included
// by net_runtime_tests.c (size budget) so they reach its loopback echo server:
// [FFI-TLS-CLIENT] (argument bounds before any resolution, every hex shape,
// exact-count reads and the partial bytes a timeout keeps, every byte value)
// and [FFI-TLS-UNVERIFIED] (an expired certificate from another name is taken).
#ifndef OSPREY_NET_RUNTIME_SPEC_TESTS_H
#define OSPREY_NET_RUNTIME_SPEC_TESTS_H

#define EXPIRED_PORT test_port(11)
// The echo server's port is chosen at run time: a tag the table resolves.
#define ECHO_PORT_TAG INT64_C(-1000000)

// --- [FFI-TLS-CLIENT] --------------------------------------------------------
// "tlsConnect requires a nonempty host, a port from 1 through 65535 and a
// timeout from 1 through 60000 milliseconds; invalid arguments return -1
// before resolution or connection": every edge, and a bad argument for an
// unresolvable name never reaches the resolver.
static const struct {
  char *host;
  int64_t port; // ECHO_PORT_TAG: the echo server's port
  int64_t timeout_ms;
  int64_t expected;
} CONNECT_CASES[] = {
    {NULL, ECHO_PORT_TAG, 100, -1},
    {"", ECHO_PORT_TAG, 100, -1},
    {LOOPBACK, 0, 100, -1},
    {LOOPBACK, -1, 100, -1},
    {LOOPBACK, INT64_MIN, 100, -1},
    {LOOPBACK, 65536, 100, -1},
    {LOOPBACK, INT64_MAX, 100, -1},
    {LOOPBACK, ECHO_PORT_TAG, 0, -1},
    {LOOPBACK, ECHO_PORT_TAG, -1, -1},
    {LOOPBACK, ECHO_PORT_TAG, INT64_MIN, -1},
    {LOOPBACK, ECHO_PORT_TAG, 60001, -1},
    {LOOPBACK, ECHO_PORT_TAG, INT64_MAX, -1},
    {NOWHERE, 0, 100, -1},
    {NOWHERE, ECHO_PORT_TAG, 0, -1},
    {LOOPBACK, 1, 100, -4},
    {LOOPBACK, 65535, 100, -4},
    {NOWHERE, ECHO_PORT_TAG, 1, -2},
    {NOWHERE, ECHO_PORT_TAG, 60000, -2},
};

static void check_connect_case(char *host, int64_t port, int64_t timeout_ms, int64_t expected) {
  unsigned before = nowhere_calls;
  int64_t got = osprey_tls_connect(host, port, timeout_ms);
  unsigned resolutions = nowhere_calls - before;
  assert(got == expected && "the reason the spec names");
  assert(resolutions == (expected == -2 ? 1u : 0u) && "-1 comes before resolution; -2 is the resolution");
  assert(OSP_REFUSED(osprey_tls_close(got > 0 ? got : 1), -1, "tlsClose", "no session with that handle") && "a refused dial leaves no session behind");
}

// A valid argument at each edge reaches the connection: the port this test
// just proved closed refuses each one.
static const struct {
  int64_t port;
  int64_t timeout_ms;
} CONNECT_EDGES[] = {{1, 1}, {1, 60000}, {65535, 1}, {65535, 60000}};

static void check_connect_edges(void) {
  for (size_t i = 0; i < sizeof CONNECT_CASES / sizeof CONNECT_CASES[0]; i++) {
    int64_t port = CONNECT_CASES[i].port == ECHO_PORT_TAG ? ECHO_PORT : CONNECT_CASES[i].port;
    check_connect_case(CONNECT_CASES[i].host, port, CONNECT_CASES[i].timeout_ms, CONNECT_CASES[i].expected);
  }
  for (size_t i = 0; i < sizeof CONNECT_EDGES / sizeof CONNECT_EDGES[0]; i++) {
    assert(OSP_REFUSED(osprey_tls_connect(LOOPBACK, CONNECT_EDGES[i].port, CONNECT_EDGES[i].timeout_ms), -4, "tlsConnect", "connection refused or timed out"));
  }
}

// "Bytes cross the boundary as lowercase hex text, two characters per byte"
// and "tlsSendHex returns 0, or Error for an unknown handle, text that is not
// hex": every shape of text, and an unknown handle of every magnitude. A
// refused text never wrote, so the session's status is the one before it.
// What the accepted rows echo back, in order.
#define HEX_ECHO "00ff" "00ff" "abcd" "0000" "ffff" "fffe"

static const struct {
  char *hex;
  int64_t expected;
} HEX_CASES[] = {
    {"", 0},   {"0", -2},   {"abc", -2}, {"zz", -2}, {"0g", -2}, {" 1", -2}, {"1 ", -2},
    {"0x", -2}, {"-1", -2}, {"+1", -2},  {"G0", -2}, {"0G", -2}, {"00ff", 0}, {"00FF", 0},
    {"AbCd", 0}, {"0000", 0}, {"ffff", 0}, {"FFfe", 0},
};

static const int64_t UNKNOWN_HANDLES[] = {0, -1, 65, INT64_MIN, INT64_MAX};

static void check_hex_cases(int64_t h) {
  for (size_t i = 0; i < sizeof HEX_CASES / sizeof HEX_CASES[0]; i++) {
    assert(osprey_tls_send_hex(h, HEX_CASES[i].hex) == HEX_CASES[i].expected);
    assert(osprey_tls_status(h) == 0 && "a refused text is no write");
  }
  assert(exchange(h, NULL, (sizeof(HEX_ECHO) - 1) / 2, 2000, HEX_ECHO) == 0 && "the accepted rows echoed, in order");
  for (size_t i = 0; i < sizeof UNKNOWN_HANDLES / sizeof UNKNOWN_HANDLES[0]; i++) {
    assert(OSP_REFUSED(osprey_tls_send_hex(UNKNOWN_HANDLES[i], (char *)"ab"), -1, "tlsSendHex", "no session with that handle"));
    assert(OSP_REFUSED(osprey_tls_send_hex(UNKNOWN_HANDLES[i], NULL), -1, "tlsSendHex", "no session with that handle"));
    assert(OSP_REFUSED(osprey_tls_status(UNKNOWN_HANDLES[i]), -1, "tlsStatus", "no session with that handle"));
    assert(OSP_REFUSED(osprey_tls_close(UNKNOWN_HANDLES[i]), -1, "tlsClose", "no session with that handle"));
    assert(OSP_REFUSED(osprey_tls_recv_hex(UNKNOWN_HANDLES[i], 1, 100), NULL, "tlsRecvHex", "no session with that handle"));
  }
}

// Every byte value crosses whole and comes back as two lower-case hex digits.
static void check_every_byte_value(int64_t h) {
  static char hex[256 * 2 + 1];
  static const char digits[] = "0123456789abcdef";
  for (size_t b = 0; b < 256; b++) {
    hex[b * 2] = digits[(b >> 4) & 15];
    hex[b * 2 + 1] = digits[b & 15];
  }
  hex[sizeof hex - 1] = '\0';
  assert(osprey_tls_send_hex(h, hex) == 0);
  char *got = osprey_tls_recv_hex(h, 256, 2000);
  assert(strcmp(got, hex) == 0 && "exactly count bytes, two lower-case digits each");
  assert(osprey_tls_status(h) == 0);
}

// "tlsRecvHex returns exactly count bytes, or Error when they did not all arrive
// in time": a count outside 1..TLS_MAX_READ is refused as failed, the largest
// count is a read that times out with nothing pending.
static const int64_t REFUSED_COUNTS[] = {0, -1, INT64_MIN, (INT64_C(1) << 24) + 1, INT64_MAX};

static void check_count_bounds(int64_t h) {
  for (size_t i = 0; i < sizeof REFUSED_COUNTS / sizeof REFUSED_COUNTS[0]; i++) {
    assert(OSP_REFUSED(osprey_tls_recv_hex(h, REFUSED_COUNTS[i], 100), NULL, "tlsRecvHex", "the byte count is not valid"));
    assert(osprey_tls_status(h) == 3 && "a refused count is a failed read");
  }
  assert(OSP_REFUSED(osprey_tls_recv_hex(h, INT64_C(1) << 24, 100), NULL, "tlsRecvHex", "the bytes did not arrive in time"));
  assert(osprey_tls_status(h) == 1 && "the largest count is a read");
}

// "A timed-out read keeps the bytes it has, so the next read of the same count
// resumes the frame": every split of a frame, in order; a read of another count
// starts over rather than resuming.
static const struct {
  int64_t first;
  int64_t whole;
} SPLIT_CASES[] = {{1, 2}, {2, 3}, {3, 5}, {5, 8}, {7, 8}};

static void hex_of_bytes(char *out, char first, size_t count) {
  for (size_t i = 0; i < count; i++) {
    snprintf(out + i * 2, 3, "%02x", (unsigned char)(first + i));
  }
  out[count * 2] = '\0';
}

static void check_split_case(int64_t h, int64_t first, int64_t whole) {
  char part[32];
  char frame[32];
  hex_of_bytes(part, 0x10, (size_t)first);
  hex_of_bytes(frame, 0x10, (size_t)whole);
  assert(osprey_tls_send_hex(h, part) == 0);
  assert(OSP_REFUSED(osprey_tls_recv_hex(h, whole, 200), NULL, "tlsRecvHex", "the bytes did not arrive in time"));
  assert(osprey_tls_status(h) == 1 && "a short frame times out");
  assert(osprey_tls_send_hex(h, frame + first * 2) == 0);
  char *got = osprey_tls_recv_hex(h, whole, 2000);
  assert(strcmp(got, frame) == 0 && "the next read of the same count resumes the frame");
  assert(osprey_tls_status(h) == 0);
}

static void check_partial_reads_resume(int64_t h) {
  for (size_t i = 0; i < sizeof SPLIT_CASES / sizeof SPLIT_CASES[0]; i++) {
    check_split_case(h, SPLIT_CASES[i].first, SPLIT_CASES[i].whole);
  }
  assert(osprey_tls_send_hex(h, "010203") == 0);
  assert(osprey_tls_recv_hex(h, 5, 200) == NULL && osprey_tls_status(h) == 1);
  assert(osprey_tls_recv_hex(h, 2, 100) == NULL && "another count starts over");
  assert(osprey_tls_send_hex(h, "0405") == 0);
  char *got = osprey_tls_recv_hex(h, 2, 2000);
  assert(strcmp(got, "0405") == 0 && "the three kept bytes went with the old count");
}

// "netLocalAddress names the local IPv4 interface that routes to a host, or returns Error":
// every invalid port and unresolvable host, and the port edges on loopback.
static const struct {
  char *host;
  int64_t port;
  const char *expected;
} LOCAL_CASES[] = {
    {NULL, 9, NULL},     {"", 9, NULL},         {NOWHERE, 9, NULL},   {LOOPBACK, 0, NULL},    {LOOPBACK, -1, NULL},
    {LOOPBACK, 65536, NULL}, {LOOPBACK, INT64_MIN, NULL}, {LOOPBACK, INT64_MAX, NULL},
    {LOOPBACK, 1, LOOPBACK}, {LOOPBACK, 65535, LOOPBACK}, {LOOPBACK, 9, LOOPBACK},
};

static void check_local_address_cases(void) {
  for (size_t i = 0; i < sizeof LOCAL_CASES / sizeof LOCAL_CASES[0]; i++) {
    char *got = osprey_net_local_address(LOCAL_CASES[i].host, LOCAL_CASES[i].port);
    const char *want = LOCAL_CASES[i].expected;
    assert(want ? got != NULL && strcmp(got, want) == 0 : got == NULL && osp_io_error() != NULL);
  }
}

// --- [FFI-TLS-UNVERIFIED] ----------------------------------------------------
// "The session does not verify the peer. It exists for local devices with
// self-signed certificates": a certificate that expired an hour ago, for a
// name that is not the host, is taken, and the session carries bytes.
static X509 *expired_self_signed(EVP_PKEY *key) {
  X509 *x = self_signed(key);
  X509_gmtime_adj(X509_getm_notBefore(x), -7200);
  X509_gmtime_adj(X509_getm_notAfter(x), -3600);
  assert(X509_sign(x, key, EVP_sha256()) != 0);
  return x;
}

static void check_an_expired_certificate_is_taken(void) {
  int64_t h = osprey_tls_connect(LOOPBACK, EXPIRED_PORT, 2000);
  assert(h >= 1 && "no verification: an expired certificate from another name is taken");
  exchange(h, "cafe", 2, 2000, "cafe");
  assert(exchange(h, "00", 1, 2000, "00") == 0 && "the session carries bytes");
  close_session(h);
}

void run_net_spec_tests(void) {
  check_connect_edges();
  int64_t h = session(ECHO_PORT);
  check_hex_cases(h);
  check_every_byte_value(h);
  check_count_bounds(h);
  check_partial_reads_resume(h);
  close_session(h);
  check_local_address_cases();
  check_an_expired_certificate_is_taken();
  printf("  ok  net spec permutations\n");
}

#endif // OSPREY_NET_RUNTIME_SPEC_TESTS_H
