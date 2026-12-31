// One file over HTTP, with byte ranges, for `extern fn` callers
// [FFI-FILE-SERVER].
//
// `httpListen` hands a handler the request and takes the body back as an
// Osprey string, which cannot carry a NUL byte, so a media file cannot be
// served through it. This unit serves exactly one file at the path `/media`
// from a background thread: GET and HEAD, `Range: bytes=a-b` answered with
// 206 and `Content-Range`, a range past the end with 416, any other path with
// 404 and any other method with 405. A player that seeks (a Chromecast does)
// opens several connections, so each accepted connection is its own thread.
//
// A folder is served too ([FFI-FILE-SERVER-FOLDER]): `/<name>` answers the
// file of that name in it, typed by its extension, and a name that does not
// exist yet is waited for, up to FS_WAIT seconds, because a renderer may
// still be writing it ([FFI-MEDIA-RENDER]). Names with a separator of any
// platform, a colon or a leading dot are refused, so nothing outside the folder
// is reachable.
//
// `osprey_file_server_start` binds port 0 on the given address and returns
// the port chosen; `osprey_file_server_stop` closes the listener, ends every
// connection and only then releases what they read ([FFI-FILE-SERVER-STOP]).

// System headers first: on Windows http_shared.h maps close() to closesocket(),
// which would rename the CRT's own close() declaration.
#include <errno.h>
#include <stdatomic.h>
#include <sys/stat.h>

#include "socket_platform.h"
#include "file_server_request.h"
#include "io_error.h"
#include "socket_safety.h"
#include "osprey_path.h"
#include "osprey_path_open.h"

#if defined(OSP_FILE_SERVER_TEST_WAIT)
#include "tests/file_server_wait_seam.h"
#else
#define fs_note_waiting_fetches(delta) ((void)0)
#endif

enum { FS_TICK_MS = 100 }; // how soon a connection blocked on its peer notices a stop
enum { FS_SERVERS = 16, FS_CHUNK = 65536, FS_REQUEST = 8192, FS_WAIT = 120 };

typedef struct {
  int listen_fd;
  int port;
  bool running;
  atomic_bool stopping;
  pthread_t thread;
  char *path;
  char *content_type;
  bool folder;
  int connections; // the live ones, under fs_connections_mutex
} FileServer;

// One file a request resolved to: the handle it was opened and checked through,
// its type and its size. Bytes come only from that handle, never from the name again.
typedef struct {
  FILE *file;
  const char *content_type;
  int64_t size;
} Served;

typedef struct {
  FileServer *server;
  int fd;
} Connection;

static FileServer fs_servers[FS_SERVERS];
static pthread_mutex_t fs_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_mutex_t fs_connections_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t fs_connection_left = PTHREAD_COND_INITIALIZER;

// Whether a socket call that failed is worth repeating: it was interrupted, or its
// tick ran out while the peer was silent, and the server isn't stopping.
static bool retry_socket(const Connection *connection) {
  int error = osp_socket_error();
  bool waiting = osp_socket_timed_out(error) || error == EINTR;
  return waiting && !atomic_load(&connection->server->stopping);
}

// Reads request bytes until the blank line that ends the headers, or the buffer
// fills. False when the peer stops first: half a request gets no answer. The text
// is NUL-terminated either way.
static bool read_request(const Connection *connection, char *out, size_t capacity) {
  size_t len = 0;
  out[0] = '\0';
  while (len + 1 < capacity && strstr(out, "\r\n\r\n") == NULL) {
    ssize_t n = recv(connection->fd, out + len, capacity - 1 - len, 0);
    if (n == 0 || (n < 0 && !retry_socket(connection))) {
      return false;
    }
    len += n > 0 ? (size_t)n : 0;
    out[len] = '\0';
  }
  return true;
}

// Sends all of it. False when the peer went or the server is stopping.
static bool send_all(const Connection *connection, const char *data, size_t left) {
  while (left > 0) {
    int n = osp_socket_send(connection->fd, data, left);
    if (n > 0) {
      data += n;
      left -= (size_t)n;
    } else if (!retry_socket(connection)) {
      return false;
    }
  }
  return true;
}

