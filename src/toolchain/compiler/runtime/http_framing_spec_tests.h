// Spec-driven permutations for whole-response framing [HTTP-RESPONSE-FRAMING],
// included by http_framing_tests.c (size budget): Content-Length in every
// spelling, at its overflow edge and repeated, every coding overriding the
// length, the interim statuses against the final 101, a status line of exactly
// three digits at every edge, every byte a head may and may not hold in a reason
// phrase, a field name and a field value, a coding on an HTTP/1.0 response, and
// the refusals that don't wait for the close. Reached through the scripted
// origin, one reply per row.
#ifndef OSPREY_HTTP_FRAMING_SPEC_TESTS_H
#define OSPREY_HTTP_FRAMING_SPEC_TESTS_H

static const char CODING_10[] = "http response: head: Transfer-Encoding on HTTP/1.0";

// What one reply leaves the caller with: its status and body, or the code and
// whole message of its refusal (-8 for the status line, -14 for the framing).
typedef struct {
  int64_t status;
  const char *outcome;
} Outcome;

// A whole reply, and what the spec makes of it.
typedef struct {
  const char *reply;
  Outcome outcome;
} Case;

static void expect_outcome(const char *reply, size_t len, Outcome want) {
  if (want.status >= 0) {
    expect_response_n(reply, len, want.status, want.outcome);
  } else {
    expect_failure_n(reply, len, want.status, want.outcome);
  }
}

static void check_cases(const Case *cases, size_t count) {
  for (size_t i = 0; i < count; i++) {
    expect_outcome(cases[i].reply, strlen(cases[i].reply), cases[i].outcome);
  }
}

// "A response that isn't chunked is framed by its Content-Length ... Fewer bytes
// are refused (body: truncated), and bytes past it are dropped. A value that
// isn't digits, or lines that disagree, are refused (body: invalid
// Content-Length)": the value trimmed of its blanks, however padded with zeros,
// up to SIZE_MAX; one past it, any byte that isn't a digit, or nothing at all
// is refused. Lines that agree by value frame the body, whoever spells them;
// lines that disagree are refused wherever they fall. A control byte is the
// head's fault before it is the length's. Each value is the Content-Length line
// or lines of a reply whose body is "hello".
static const struct {
  const char *value;
  Outcome outcome;
} LENGTH_VALUES[] = {
    {"5", {200, "hello"}},        {" 5", {200, "hello"}},           {"5 ", {200, "hello"}},
    {"\t5\t", {200, "hello"}},    {"0005", {200, "hello"}},         {"00000000000000000005", {200, "hello"}},
    {"0000000000000000000000000000000000000005", {200, "hello"}},
    {"2", {200, "he"}},           {"1", {200, "h"}},                {"0", {200, ""}},
    {"18446744073709551614", {-14, BODY_CUT}}, {"18446744073709551615", {-14, BODY_CUT}},
    {"18446744073709551616", {-14, LENGTH_BAD}}, {"18446744073709551620", {-14, LENGTH_BAD}},
    {"0000000000000000000000000000000018446744073709551616", {-14, LENGTH_BAD}},
    {"5\v", {-14, HEAD_BAD}},      {"5\f", {-14, HEAD_BAD}},
    {"", {-14, LENGTH_BAD}},       {" ", {-14, LENGTH_BAD}},         {"\t", {-14, LENGTH_BAD}},
    {"05 5", {-14, LENGTH_BAD}},   {"5,", {-14, LENGTH_BAD}},        {"5;x", {-14, LENGTH_BAD}},
    {"5\r\nContent-Length: 5", {200, "hello"}},
    {"0005\r\nContent-Length: 5", {200, "hello"}},
    {"5\r\nX: y\r\ncontent-length: 0005", {200, "hello"}},
    {"5\r\nX-Content-Length: 2\r\nContent-Lengths: 2", {200, "hello"}},
    {"5\r\nContent-Length: 2", {-14, LENGTH_BAD}},
    {"2\r\nX: y\r\nContent-Length: 5", {-14, LENGTH_BAD}},
    {"5\r\nContent-Length: 5\r\nContent-Length: 2", {-14, LENGTH_BAD}},
    {"5\r\nContent-Length: 5\r\nCONTENT-LENGTH: 4", {-14, LENGTH_BAD}},
    {"5\r\nContent-Length: x", {-14, LENGTH_BAD}},
};

