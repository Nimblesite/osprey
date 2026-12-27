// Windows runtime suite executed in CI (`make _test_windows_runtime CC=gcc`):
// exercises every shell-free path/host builtin (#519), `runArgv` with Win32
// CommandLineToArgvW quoting (#519), and OpenSSL loading the Windows system
// ROOT certificate store without MSYS2 CA files (#492).
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#endif
#include <assert.h>
#include <openssl/ssl.h>
#include <openssl/x509.h>
#include <stdio.h>
#include <stdlib.h>

#include "http_client_internal.h"
#define CHECK(c) assert(c)
#include "file_paths_tests.h"
#include "process_capture_tests.h"
#include "win_spawn_failure_tests.h"
#include "socket_platform.h"

#ifdef _WIN32
// [#492] Loads the Windows ROOT store into a bare SSL_CTX (no default verify
// paths) when SSL_CERT_FILE/SSL_CERT_DIR are unset, and stays out of the way
// when SSL_CERT_FILE is explicitly pinned.
static void pt_check_win_roots(const char *cert_file, int expect_loaded) {
  pt_env_set("SSL_CERT_FILE", cert_file);
  SSL_CTX *ctx = SSL_CTX_new(TLS_client_method());
  assert(ctx != NULL);
  assert(sk_X509_OBJECT_num(X509_STORE_get0_objects(SSL_CTX_get_cert_store(ctx))) == 0);
  assert(osp_tls_load_windows_roots(ctx) == 1);
  int count = sk_X509_OBJECT_num(X509_STORE_get0_objects(SSL_CTX_get_cert_store(ctx)));
  assert(expect_loaded ? count > 0 : count == 0);
  SSL_CTX_free(ctx);
}

static void t_windows_tls_roots(void) {
  char *saved_file = pt_env_dup("SSL_CERT_FILE");
  char *saved_dir = pt_env_dup("SSL_CERT_DIR");
  pt_env_set("SSL_CERT_DIR", NULL);
  pt_check_win_roots(NULL, 1);
  pt_check_win_roots("C:\\nonexistent_osprey_ca.pem", 0);
  pt_env_restore("SSL_CERT_FILE", saved_file);
  pt_env_restore("SSL_CERT_DIR", saved_dir);
}

typedef struct {
  const char *root;
  int64_t status;
} WinDeepRemoveJob;

static DWORD WINAPI win_deep_remove_thread(LPVOID arg) {
  WinDeepRemoveJob *job = (WinDeepRemoveJob *)arg;
  osp_io_error_clear();
  job->status = osprey_remove_tree(job->root);
  return 0;
}

// Creates a 50-level nested tree ending in a read-only file.
static void win_make_deep_tree(char *root, size_t root_cap) {
  char *tmp = osprey_temp_dir();
  assert(tmp != NULL);
  snprintf(root, root_cap, "%s\\osp_win_deep_%lu", tmp, (unsigned long)GetCurrentProcessId());
  osp_release(tmp);
  (void)osprey_remove_tree(root);
  assert(CreateDirectoryA(root, NULL));
  char path[260];
  size_t len = (size_t)snprintf(path, sizeof path, "%s", root);
  for (int depth = 0; depth < 50; depth++) {
    len += (size_t)snprintf(path + len, sizeof path - len, "\\d");
    assert(CreateDirectoryA(path, NULL));
  }
  snprintf(path + len, sizeof path - len, "\\f");
  pt_write(path, "deep");
  assert(SetFileAttributesA(path, FILE_ATTRIBUTE_READONLY));
}