static void send_status(const Connection *connection, const char *status, const char *extra) {
  char head[256];
  snprintf(head, sizeof head, "HTTP/1.1 %s\r\nConnection: close\r\n%sContent-Length: 0\r\n\r\n",
           status, extra);
  (void)send_all(connection, head, strlen(head));
}

// Streams bytes [start, end] of the file in FS_CHUNK pieces, stopping at the first
// failed send (a player that seeks away closes its old connection) or a server stop.
static void send_body(const Connection *connection, const Served *served, int64_t start,
                      int64_t end) {
  FILE *file = served->file;
  if (fseeko(file, (off_t)start, SEEK_SET) != 0) {
    return;
  }
  char chunk[FS_CHUNK];
  int64_t left = end - start + 1;
  while (left > 0 && !atomic_load(&connection->server->stopping)) {
    size_t want = left < FS_CHUNK ? (size_t)left : FS_CHUNK;
    size_t got = fread(chunk, 1, want, file);
    if (got == 0 || !send_all(connection, chunk, got)) {
      break;
    }
    left -= (int64_t)got;
  }
}

// Answers a GET or HEAD for the media: 200 for the whole file, 206 for a
// satisfiable range, 416 for one past the end. Any origin may read it: a Cast
// receiver is a web page that fetches an HLS playlist and its segments by XHR.
static void serve_media(const Connection *connection, const Served *server, const char *request,
                        bool head) {
  int64_t start = 0;
  int64_t end = server->size - 1;
  bool ranged = range_header(request, &start, &end);
  if (ranged && (end < 0 || end >= server->size)) {
    end = server->size - 1;
  }
  if (ranged && (start >= server->size || start > end)) {
    char extra[96];
    snprintf(extra, sizeof extra, "Content-Range: bytes */%lld\r\n", (long long)server->size);
    send_status(connection, "416 Range Not Satisfiable", extra);
    return;
  }
  char range_line[128] = "";
  if (ranged) {
    snprintf(range_line, sizeof range_line, "Content-Range: bytes %lld-%lld/%lld\r\n",
             (long long)start, (long long)end, (long long)server->size);
  }
  char headers[512];
  snprintf(headers, sizeof headers,
           "HTTP/1.1 %s\r\nContent-Type: %s\r\nAccept-Ranges: bytes\r\n"
           "Access-Control-Allow-Origin: *\r\n%sContent-Length: "
           "%lld\r\nConnection: close\r\n\r\n",
           ranged ? "206 Partial Content" : "200 OK", server->content_type, range_line,
           (long long)(end - start + 1));
  if (send_all(connection, headers, strlen(headers)) && !head) {
    send_body(connection, server, start, end);
  }
}

// Takes `file` as the served handle when it is a regular file; closes it otherwise.
static bool serve_regular(FILE *file, Served *served) {
  struct stat info;
  if (file && fstat(fileno(file), &info) == 0 && S_ISREG(info.st_mode)) {
    served->file = file;
    served->size = (int64_t)info.st_size;
    return true;
  }
  if (file) {
    fclose(file);
  }
  return false;
}

// Opens a folder's entry, never through a link, once it exists: waits up to FS_WAIT
// seconds or the stop [FFI-FILE-SERVER-FOLDER]. Counted while parked, so the
// count reads as the requests waiting for their file right now.
static FILE *open_when_present(const FileServer *server, const char *path) {
  bool missing = false;
  FILE *file = osp_open_entry(path, &missing);
  if (file || !missing) {
    return file;
  }
  fs_note_waiting_fetches(1);
  for (int waited = 0; !file && missing; waited++) {
    if (waited >= FS_WAIT * 10 || atomic_load(&server->stopping)) {
      break;
    }
    usleep(100000);
    file = osp_open_entry(path, &missing);
  }
  fs_note_waiting_fetches(-1);
  return file;
}

