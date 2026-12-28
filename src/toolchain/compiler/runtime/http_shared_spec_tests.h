// Spec-driven permutations for the shared HTTP helpers, included by
// http_shared_tests.c (size budget): field lines [HTTP-FIELDS]
// [HTTP-SERVER-HEADERS], Connection tokens [HTTP-SERVER-CONNECTIONS], hex
// digits [HTTP-CHUNKED-DECODE], URLs and server ids [HTTP-STATUS-CLIENT]
// [BUILTIN-WEBSOCKET-CLIENT], and the exit hold [HTTP-SERVER-KEEPALIVE].
#ifndef HTTP_SHARED_SPEC_TESTS_H
#define HTTP_SHARED_SPEC_TESTS_H

#include <stdint.h>
#include <stdio.h>
#include <time.h>

// --- [HTTP-FIELDS] [HTTP-SERVER-HEADERS] ------------------------------------
// "The next field line at or after *cursor": every field of a head in order,
// its name before the colon and its value after it with the blanks trimmed; a
// line without a colon is passed over, the blank line ends the section, and a
// last line ending with the head is still a line.
enum { FIELD_SLOTS = 3 };

typedef struct {
  const char *head;
  const char *names[FIELD_SLOTS];
  const char *values[FIELD_SLOTS];
  int fields;
} FieldCase;

static const FieldCase FIELD_CASES[] = {
    {"GET / HTTP/1.1\r\nHost: a\r\n\r\nbody", {"Host"}, {"a"}, 1},
    {"A: 1\r\nB:2\r\nC:\t3\t\r\n", {"A", "B", "C"}, {"1", "2", "3"}, 3},
    {"A: 1\nB: 2\n", {"A", "B"}, {"1", "2"}, 2},
    {"A: 1\r\nB: 2", {"A", "B"}, {"1", "2"}, 2},
    {"no colon here\r\nA: 1\r\n", {"A"}, {"1"}, 1},
    {": empty name\r\nA: 1\r\n", {"", "A"}, {"empty name", "1"}, 2},
    {"A:\r\n\r\nB: after\r\n", {"A"}, {""}, 1},
    {"A: one two\r\nA: three\r\n", {"A", "A"}, {"one two", "three"}, 2},
    {"A : spaced\r\n", {"A "}, {"spaced"}, 1},
    {"A: v\r\n garbage\r\nB: w\r\n", {"A", "B"}, {"v", "w"}, 2},
    {"A:\t\t\t\r\n", {"A"}, {""}, 1},
    {"Content-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n", {"Content-Length", "Transfer-Encoding"}, {"5", "chunked"}, 2},
    {"", {NULL}, {NULL}, 0},
    {"\r\n", {NULL}, {NULL}, 0},
    {"\n", {NULL}, {NULL}, 0},
    {"request line only", {NULL}, {NULL}, 0},
};

static void check_field_case(const FieldCase *c) {
  size_t length = strlen(c->head);
  size_t cursor = 0;
  for (int i = 0; i < c->fields; i++) {
    HttpField field = {0};
    assert(http_next_field(c->head, length, &cursor, &field) && "another field");
    assert(field.name_len == strlen(c->names[i]) && memcmp(field.name, c->names[i], field.name_len) == 0);
    assert(field.value_len == strlen(c->values[i]) && memcmp(field.value, c->values[i], field.value_len) == 0);
    assert(cursor <= length && "nothing past the head is read");
  }
  HttpField field = {0};
  assert(!http_next_field(c->head, length, &cursor, &field) && "the section is over");
}

// --- [HTTP-SERVER-CONNECTIONS] -----------------------------------------------
// "Connection tokens are compared without regard to case, and close wins over
// keep-alive": a comma-separated list names a whole item, in any case, among
// any others, trimmed of blanks; never a part of an item.
static const struct {
  const char *value;
  const char *token;
  bool listed;
} LIST_CASES[] = {
    {"close", "close", true},
    {"Close", "close", true},
    {"CLOSE", "close", true},
    {"keep-alive", "close", false},
    {"keep-alive, close", "close", true},
    {"keep-alive, Close", "close", true},
    {" close ", "close", true},
    {"close\t,\tkeep-alive", "keep-alive", true},
    {"Upgrade", "upgrade", true},
    {"keep-alive, Upgrade", "upgrade", true},
    {"keep-alive, Upgrade", "close", false},
    {"", "close", false},
    {",", "close", false},
    {",,", "close", false},
    {"closex", "close", false},
    {"xclose", "close", false},
    {"close, close", "close", true},
    {"keep-alive,close", "close", true},
    {"closed, close", "close", true},
    {"keep-alive", "Keep-Alive", true},
};

static void check_list_cases(void) {
  for (size_t i = 0; i < sizeof LIST_CASES / sizeof LIST_CASES[0]; i++) {
    assert(http_value_lists(LIST_CASES[i].value, strlen(LIST_CASES[i].value), LIST_CASES[i].token) ==
           LIST_CASES[i].listed);
  }
}