static void check_length_spellings(void) {
  char reply[160];
  for (size_t i = 0; i < sizeof LENGTH_VALUES / sizeof LENGTH_VALUES[0]; i++) {
    int len = snprintf(reply, sizeof reply, "HTTP/1.1 200 OK\r\nContent-Length: %s\r\n\r\nhello",
                       LENGTH_VALUES[i].value);
    assert(len > 0 && (size_t)len < sizeof reply);
    expect_outcome(reply, (size_t)len, LENGTH_VALUES[i].outcome);
  }
}

// "Any Transfer-Encoding coding overrides Content-Length (RFC 9112 6.3), which
// is then ignored": whatever the coding, in any letter case, on any of the
// repeated lines, or last after empty list elements, a length of 2 is ignored
// and the body of five ends at the close. A value naming no coding leaves the
// length to stand.
static const struct {
  const char *coding;
  Outcome outcome;
} CODING_OVER_LENGTH[] = {
    {"gzip", {200, "hello"}},    {"deflate", {200, "hello"}},  {"br", {200, "hello"}},
    {"compress", {200, "hello"}}, {"identity", {200, "hello"}}, {"x-gzip", {200, "hello"}},
    {"GZip", {200, "hello"}},    {"gzip, deflate", {200, "hello"}},
    {" gzip\t", {200, "hello"}}, {"gzip,", {200, "hello"}},    {",gzip,", {200, "hello"}},
    {"chunkedx", {200, "hello"}}, {"x-chunked", {200, "hello"}},
    {"chunked\r\nTransfer-Encoding: gzip", {200, "hello"}},
    {"gzip\r\nTransfer-Encoding: ,", {200, "hello"}},
    {"gzip\r\nX: y\r\nTRANSFER-ENCODING: deflate,", {200, "hello"}},
    {",", {200, "he"}},          {" ", {200, "he"}},            {"\t", {200, "he"}},
    {", ,", {200, "he"}},
};

static void check_coding_over_length(void) {
  char reply[160];
  for (size_t i = 0; i < sizeof CODING_OVER_LENGTH / sizeof CODING_OVER_LENGTH[0]; i++) {
    int len = snprintf(reply, sizeof reply,
                       "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: %s\r\n\r\nhello",
                       CODING_OVER_LENGTH[i].coding);
    assert(len > 0 && (size_t)len < sizeof reply);
    expect_outcome(reply, (size_t)len, CODING_OVER_LENGTH[i].outcome);
  }
}

