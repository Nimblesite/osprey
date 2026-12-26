// The deadline of a reply [HTTP-SERVER], over random peers: writes that stop
// short, sockets that are full, interrupts and polls that oversleep. Included
// only by http_server_send_tests.c, whose mock_send refuses a late write.
#ifndef OSPREY_HTTP_SERVER_DEADLINE_TESTS_H
#define OSPREY_HTTP_SERVER_DEADLINE_TESTS_H

#define DEADLINE_REPLIES 20000
#define DEADLINE_SENDS 24

static unsigned deadline_seed = 7;
static unsigned draw(unsigned below) { return (unsigned)rand_r(&deadline_seed) % below; }

static SendAction random_send(void) {
  static const int errors[] = {EAGAIN, EAGAIN, EINTR, EPIPE};
  if (draw(8) < 5) return (SendAction){1 + (ssize_t)draw(120), 0};
  return (SendAction){-1, errors[draw(4)]};
}

// Time passes in every send and every poll, whatever they answer. One reply in
// two has a clock that starts near a round number, one in two near the limit.
static void random_peer(SendAction *script, size_t count) {
  for (size_t i = 0; i < count; i++) script[i] = random_send();
  reset_script(script, count);
  write_clock = 1 + draw(2) * draw(1u << 20);
  for (size_t i = 0; i < sizeof(poll_delays) / sizeof(poll_delays[0]); i++) {
    poll_delays[i] = (int)(draw(3) * draw(HTTP_WRITE_TIMEOUT_MS / 2));
  }
  send_delay = draw(4) * draw(HTTP_WRITE_TIMEOUT_MS / 2);
}

// Each poll may only wait for what the first moment of the reply left over, so
// writing the rest never moves the deadline; mock_send checks each write.
static bool random_reply(const char *body, size_t body_bytes) {
  static SendAction script[DEADLINE_SENDS];
  random_peer(script, DEADLINE_SENDS);
  uint64_t started = write_clock;
  send_deadline = started + HTTP_WRITE_TIMEOUT_MS;
  bool sent = http_send_response(MOCK_CLIENT_SOCKET, 200, "", body, body_bytes, draw(2) == 0);
  send_deadline = UINT64_MAX;
  uint64_t slept = started;
  for (int i = 0; i < poll_calls; i++) {
    assert((uint64_t)poll_budgets[i] <= started + HTTP_WRITE_TIMEOUT_MS - slept);
    slept += (uint64_t)poll_delays[i];
  }
  // A reply counts as sent only when all of it went out.
  const char *end = captured_length > 0 ? strstr(captured, "\r\n\r\n") : NULL;
  size_t head = end != NULL ? (size_t)(end + 4 - captured) : 0;
  assert(!sent || (head > 0 && captured_length == head + body_bytes));
  assert(captured_length <= head + body_bytes || head == 0);
  return sent;
}

static void test_no_write_starts_after_the_deadline(void) {
  static char body[400];
  memset(body, 'b', sizeof body);
  int sent = 0, late = 0;
  for (int i = 0; i < DEADLINE_REPLIES; i++) {
    bool whole = random_reply(body, draw(sizeof body));
    sent += whole;
    late += !whole && write_clock >= last_send_clock && script_remaining > 0;
  }
  assert(sent > DEADLINE_REPLIES / 20 && late > DEADLINE_REPLIES / 20);
}

#endif