// The same ASCII letters in any case, and only at the same length.
static const struct {
  const char *text;
  const char *expected;
  bool same;
} TEXT_CASES[] = {
    {"abc", "ABC", true}, {"ABC", "abc", true}, {"aBc", "AbC", true}, {"ab", "abc", false},
    {"abc", "abd", false}, {"", "", true}, {"", "a", false}, {"a\tb", "A\tB", true}, {"a b", "a  b", false},
};

static void check_text_cases(void) {
  for (size_t i = 0; i < sizeof TEXT_CASES / sizeof TEXT_CASES[0]; i++) {
    assert(http_text_is(TEXT_CASES[i].text, strlen(TEXT_CASES[i].text), TEXT_CASES[i].expected) ==
           TEXT_CASES[i].same);
  }
}

// The first optional whitespace left off, and the last before the end: blanks
// are spaces and tabs only.
static const char *const OWS_CASES[] = {"", "x", "  x ", "\t\t", " \tx\t ", "x y", "\r\nx"};

static void check_ows_cases(void) {
  for (size_t i = 0; i < sizeof OWS_CASES / sizeof OWS_CASES[0]; i++) {
    const char *text = OWS_CASES[i];
    const char *end = text + strlen(text);
    const char *skipped = http_skip_ows(text, end);
    const char *trimmed = http_trim_ows(text, end);
    assert(text <= skipped && skipped <= end && trimmed <= end && "pointers stay inside the text");
    assert((skipped == end || (*skipped != ' ' && *skipped != '\t')) && "the first blank left off");
    assert((trimmed == text || (trimmed[-1] != ' ' && trimmed[-1] != '\t')) && "the last blank left off");
    for (const char *p = text; p < skipped; p++) {
      assert(*p == ' ' || *p == '\t');
    }
    for (const char *p = trimmed; p < end; p++) {
      assert(*p == ' ' || *p == '\t');
    }
  }
}

// --- [HTTP-CHUNKED-DECODE] ---------------------------------------------------
// "A chunk size is one or more hex digits ... No sign, 0x prefix or leading
// whitespace is accepted": every byte is a hex digit of its value, or nothing.
static void check_every_hex_digit(void) {
  for (int byte = 0; byte < 256; byte++) {
    int expected = byte >= '0' && byte <= '9'   ? byte - '0'
                   : byte >= 'a' && byte <= 'f' ? byte - 'a' + 10
                   : byte >= 'A' && byte <= 'F' ? byte - 'A' + 10
                                                : -1;
    assert(hex_digit_value((char)byte) == expected);
  }
}

// --- [HTTP-STATUS-CLIENT] [BUILTIN-WEBSOCKET-CLIENT] -------------------------
// "it rejects a URL whose host or port cannot be parsed": the port is digits
// only, from 1 through 65535, or absent (the scheme's default); the host is
// nonempty; the path keeps its query and fragment; an unknown scheme is a host.
static const struct {
  const char *url;
  const char *host;
  int port;
  const char *path;
} URL_CASES[] = {
    {"http://example.com:80/", "example.com", 80, "/"},
    {"http://sub.domain.example.co.uk:65535/a/b/c?x=1&y=2#z", "sub.domain.example.co.uk", 65535, "/a/b/c?x=1&y=2#z"},
    {"http://example.com:1", "example.com", 1, "/"},
    {"ws://example.com:1234", "example.com", 1234, "/"},
    {"wss://example.com:65535/x", "example.com", 65535, "/x"},
    {"https://127.0.0.1:8443", "127.0.0.1", 8443, "/"},
    {"http://example.com:99999999999999999999/x", NULL, 0, NULL},
    {"http://example.com:00/x", NULL, 0, NULL},
    {"http://: /x", NULL, 0, NULL},
    {"http://example.com:/x", NULL, 0, NULL},
    {"http://host/path:8080", "host", 80, "/path:8080"},
    {"ftp://example.com/x", NULL, 0, NULL}, // no scheme: "ftp" would be the host, and its port is not one
};

static void check_url_case(const char *url, const char *host, int port, const char *path) {
  char *got_host = NULL;
  char *got_path = NULL;
  int got_port = -1;
  long live = osp_alloc_live();
  if (host == NULL) {
    assert(parse_url(url, &got_host, &got_port, &got_path) == -1 && "a URL that cannot be parsed");
    assert(osp_alloc_live() == live && "a refusal allocates nothing");
    return;
  }
  assert(parse_url(url, &got_host, &got_port, &got_path) == 0);
  assert(got_host != NULL && strcmp(got_host, host) == 0);
  assert(got_port == port);
  assert(got_path != NULL && strcmp(got_path, path) == 0);
  free(got_host);
  free(got_path);
  assert(osp_alloc_live() == live && "both copies are the caller's to free");
}