// "Interim 1xx responses are skipped, so the status, headers and framing are the
// final response's. 101 is final ... An interim head is held to the same rules as
// a final one, so a malformed one can't move the end of the head into the body":
// every interim status, bare or with headers and in a run, gives way to the final
// one; 101 ends at its blank line; interims alone leave what follows, or nothing,
// as the final status line; a head that never ends is not skipped.
static const Case INTERIM[] = {
    {"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", {200, "ok"}},
    {"HTTP/1.1 102 Processing\r\nX: y\r\n\r\nHTTP/1.1 201 Created\r\n\r\nok", {201, "ok"}},
    {"HTTP/1.1 103 Early Hints\r\nLink: </s>\r\n\r\nHTTP/1.1 404 x\r\nContent-Length: 1\r\n\r\nn", {404, "n"}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 100 b\r\n\r\nHTTP/1.1 103 c\r\n\r\nHTTP/1.1 500 d\r\n\r\nok", {500, "ok"}},
    {"HTTP/1.1 199 x\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {200, "ok"}},
    {"HTTP/1.1 100 \r\n\r\nHTTP/1.1 204 No Content\r\nContent-Length: 5\r\n\r\nbody", {204, ""}},
    {"HTTP/1.1 100 a\r\nContent-Length: 1\r\n\r\nHTTP/1.1 200 OK\r\n\r\n7FFFFFFF", {200, "7FFFFFFF"}},
    {"HTTP/1.1 101 Switching Protocols\r\nUpgrade: h2c\r\n\r\nraw", {101, ""}},
    {"HTTP/1.1 101 Switching Protocols\r\nContent-Length: 9\r\n\r\nraw", {101, ""}},
    {"HTTP/1.1 101\r\n\r\nraw", {101, ""}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 101 b\r\n\r\nraw", {101, ""}},
    {"HTTP/1.1 199 x\r\n\r\nHTTP/1.1 101 y\r\nContent-Length: 1\r\n\r\nHTTP/1.1 200 OK\r\n\r\nno", {101, ""}},
    {"HTTP/1.1 100 Continue\r\n\r\n", {-8, NOT_HTTP}},
    {"HTTP/1.1 100 Continue\r\n\r\nb", {-8, NOT_HTTP}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 199 b\r\n\r\n", {-8, NOT_HTTP}},
    {"HTTP/1.1 100 Continue\r\nX: y", {-14, HEAD_CUT}},
    {"HTTP/1.1 100 Continue\r\nX: y\r\n\r", {-14, HEAD_CUT}},
    // The same rules as a final head: each would otherwise end the head later.
    {"HTTP/1.1 100 X\r\nX : a\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX\t: a\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\n: a\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX: a\x01\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX: a\rb\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX: a\nb\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX: y\r\n\rHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\x01\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {-14, HEAD_BAD}},
    {"HTTP/1.1 100 X\r\nX: a\tb \xc3\xa9\r\n\r\nHTTP/1.1 200 OK\r\n\r\nok", {200, "ok"}},
};

// "the status, headers and framing are the final response's": nothing of a
// skipped head is left for the caller to read, in any letter case.
static void check_interim_headers_are_not_kept(void) {
  static const char reply[] = "HTTP/1.1 103 Early Hints\r\nLink: </s>\r\nContent-Length: 99\r\n\r\n"
                              "HTTP/1.1 200 OK\r\nX: y\r\n\r\nok";
  long live = test_alloc_live();
  osp_io_error_clear();
  int64_t handle = origin_exchange(reply, sizeof reply - 1);
  assert(handle >= 1 && http_response_status(handle) == 200);
  assert(osp_io_error() == NULL);
  assert(http_response_header(handle, (char *)(uintptr_t) "Link") == NULL);
  assert(strcmp(osp_io_error(), "httpResponseHeader: Link: the response has no such header") == 0);
  assert(http_response_header(handle, (char *)(uintptr_t) "content-length") == NULL);
  http_test_expect_text(http_response_header(handle, (char *)(uintptr_t) "x"), "y");
  assert(http_response_free(handle) == 0);
  assert(http_response_header(handle, (char *)(uintptr_t) "x") == NULL);
  assert(strcmp(osp_io_error(), "httpResponseHeader: handle: no response with that handle") == 0);
  assert(test_alloc_live() == live);
}

// "The status-only builtins report the final status too": each builtin over a run
// of interims, over a 101, and over what follows one when nothing does. The head's
// rules bind httpGetResponse and httpPostResponse; these answer the status alone.
static void check_status_only_interim(void) {
  static const struct {
    const char *reply;
    int64_t status;
  } runs[] = {
      {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 201 b\r\n\r\n", 201},
      {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 103 b\r\nLink: </s>\r\n\r\nHTTP/1.1 404 c\r\nContent-Length: 3\r\n\r\nno!", 404},
      {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 101 b\r\n\r\nraw", 101},
      {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 204 b\r\nContent-Length: 5\r\n\r\nbody", 204},
      {"HTTP/1.1 199 a\r\n\r\nHTTP/1.0 500 b\r\n\r\n", 500},
      {"HTTP/1.1 100 a\r\n\r\n", -8},
      {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 2x0 b\r\n\r\n", -8},
      {"HTTP/1.1 100 a\r\n\r\nb", -8},
  };
  for (size_t i = 0; i < sizeof runs / sizeof runs[0]; i++) {
    ScriptedOrigin origin;
    origin_start(&origin, runs[i].reply);
    int64_t got = i % 2 == 0 ? http_get(shared_origin_client, (char *)(uintptr_t) "/s", (char *)(uintptr_t) "")
                             : http_post(shared_origin_client, (char *)(uintptr_t) "/s",
                                         (char *)(uintptr_t) "", (char *)(uintptr_t) "");
    origin_stop(&origin);
    if (got != runs[i].status) {
      fprintf(stderr, "status-only row %zu: got %lld wanting %lld\n", i, (long long)got,
              (long long)runs[i].status);
    }
    assert(got == runs[i].status);
    osp_io_error_clear();
  }
}

// "A status is exactly three digits, the first not zero, followed by a space, CR
// or the end of the bytes. Anything else, or any other protocol than HTTP/1.0 or
// HTTP/1.1, is refused: status line: not HTTP/1.x": every edge and each break of
// the rule. `rest` is what follows the status line: a reply that goes on ends in
// a body of "b"; one that ends at a bare CR or at the end of the bytes keeps its
// status and its head is truncated. An interim status is never the answer: what
// follows its head is the final status line, whether "b" or a whole response.
#define AFTER_STATUS "\r\nContent-Length: 1\r\n\r\nb"

static const struct {
  const char *status_line;
  const char *rest;
  Outcome outcome;
} STATUS_LINES[] = {
    // Three digits and a space: each kind of status, and the last of each.
    {"HTTP/1.1 101 x", AFTER_STATUS, {101, ""}},
    {"HTTP/1.1 200 x", AFTER_STATUS, {200, "b"}},
    {"HTTP/1.1 226 x", AFTER_STATUS, {226, "b"}},
    {"HTTP/1.1 299 x", AFTER_STATUS, {299, "b"}},
    {"HTTP/1.1 500 x", AFTER_STATUS, {500, "b"}},
    {"HTTP/1.1 599 x", AFTER_STATUS, {599, "b"}},
    {"HTTP/1.1 999 x", AFTER_STATUS, {999, "b"}},
    {"HTTP/1.0 200 x", AFTER_STATUS, {200, "b"}},
    {"HTTP/1.0 999 x", AFTER_STATUS, {999, "b"}},
    {"HTTP/1.1 200 ", AFTER_STATUS, {200, "b"}},
    // A CR ends the status as well, and its head goes on.
    {"HTTP/1.1 200", AFTER_STATUS, {200, "b"}},
    {"HTTP/1.1 999", AFTER_STATUS, {999, "b"}},
    {"HTTP/1.0 200", AFTER_STATUS, {200, "b"}},
    // The end of the bytes ends it too: the status stands and the head is cut.
    {"HTTP/1.1 200", "", {-14, HEAD_CUT}},
    {"HTTP/1.1 200 ", "", {-14, HEAD_CUT}},
    {"HTTP/1.1 200\r", "", {-14, HEAD_CUT}},
    {"HTTP/1.1 100 x", "", {-14, HEAD_CUT}},
    {"HTTP/1.1 101 x\r\n", "", {-14, HEAD_CUT}},
    // An interim status is skipped, so the final status line is what follows.
    {"HTTP/1.1 100 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 102 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 103 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 199 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.0 100 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 100 x", "\r\n\r\nHTTP/1.1 201 Created" AFTER_STATUS, {201, "b"}},
    {"HTTP/1.1 199 x", "\r\n\r\nHTTP/1.0 404 x" AFTER_STATUS, {404, "b"}},
    {"HTTP/1.1 100 x", "\r\n\r\nHTTP/1.1 101 y" AFTER_STATUS, {101, ""}},
    // Each break of the rule.
    {"HTTP/1.1 000 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 099 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 1 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 99 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 1999 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 2000 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 99999999999999999999 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 200\t", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 200\n", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 x00 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 2x0 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1 20 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1  200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.10 200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.  200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.2 200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/11 200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/2 200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"http/1.1 200 x", AFTER_STATUS, {-8, NOT_HTTP}},
    {"HTTP/1.1", "", {-8, NOT_HTTP}},
    {"HTTP/1.1 ", "", {-8, NOT_HTTP}},
};

static void check_status_line_edges(void) {
  char reply[160];
  for (size_t i = 0; i < sizeof STATUS_LINES / sizeof STATUS_LINES[0]; i++) {
    int len = snprintf(reply, sizeof reply, "%s%s", STATUS_LINES[i].status_line, STATUS_LINES[i].rest);
    assert(len > 0 && (size_t)len < sizeof reply);
    expect_outcome(reply, (size_t)len, STATUS_LINES[i].outcome);
  }
}

// "A head that could hide framing from the client's header scan is refused: head:
// malformed. That is a control byte other than a tab ...": every byte value in a
// reason phrase, at the end of a field name and inside a field value. Each C0
// control and DEL is malformed, NUL is named as such, a tab is allowed in a phrase
// and a value but not before the colon, and a space only in a phrase and a value.
static void check_head_bytes(void) {
  static const char *const before[] = {"HTTP/1.1 200 O", "HTTP/1.1 200 OK\r\nX",
                                       "HTTP/1.1 200 OK\r\nX: a"};
  static const char *const after[] = {"k\r\nX: v\r\nContent-Length: 1\r\n\r\nb",
                                      ": v\r\nContent-Length: 1\r\n\r\nb",
                                      "b\r\nContent-Length: 1\r\n\r\nb"};
  for (int byte = 0; byte < 256; byte++) {
    Outcome want = byte == 0 ? (Outcome){-14, HEAD_NUL}
                 : byte == '\t' || (byte >= 0x20 && byte != 0x7f) ? (Outcome){200, "b"}
                                                                    : (Outcome){-14, HEAD_BAD};
    for (int at = 0; at < 3; at++) {
      char reply[96];
      int len = snprintf(reply, sizeof reply, "%s", before[at]);
      size_t rest = strlen(after[at]);
      reply[len] = (char)byte;
      memcpy(reply + len + 1, after[at], rest + 1);
      // Before the colon a tab is as bad as a space; nothing else changes.
      bool in_name = at == 1 && byte > 0 && (byte <= 0x20 || byte == 0x7f);
      expect_outcome(reply, (size_t)len + 1 + rest, in_name ? (Outcome){-14, HEAD_BAD} : want);
    }
  }
}

// "Transfer-Encoding naming a coding on an HTTP/1.0 response is faulty framing
// (RFC 9112 6.1), even with a Content-Length and on a status with no body: head:
// Transfer-Encoding on HTTP/1.0. An interim response's head isn't held to this,
// as it has no body to frame": every coding, in any letter case, on any line,
// with a length and without, and on 101, 204 and 304; a value naming no coding
// and a header that only mentions one leave the length to stand.
static const Case CODING_ON_10[] = {
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: gzip\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: gzip, chunked\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: identity\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nTransfer-Encoding: deflate\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\ntransfer-encoding: CHUNKED\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nTransfer-Encoding: gzip\r\nTransfer-Encoding: ,\r\n\r\nhello", {-14, CODING_10}},
    {"HTTP/1.0 204 No Content\r\nTransfer-Encoding: gzip\r\n\r\n", {-14, CODING_10}},
    {"HTTP/1.0 304 Not Modified\r\nContent-Length: 5\r\nTransfer-Encoding: identity\r\n\r\n", {-14, CODING_10}},
    {"HTTP/1.0 101 Switching Protocols\r\nTransfer-Encoding: chunked\r\n\r\n", {-14, CODING_10}},
    {"HTTP/1.0 100 Continue\r\n\r\nHTTP/1.0 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nok", {-14, CODING_10}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: ,\r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: \r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding:\r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: \t\r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: , ,\r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: ,\r\nTransfer-Encoding: ,\r\n\r\nhello", {200, "he"}},
    {"HTTP/1.0 200 OK\r\nContent-Length: 2\r\nX-Transfer-Encoding: gzip\r\n\r\nhello", {200, "he"}},
    // An interim head isn't held to this: it has no body to frame.
    {"HTTP/1.0 100 Continue\r\nTransfer-Encoding: chunked\r\n\r\nHTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok", {200, "ok"}},
    {"HTTP/1.0 100 Continue\r\nTransfer-Encoding: chunked\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", {200, "ok"}},
    {"HTTP/1.1 100 Continue\r\nTransfer-Encoding: chunked\r\n\r\nHTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok", {200, "ok"}},
    {"HTTP/1.0 100 Continue\r\nTransfer-Encoding: chunked\r\n\r\nHTTP/1.0 101 Upgrade\r\nTransfer-Encoding: chunked\r\n\r\nraw", {-14, CODING_10}},
};

// "The client also stops as soon as the framing is one it will refuse. Only a
// body that ends with the close waits for one": with the peer holding the socket
// open, each is answered long before the timeout. A head or a framing that is
// already refused, a framing that is complete with bytes past it, and a skipped
// interim before either. Each must come in under WAIT_LIMIT_MS; a client that
// waited for the close would take the timeout, twice that.
static const int64_t WAIT_LIMIT_MS = 1000;
static const Case NO_WAIT[] = {
    {"HTTP/1.1 1 x\r\n\r\n", {-8, NOT_HTTP}},
    {"HTTP/1.1 100 x\r\n\r\nHTTP/1.1 2x0\r\n\r\n", {-8, NOT_HTTP}},
    {"HTTP/1.0 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n", {-14, CODING_10}},
    {"HTTP/1.0 204 No Content\r\nTransfer-Encoding: gzip\r\n\r\n", {-14, CODING_10}},
    {"HTTP/1.1 200 OK\r\nX: a\rb\r\n\r\n", {-14, HEAD_BAD}},
    {"HTTP/1.1 200 OK\r\nX: a\x01\r\n\r\n", {-14, HEAD_BAD}},
    {"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551616\r\n\r\n", {-14, LENGTH_BAD}},
    {"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 2\r\n\r\n", {-14, LENGTH_BAD}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 200 OK\r\nX: a\rb\r\n\r\n", {-14, HEAD_BAD}},
    {"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok\x01\x7f", {200, "ok"}},
    {"HTTP/1.1 101 Switching Protocols\r\n\r\n\x01raw", {101, ""}},
    {"HTTP/1.1 204 No Content\r\n\r\n\x01", {204, ""}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 304 Not Modified\r\n\r\n", {304, ""}},
    {"HTTP/1.1 100 a\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", {200, "ok"}},
};
static const char NO_WAIT_NUL[] = "HTTP/1.1 200 OK\r\nX\x00: a\r\n\r\n";

static void expect_at_once(const char *reply, size_t len, Outcome want) {
  uint64_t started = osp_monotonic_ms();
  expect_outcome(reply, len, want);
  uint64_t elapsed = osp_monotonic_ms() - started;
  if (elapsed >= (uint64_t)WAIT_LIMIT_MS) {
    fprintf(stderr, "waited %llu ms for the close: %.*s\n", (unsigned long long)elapsed, (int)len, reply);
  }
  assert(elapsed < (uint64_t)WAIT_LIMIT_MS);
}

static void check_stops_at_a_refusal(void) {
  int64_t patient = shared_origin_client;
  shared_origin_client = http_create_client(TEST_URL("http", ORIGIN_PORT), 2 * WAIT_LIMIT_MS);
  assert(shared_origin_client > 0);
  origin_holds_connections = true;
  for (size_t i = 0; i < sizeof NO_WAIT / sizeof NO_WAIT[0]; i++) {
    expect_at_once(NO_WAIT[i].reply, strlen(NO_WAIT[i].reply), NO_WAIT[i].outcome);
  }
  expect_at_once(NO_WAIT_NUL, sizeof NO_WAIT_NUL - 1, (Outcome){-14, HEAD_NUL});
  origin_holds_connections = false;
  http_close_client(shared_origin_client);
  shared_origin_client = patient;
}

void run_http_framing_spec_tests(void) {
  check_length_spellings();
  check_coding_over_length();
  check_cases(INTERIM, sizeof INTERIM / sizeof INTERIM[0]);
  check_interim_headers_are_not_kept();
  check_status_only_interim();
  check_status_line_edges();
  check_head_bytes();
  check_cases(CODING_ON_10, sizeof CODING_ON_10 / sizeof CODING_ON_10[0]);
  check_stops_at_a_refusal();
  printf("  ok  framing spec permutations\n");
}

#endif // OSPREY_HTTP_FRAMING_SPEC_TESTS_H