// Resolves a request path to the open file it serves: the one file at `/media`, or
// a folder's `/<name>` once that file exists. False answers 404.
static bool resolve(const FileServer *server, const char *path, Served *served) {
  served->file = NULL;
  if (!server->folder) {
    served->content_type = server->content_type;
    return strcmp(path, "/media") == 0 && serve_regular(fopen(server->path, "rb"), served);
  }
  const char *name = path + 1;
  char child[1280];
  if (path[0] != '/' || !is_plain_name(name) ||
      osp_path_child(child, sizeof child, server->path, name) == 0) {
    return false; // a truncated path could name a different file: refuse it
  }
  served->content_type = folder_type(name);
  return serve_regular(open_when_present(server, child), served);
}

static void connection_join(Connection *connection) {
  pthread_mutex_lock(&fs_connections_mutex);
  connection->server->connections++;
  pthread_mutex_unlock(&fs_connections_mutex);
}

// The server may be released as soon as the lock drops, so nothing reads it after this.
static void connection_leave(Connection *connection) {
  pthread_mutex_lock(&fs_connections_mutex);
  connection->server->connections--;
  pthread_cond_broadcast(&fs_connection_left);
  pthread_mutex_unlock(&fs_connections_mutex);
}

static void *connection_thread(void *arg) {
  Connection *connection = arg;
  char request[FS_REQUEST];
  char method[16];
  char path[1024];
  Served served;
  if (!read_request(connection, request, sizeof request)) {
    // nothing to answer
  } else if (!request_line(request, method, sizeof method, path, sizeof path)) {
    send_status(connection, "400 Bad Request", "");
  } else if (strcmp(method, "GET") != 0 && strcmp(method, "HEAD") != 0) {
    send_status(connection, "405 Method Not Allowed", "Allow: GET, HEAD\r\n");
  } else if (!resolve(connection->server, path, &served)) {
    send_status(connection, "404 Not Found", "");
  } else {
    serve_media(connection, &served, request, strcmp(method, "HEAD") == 0);
    fclose(served.file);
  }
  connection_leave(connection);
  close(connection->fd);
  free(connection);
  return NULL;
}

static void *accept_thread(void *arg) {
  FileServer *server = arg;
  for (;;) {
    int fd = accept(server->listen_fd, NULL, NULL);
    if (fd < 0 || atomic_load(&server->stopping)) {
      if (fd >= 0) {
        close(fd);
      }
      return NULL;
    }
    osp_socket_configure_no_sigpipe(fd);
    osp_socket_deadline(fd, FS_TICK_MS);
    Connection *connection = malloc(sizeof *connection);
    pthread_t thread;
    if (!connection) {
      close(fd);
      continue;
    }
    connection->server = server;
    connection->fd = fd;
    connection_join(connection);
    if (pthread_create(&thread, NULL, connection_thread, connection) != 0) {
      connection_leave(connection);
      close(fd);
      free(connection);
      continue;
    }
    pthread_detach(thread);
  }
}

// A listening socket on address:0, its chosen port written to *port.
static int listen_on(const char *address, int *port) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  if (fd < 0) {
    return -1;
  }
  int one = 1;
  setsockopt(fd, SOL_SOCKET, OSP_LISTEN_REUSE, (const char *)&one, sizeof one);
  struct sockaddr_in addr;
  memset(&addr, 0, sizeof addr);
  addr.sin_family = AF_INET;
  addr.sin_port = 0;
  if (osp_inet_pton(AF_INET, address, &addr.sin_addr) != 1 ||
      bind(fd, (struct sockaddr *)&addr, sizeof addr) != 0 || listen(fd, 16) != 0) {
    close(fd);
    return -1;
  }
  socklen_t len = sizeof addr;
  if (getsockname(fd, (struct sockaddr *)&addr, &len) != 0) {
    close(fd);
    return -1;
  }
  *port = ntohs(addr.sin_port);
  return fd;
}

static FileServer *free_server(void) {
  for (int i = 0; i < FS_SERVERS; i++) {
    if (!fs_servers[i].running) {
      return &fs_servers[i];
    }
  }
  return NULL;
}

static void release_server(FileServer *server) {
  free(server->path);
  free(server->content_type);
  memset(server, 0, sizeof *server);
  server->listen_fd = -1;
}

