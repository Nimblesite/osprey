#ifndef OSPREY_TLS_IO_H
#define OSPREY_TLS_IO_H

// The OpenSSL calls that can write to a client's socket, each under the SIGPIPE
// guard, so a peer that hung up is an error for the caller, never a signal that
// kills the process (#351). A read can write too: it answers a TLS 1.3 key update.

#include "socket_safety.h"
#include <openssl/ssl.h>

static inline int osp_tls_connect(SSL *ssl) {
  OspPipeGuard guard = osp_pipe_guard_begin();
  int n = SSL_connect(ssl);
  osp_pipe_guard_end(&guard);
  return n;
}

static inline int osp_tls_write(SSL *ssl, const void *buf, int len) {
  OspPipeGuard guard = osp_pipe_guard_begin();
  int n = SSL_write(ssl, buf, len);
  osp_pipe_guard_end(&guard);
  return n;
}

static inline int osp_tls_read(SSL *ssl, void *buf, int len) {
  OspPipeGuard guard = osp_pipe_guard_begin();
  int n = SSL_read(ssl, buf, len);
  osp_pipe_guard_end(&guard);
  return n;
}

static inline void osp_tls_shutdown(SSL *ssl) {
  OspPipeGuard guard = osp_pipe_guard_begin();
  (void)SSL_shutdown(ssl);
  osp_pipe_guard_end(&guard);
}

#endif