// [BUILTIN-WEBSOCKET-CLIENT] "it rejects a URL whose host or port cannot be
// parsed" (websocketConnect reads it with parse_url): a port is digits only,
// 1 through 65535, so a sign, a blank, a letter, a second colon or a value
// past an int is no port. RED: parse_url reads the port with atoi, which stops
// at the first non-digit and truncates what it read, so each of these is
// answered as a URL (ws://host:80abc/ would be dialled on port 80).
static const char *const UNPARSEABLE_PORTS[] = {
    "http://example.com:80abc/x", "http://example.com:80 /x", "http://example.com:+80/x",
    "http://example.com:4294967376/x", "http://host:1:path/x",
};

static void check_unparseable_ports_are_rejected(void) {
  char *host = NULL;
  char *path = NULL;
  int port = -1;
  for (size_t i = 0; i < sizeof UNPARSEABLE_PORTS / sizeof UNPARSEABLE_PORTS[0]; i++) {
    assert(parse_url(UNPARSEABLE_PORTS[i], &host, &port, &path) == -1 &&
           "[BUILTIN-WEBSOCKET-CLIENT] a port that cannot be parsed is no URL");
  }
}

// [MEM-REFUSED-STOP] "A refusal is never another failure": a URL whose host or
// path cannot be copied is still a URL. Each copy refused in turn, for each
// shape of URL; what was copied before is given back.
static void check_a_refused_copy_is_not_a_bad_url(void) {
  static const char *const URLS[] = {"http://h", "https://example.com:8443/a/b?q=1",
                                     "ws://127.0.0.1:1/", "wss://\xE6\x97\xA5.example/"};
  for (size_t i = 0; i < sizeof URLS / sizeof URLS[0]; i++) {
    for (int before = 0; before < 2; before++) {
      char *host = NULL;
      char *path = NULL;
      int port = -1;
      long live = osp_alloc_live();
      osp_alloc_fail_after(before);
      int parsed = parse_url(URLS[i], &host, &port, &path);
      osp_alloc_fail_off();
      assert(parsed == URL_NO_MEMORY && "[MEM-REFUSED-STOP] a refused copy is no bad URL");
      assert(host == NULL && path == NULL && "a failure hands over nothing");
      assert(osp_alloc_live() == live && "a failure keeps nothing");
    }
  }
}

// "httpKeepAlive ... answers 0, or an Error when no server has that identifier.
// A server that never asked holds nothing open": with no server registered,
// every identifier is unknown, and the exit wait has nothing to wait for.
static const int64_t UNKNOWN_SERVERS[] = {0, 1, 2, 99, 100, -1, INT64_MIN, INT64_MAX};

static void check_keep_alive_without_a_server(void) {
  for (size_t i = 0; i < sizeof UNKNOWN_SERVERS / sizeof UNKNOWN_SERVERS[0]; i++) {
    assert(http_keep_alive(UNKNOWN_SERVERS[i]) == -1 && "no server has that identifier");
  }
  struct timespec started;
  clock_gettime(CLOCK_MONOTONIC, &started);
  http_await_servers();
  struct timespec ended;
  clock_gettime(CLOCK_MONOTONIC, &ended);
  assert(ended.tv_sec - started.tv_sec < 1 && "a server that never asked holds nothing open");
}

// "A handle an HTTP server could be registered under": 1 through MAX_SERVERS - 1.
static const struct {
  int64_t id;
  bool valid;
} SERVER_IDS[] = {{0, false}, {1, true}, {99, true}, {100, false}, {-1, false}, {INT64_MIN, false}, {INT64_MAX, false}};

static void check_server_ids(void) {
  for (size_t i = 0; i < sizeof SERVER_IDS / sizeof SERVER_IDS[0]; i++) {
    assert(http_valid_server_id(SERVER_IDS[i].id) == SERVER_IDS[i].valid);
  }
}

// "get_next_id hands out strictly increasing, never-reused handles."
static void check_ids_count_by_one(void) {
  int64_t previous = get_next_id();
  for (int i = 0; i < 64; i++) {
    int64_t next = get_next_id();
    assert(next == previous + 1 && "the next handle is the previous plus one");
    previous = next;
  }
}

void run_http_shared_spec_tests(void) {
  for (size_t i = 0; i < sizeof FIELD_CASES / sizeof FIELD_CASES[0]; i++) {
    check_field_case(&FIELD_CASES[i]);
  }
  check_list_cases();
  check_text_cases();
  check_ows_cases();
  check_every_hex_digit();
  for (size_t i = 0; i < sizeof URL_CASES / sizeof URL_CASES[0]; i++) {
    check_url_case(URL_CASES[i].url, URL_CASES[i].host, URL_CASES[i].port, URL_CASES[i].path);
  }
  check_keep_alive_without_a_server();
  check_server_ids();
  check_ids_count_by_one();
  printf("  ok  http shared spec permutations\n");
  check_unparseable_ports_are_rejected(); // RED: last, so everything before is verified
  check_a_refused_copy_is_not_a_bad_url();
}

#endif // HTTP_SHARED_SPEC_TESTS_H
