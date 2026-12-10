// Windows runtime suite executed in CI (`make _test_windows_runtime CC=gcc`):
// exercises every shell-free path/host builtin (#519), `runArgv` with Win32
// CommandLineToArgvW quoting (#519), and OpenSSL loading the Windows system
// ROOT certificate store without MSYS2 CA files (#492).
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
#endif

int main(int argc, char **argv) {
#ifdef _WIN32
  if (argc == 2 && strcmp(argv[1], "--win-sleep-helper") == 0) {
    Sleep(30000);
    return 0;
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
#endif
  printf("ALL WINDOWS RUNTIME TESTS PASSED\n");
  return 0;
}
