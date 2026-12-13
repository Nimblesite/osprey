// Tests wait until a real request parks before creating its file or stopping
// the server. A timer could let either test miss the wait on a loaded runner.
static atomic_int fs_file_waiters;

static void fs_note_waiting_fetches(int delta) {
  atomic_fetch_add_explicit(&fs_file_waiters, delta, memory_order_relaxed);
}

int64_t osprey_file_server_waiting_fetches(void) {
  return atomic_load_explicit(&fs_file_waiters, memory_order_relaxed);
}
