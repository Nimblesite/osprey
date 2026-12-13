// Vanilla-C tests for runtime/python_bridge.c across GC, ARC and ownership
// ([PYTHON-CALL], [PYTHON-OBJECT], [FAILURE-EXPLICIT]).
// Exercises missing host, NULL callback replies, injected allocator refusal,
// recovery, buffer isolation across consecutive calls, and 0-live release.
#include "memory_hooks.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int g_refuse_alloc;
static void *bridge_test_alloc(int64_t size, int64_t meta) {
  return g_refuse_alloc ? NULL : osp_alloc_tagged(size, meta);
}

#define osp_alloc_tagged bridge_test_alloc
#include "python_bridge.c"
#undef osp_alloc_tagged

#ifdef PYTHON_BRIDGE_COUNTED
size_t osp_arc_live_objects(void);
#endif

static long g_checks;
#define CHECK(c) do { g_checks++; assert(c); } while (0)

static char g_reply_buf[128];
static int g_return_null;
static int g_call_hits;
static int g_obj_hits;

static const char *mock_call(const char *m, const char *n, const char *a) {
  g_call_hits++;
  if (g_return_null) return NULL;
  (void)snprintf(g_reply_buf, sizeof g_reply_buf,
                 "{\"ok\":\"call:%s.%s:%s#%d\"}", m, n, a, g_call_hits);
  return g_reply_buf;
}

static const char *mock_object(const char *op, int64_t id, const char *n,
                               const char *a) {
  g_obj_hits++;
  if (g_return_null) return NULL;
  (void)snprintf(g_reply_buf, sizeof g_reply_buf,
                 "{\"ok\":\"obj:%s:%lld:%s:%s#%d\"}", op, (long long)id, n, a,
                 g_obj_hits);
  return g_reply_buf;
}

static size_t live_now(void) {
#ifdef PYTHON_BRIDGE_COUNTED
  return osp_arc_live_objects();
#else
  return 0;
#endif
}

static void check_static_error(const char *got, const char *expected,
                               size_t base) {
  CHECK(strcmp(got, expected) == 0);
  CHECK(osp_mem_string_length(got) == -1);
  CHECK(live_now() == base);
  osp_release((void *)(uintptr_t)got);
  CHECK(live_now() == base);
}

static void t_missing_host_returns_static_envelope(void) {
  size_t base = live_now();
  osprey_python_install(NULL, NULL);
  g_refuse_alloc = 1;
  check_static_error(osprey_python_call("math", "sqrt", "[9]"), missing_host,
                     base);
  check_static_error(osprey_python_object("import", 0, "math", "{}"),
                     missing_host, base);
  g_refuse_alloc = 0;
}

static void t_null_reply_returns_static_envelope(void) {
  size_t base = live_now();
  osprey_python_install(mock_call, mock_object);
  g_return_null = 1;
  check_static_error(osprey_python_call("m", "f", "[]"), null_reply, base);
  check_static_error(osprey_python_object("call", 7, "g", "{}"), null_reply,
                     base);
  g_return_null = 0;
}

static void t_normal_calls_isolate_temporary_host_buffer(void) {
  size_t base = live_now();
  osprey_python_install(mock_call, mock_object);
  const char *r1 = osprey_python_call("math", "sqrt", "[9]");
  const char *r2 = osprey_python_call("math", "sqrt", "[16]");
  const char *r3 = osprey_python_object("call", 42, "step", "{\"args\":[]}");
  CHECK(r1 != g_reply_buf && r2 != g_reply_buf && r3 != g_reply_buf);
  CHECK(r1 != r2 && r2 != r3 && r1 != r3);
  CHECK(strcmp(r1, "{\"ok\":\"call:math.sqrt:[9]#2\"}") == 0);
  CHECK(strcmp(r2, "{\"ok\":\"call:math.sqrt:[16]#3\"}") == 0);
  CHECK(strcmp(r3, "{\"ok\":\"obj:call:42:step:{\"args\":[]}#2\"}") == 0);
  CHECK(osp_mem_string_length(r1) == (int64_t)strlen(r1));
  CHECK(osp_mem_string_length(r2) == (int64_t)strlen(r2));
  CHECK(osp_mem_string_length(r3) == (int64_t)strlen(r3));
#ifdef PYTHON_BRIDGE_COUNTED
  CHECK(live_now() == base + 3);
#endif
  osp_release((void *)(uintptr_t)r1);
  osp_release((void *)(uintptr_t)r2);
  osp_release((void *)(uintptr_t)r3);
  CHECK(live_now() == base);
}

static void t_injected_refusal_and_recovery(void) {
  size_t base = live_now();
  osprey_python_install(mock_call, mock_object);
  g_refuse_alloc = 1;
  check_static_error(osprey_python_call("os", "getcwd", "[]"), alloc_failed,
                     base);
  check_static_error(osprey_python_object("value", 9, "", "{}"), alloc_failed,
                     base);
  g_refuse_alloc = 0;
  const char *ok_call = osprey_python_call("os", "getcwd", "[]");
  const char *ok_obj = osprey_python_object("value", 9, "", "{}");
  CHECK(strstr(ok_call, "\"ok\":\"call:os.getcwd:[]#") != NULL);
  CHECK(strstr(ok_obj, "\"ok\":\"obj:value:9::{}#") != NULL);
  CHECK(osp_mem_string_length(ok_call) == (int64_t)strlen(ok_call));
  CHECK(osp_mem_string_length(ok_obj) == (int64_t)strlen(ok_obj));
#ifdef PYTHON_BRIDGE_COUNTED
  CHECK(live_now() == base + 2);
#endif
  osp_release((void *)(uintptr_t)ok_call);
  osp_release((void *)(uintptr_t)ok_obj);
  CHECK(live_now() == base);
}

static void set_env_var(const char *name, const char *value) {
#ifdef _WIN32
  CHECK(_putenv_s(name, value) == 0);
#else
  CHECK(setenv(name, value, 1) == 0);
#endif
}

int main(void) {
  set_env_var("OSPREY_ARC_DEBUG", "1");
  set_env_var("OSPREY_OWNERSHIP_DEBUG", "1");
  set_env_var("OSPREY_SCRIBBLE_FREES", "1");
  osp_mem_boot();
  t_missing_host_returns_static_envelope();
  t_null_reply_returns_static_envelope();
  t_normal_calls_isolate_temporary_host_buffer();
  t_injected_refusal_and_recovery();
  printf("[ok] python_bridge: %ld assertions\n", g_checks);
  return 0;
}