// [BUILTIN-FILE-REMOVE-TREE] Removing a 50-level nested tree on a 64 KiB
// Win32 thread stack must succeed without overflowing the stack or leaking
// FindFirstFile handles.
static void t_windows_remove_tree_small_stack(void) {
  char root[128];
  win_make_deep_tree(root, sizeof root);
  DWORD handles_before = 0, handles_after = 0;
  assert(GetProcessHandleCount(GetCurrentProcess(), &handles_before));
  WinDeepRemoveJob job = {root, -1};
  HANDLE thread = CreateThread(NULL, 64 * 1024, win_deep_remove_thread, &job,
                               STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
  assert(thread != NULL);
  assert(WaitForSingleObject(thread, 10000) == WAIT_OBJECT_0);
  CloseHandle(thread);
  assert(GetProcessHandleCount(GetCurrentProcess(), &handles_after));
  assert(job.status == 0 && handles_after <= handles_before);
  char *kind = osprey_path_kind(root);
  assert(kind != NULL && strcmp(kind, "missing") == 0);
  osp_release(kind);
}

size_t osp_win_heap_limit(void);

// [MEM-HEAP-CEILING] Windows defaults to half physical memory rather than
// SIZE_MAX (unbounded), refusing single requests larger than the ceiling.
static void t_windows_heap_ceiling(void) {
  void *probe = osp_alloc_tagged(16, OSP_MEM_RAW);
  assert(probe != NULL);
  osp_release(probe);
  if (getenv("OSPREY_HEAP_MAX_MB") != NULL) {
    return;
  }
  MEMORYSTATUSEX mem;
  mem.dwLength = sizeof mem;
  assert(GlobalMemoryStatusEx(&mem) && mem.ullTotalPhys > 0);
  size_t expected = (size_t)(mem.ullTotalPhys / 2);
  size_t limit = osp_win_heap_limit();
  assert(limit == expected && limit < SIZE_MAX);
  assert(osp_try_alloc_tagged((int64_t)(limit + 4096), OSP_MEM_RAW) == NULL);
}

static int win_bind_loopback(int port, int use_listener_opt) {
  int fd = (int)socket(AF_INET, SOCK_STREAM, 0);
  assert(fd >= 0);
  int one = 1;
  int opt = use_listener_opt ? OSP_LISTEN_REUSE : SO_REUSEADDR;
  assert(setsockopt(fd, SOL_SOCKET, opt, (const char *)&one, sizeof one) == 0);
  struct sockaddr_in addr = {0};
  addr.sin_family = AF_INET;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  addr.sin_port = htons((uint16_t)port);
  if (bind(fd, (struct sockaddr *)&addr, sizeof addr) != 0) {
    close(fd);
    return -1;
  }
  return fd;
}

static void win_trigger_server_time_wait(int listener, int port) {
  int client = (int)socket(AF_INET, SOCK_STREAM, 0);
  assert(client >= 0);
  struct sockaddr_in addr = {0};
  addr.sin_family = AF_INET;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  addr.sin_port = htons((uint16_t)port);
  assert(connect(client, (struct sockaddr *)&addr, sizeof addr) == 0);
  int accepted = (int)accept(listener, NULL, NULL);
  assert(accepted >= 0);
  assert(send(accepted, "ok", 2, 0) == 2);
  close(accepted); // Server active close puts (127.0.0.1:port, client) in TIME_WAIT.
  char buf[8];
  assert(recv(client, buf, sizeof buf, 0) == 2);
  close(client);
}

// Security: Windows SO_REUSEADDR permits local port hijacking; our listener
// option (SO_EXCLUSIVEADDRUSE) blocks both duplicate listeners and SO_REUSEADDR
// hijackers while still allowing immediate rebind after server-close TIME_WAIT.
static void t_windows_listener_exclusive(void) {
  osprey_wsa_init();
  int l1 = win_bind_loopback(0, 1);
  assert(l1 >= 0 && listen(l1, 16) == 0);
  struct sockaddr_in bound = {0};
  socklen_t len = sizeof bound;
  assert(getsockname(l1, (struct sockaddr *)&bound, &len) == 0);
  int port = ntohs(bound.sin_port);
  assert(win_bind_loopback(port, 1) < 0);
  assert(win_bind_loopback(port, 0) < 0);
  win_trigger_server_time_wait(l1, port);
  close(l1);
  int l2 = win_bind_loopback(port, 1);
  assert(l2 >= 0);
  close(l2);
}

osp_string_list *osp_win_args_from_cmdline(const wchar_t *cmd);

static void win_assert_args(const wchar_t *cmd, int64_t count, const char *const *want) {
  osp_string_list *list = osp_win_args_from_cmdline(cmd);
  assert(list != NULL && list->length == count);
  for (int64_t i = 0; i < count; i++) {
    assert(list->items[i] != NULL && strcmp(list->items[i], want[i]) == 0);
  }
  osp_release(list);
}

// [BUILTIN-PROCESS-ARGS] Wide GetCommandLineW preserves UTF-8 args and UCRT quoting.
static void t_windows_utf8_args(void) {
  const char *empty_prog[] = {NULL};
  win_assert_args(L"", 0, empty_prog);
  win_assert_args(L"\"C:\\Program Files\\app.exe\"", 0, empty_prog);
  const char *unicode_and_quoting[] = {
      "--run", "", "two words", "a\"b", "a\\", "a b\"c",
      "\xC3\xBCn\xC3\xAF", "\xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E", "\xF0\x9F\xA6\x80",
  };
  win_assert_args(
      L"\"C:\\Program Files\\osprey.exe\" --run \"\" \"two words\" \"a\\\"b\" \"a\\\\\" "
      L"\"a b\"\"c\" \x00FC" L"n\x00EF \x65E5\x672C\x8A9E \xD83E\xDD80",
      9, unicode_and_quoting);
}

// [BUILTIN-PROCESS-ENV] Wide GetEnvironmentVariableW preserves UTF-8 and empty values.
static void t_windows_utf8_env(void) {
  assert(SetEnvironmentVariableW(L"OSP_WIN_UTF8_TEST",
                                 L"\x00FC" L"n\x00EF-\x65E5\x672C\x8A9E-\xD83E\xDD80"));
  char *val = osp_process_env("OSP_WIN_UTF8_TEST");
  assert(val != NULL &&
         strcmp(val, "\xC3\xBCn\xC3\xAF-\xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E-\xF0\x9F\xA6\x80") == 0);
  osp_release(val);
  assert(SetEnvironmentVariableW(L"OSP_WIN_UTF8_TEST", L""));
  val = osp_process_env("OSP_WIN_UTF8_TEST");
  assert(val != NULL && strcmp(val, "") == 0);
  osp_release(val);
  assert(SetEnvironmentVariableW(L"OSP_WIN_UTF8_TEST", NULL));
  assert(osp_process_env("OSP_WIN_UTF8_TEST") == NULL);
  assert(osp_process_env("") == NULL && osp_process_env(NULL) == NULL);
}

// [BUILTIN-PROCESS-ARGV] [BUILTIN-PROCESS-ARGS] UTF-8 arguments survive
// runArgv -> CreateProcessW -> GetCommandLineW -> args() end-to-end on Windows.
static void t_windows_run_argv_utf8(const char *self_exe) {
  static const char *const items[] = {
      "--win-echo-utf8-args",
      "\xC3\xBCn\xC3\xAF",
      "\xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E",
      "\xF0\x9F\xA6\x80",
      NULL,
  };
  OspreyList *args = pc_args_list(items);
  int64_t h = osprey_run_argv(self_exe, args, "");
  assert(h >= 0 && osp_io_error() == NULL && osprey_run_status(h) == 0);
  pc_expect_out(
      h, "[\xC3\xBCn\xC3\xAF][\xE6\x97\xA5\xE6\x9C\xAC\xE8\xAA\x9E][\xF0\x9F\xA6\x80]");
  assert(osprey_run_free(h) == 0);
  osp_release(args);
}

static int win_echo_utf8_helper(void) {
  (void)_setmode(_fileno(stdout), _O_BINARY);
  osp_string_list *args = osp_process_args();
  assert(args != NULL);
  for (int64_t i = 1; i < args->length; i++) {
    printf("[%s]", args->items[i]);
  }
  fflush(stdout);
  osp_release(args);
  return 0;
}
#endif

int main(int argc, char **argv) {
#ifdef _WIN32
  if (argc == 2 && strcmp(argv[1], "--win-sleep-helper") == 0) {
    Sleep(30000);
    return 0;
  }
  if (argc >= 2 && strcmp(argv[1], "--win-echo-utf8-args") == 0) {
    return win_echo_utf8_helper();
  }
#endif
  int helper_code = 0;
  if (pc_maybe_run_helper(argc, argv, &helper_code)) {
    return helper_code;
  }
  run_path_and_host_tests();
  run_process_capture_tests(argv[0]);
#ifdef _WIN32
  char self_exe[1024];
  pc_self_exe(argv[0], self_exe, sizeof self_exe);
  run_win_spawn_failure_tests(self_exe);
  t_windows_tls_roots();
  t_windows_remove_tree_small_stack();
  t_windows_heap_ceiling();
  t_windows_listener_exclusive();
  t_windows_utf8_args();
  t_windows_utf8_env();
  t_windows_run_argv_utf8(self_exe);
#endif
  printf("ALL WINDOWS RUNTIME TESTS PASSED\n");
  return 0;
}
