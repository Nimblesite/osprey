// A malloc that answers NULL from call number FAIL_AT onwards [MEM-REFUSED-STOP].
// Preloaded into a compiled Osprey program by oom-sweep.test.sh.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>

static size_t g_calls, g_fail_at;
static void *(*g_real)(size_t);

void *malloc(size_t size) {
  if (!g_real) {
    g_real = dlsym(RTLD_NEXT, "malloc");
    const char *at = getenv("FAIL_AT");
    g_fail_at = at ? strtoull(at, NULL, 10) : 0;
  }
  return g_fail_at && ++g_calls > g_fail_at ? NULL : g_real(size);
}