// Puts `path` on a fresh port of `address` in the free slot `server`. The caller holds fs_mutex.
static int64_t serve_in(FileServer *server, const char *path, const char *content_type, const char *address, bool folder) {
  memset(server, 0, sizeof *server);
  server->path = strdup(path);
  server->content_type = strdup(content_type);
  server->folder = folder;
  server->listen_fd = listen_on(address, &server->port);
  if (server->listen_fd < 0 || !server->path || !server->content_type) {
    release_server(server);
    return -4;
  }
  server->running = true;
  if (pthread_create(&server->thread, NULL, accept_thread, server) != 0) {
    close(server->listen_fd);
    release_server(server);
    return -5;
  }
  return server->port;
}

// osprey_file_server_start serves `path` as `content_type` on a fresh port of
// `address` and returns that port; a folder `path` serves its files by name.
// FILE_SERVER_START_REASONS names the failures, -1 first.
static int64_t file_server_start(char *path, char *content_type, char *address) {
  struct stat info;
  if (!path || !content_type || !address) {
    return -1;
  }
  if (stat(path, &info) != 0 || !(S_ISREG(info.st_mode) || S_ISDIR(info.st_mode))) {
    return -2;
  }
  osprey_wsa_init();
  pthread_mutex_lock(&fs_mutex);
  FileServer *server = free_server();
  int64_t port = server ? serve_in(server, path, content_type, address, S_ISDIR(info.st_mode)) : -3;
  pthread_mutex_unlock(&fs_mutex);
  return port;
}

static const char *const FILE_SERVER_START_REASONS[] = {
    "an argument is missing",
    "not a file or a folder that can be read",
    "all 16 servers are in use",
    "the address cannot be bound",
    "no accept thread",
};

int64_t osprey_file_server_start(char *path, char *content_type, char *address) {
  return OSP_IO_STATUS("fileServerStart", path, FILE_SERVER_START_REASONS, file_server_start(path, content_type, address));
}

// Dials the listener once so a blocked accept returns and sees `stopping`:
// closing the descriptor from another thread does not wake it everywhere.
static void wake_listener(const FileServer *server) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  if (fd < 0) {
    return;
  }
  struct sockaddr_in addr;
  socklen_t len = sizeof addr;
  if (getsockname(server->listen_fd, (struct sockaddr *)&addr, &len) == 0) {
    connect(fd, (struct sockaddr *)&addr, sizeof addr);
  }
  close(fd);
}

// Returns once no connection is left to read the server. Each notices `stopping`
// within a tick, however its peer behaves, and the accept thread has gone, so none
// can join. Shutting their sockets instead wouldn't do: on macOS that leaves another
// thread's blocked send blocked.
static void end_connections(FileServer *server) {
  pthread_mutex_lock(&fs_connections_mutex);
  while (server->connections > 0) {
    pthread_cond_wait(&fs_connection_left, &fs_connections_mutex);
  }
  pthread_mutex_unlock(&fs_connections_mutex);
}

static FileServer *server_on(int64_t port) {
  for (int i = 0; i < FS_SERVERS; i++) {
    if (fs_servers[i].running && fs_servers[i].port == port) {
      return &fs_servers[i];
    }
  }
  return NULL;
}

// osprey_file_server_stop closes the listener on `port` and waits for the accept
// thread and every connection. 0, or -1 when no running server has that port.
static int64_t file_server_stop(int64_t port) {
  pthread_mutex_lock(&fs_mutex);
  FileServer *server = server_on(port);
  if (server) {
    atomic_store(&server->stopping, true);
    wake_listener(server);
    pthread_join(server->thread, NULL);
    close(server->listen_fd);
    end_connections(server);
    release_server(server);
  }
  pthread_mutex_unlock(&fs_mutex);
  return server ? 0 : -1;
}

static const char *const FILE_SERVER_STOP_REASONS[] = {
    "no server runs on that port",
};

int64_t osprey_file_server_stop(int64_t port) {
  return OSP_IO_STATUS("fileServerStop", "port", FILE_SERVER_STOP_REASONS, file_server_stop(port));
}
