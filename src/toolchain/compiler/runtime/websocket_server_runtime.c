#include "http_shared.h"
#include "json_escape.h"
#include "socket_safety.h"
#include "memory_hooks.h"
#include "osprey_thread.h"
#include <signal.h>

#ifdef _WIN32
#define WS_SHUTDOWN_BOTH SD_BOTH
#else
#define WS_SHUTDOWN_BOTH SHUT_RDWR
#endif

// Native text-frame server transport [BUILTIN-WEBSOCKET-SERVER]
// (docs/specs/runtime/0015-WebSockets.md). Lifecycle: [BUILTIN-WEBSOCKET-LIFECYCLE].

// Global variable for runtime lifecycle
static volatile int keep_runtime_running = 1;

static bool valid_websocket_server_id(int64_t server_id) {
  return server_id >= 0 && server_id < MAX_WEBSOCKET_SERVERS;
}

// Signal handler for graceful shutdown
void handle_shutdown_signal(int sig) {
  printf("\n🛑 Shutdown signal (%d) received, stopping servers...\n", sig);
  keep_runtime_running = 0;
}

// Server connection handling thread data
typedef struct {
  WebSocketServer *server;
  int client_fd;
  struct sockaddr_in client_addr;
} ConnectionData;

// How often a handler looks up from a silent peer to see if the server is stopping,
// and how long a send can stall on a peer that stopped reading before it fails.
enum { WS_TICK_MS = 1000 };

// recv, repeated while the peer is merely quiet: <= 0 when it left or the server stops.
static int recv_until_stopped(const WebSocketServer *server, int fd, char *buffer, size_t size) {
  for (;;) {
    int received = (int)recv(fd, buffer, size, 0);
    int error = osp_socket_error();
    bool quiet = received < 0 && (osp_socket_timed_out(error) || error == EINTR);
    if (!quiet || !atomic_load(&server->is_listening)) {
      return received;
    }
  }
}

static bool send_welcome(int fd) {
  char welcome[512];
  snprintf(welcome, sizeof(welcome),
           "{\"type\":\"welcome\",\"message\":\"Connected to "
           "Osprey WebSocket Server!\",\"timestamp\":\"%lld\"}",
           (long long)time(NULL));
  int sent = send_websocket_frame(fd, welcome);
  return sent > 0;
}

// The welcome and publication share the broadcast lock. A peer that receives
// its welcome can immediately receive a broadcast, with welcome first.
static WebSocket *register_connection(WebSocketServer *server, int fd) {
  WebSocket *ws = calloc(1, sizeof(WebSocket));
  if (!ws) {
    return NULL;
  }
  ws->socket_fd = fd;
  ws->is_connected = true;
  pthread_mutex_lock(&server->mutex);
  bool ready = server->connection_count < MAX_CONNECTIONS_PER_SERVER &&
               atomic_load(&server->is_listening) && send_welcome(fd);
  if (ready) {
    server->connections[server->connection_count++] = ws;
  }
  pthread_mutex_unlock(&server->mutex);
  if (!ready) {
    free(ws);
    return NULL;
  }
  return ws;
}

// Unlists it before its descriptor can close, so no broadcast can write to whatever
// socket reuses that number.
static void unregister_connection(WebSocketServer *server, WebSocket *ws) {
  pthread_mutex_lock(&server->mutex);
  for (int i = 0; i < server->connection_count; i++) {
    if (server->connections[i] == ws) {
      server->connections[i] = server->connections[--server->connection_count];
      server->connections[server->connection_count] = NULL;
      break;
    }
  }
  pthread_mutex_unlock(&server->mutex);
  free(ws);
}

#define WS_ECHO_PREFIX "Server received: "
#define JSON_ESCAPE_WIDEST 6 // \u00XX
#define WS_ECHO_FRAME_BYTES 96 // the reply's fixed keys and its timestamp

// A reply buffer sized up front for the widest escape of every byte, so quoting
// never grows it and every byte stays with this unit's allocator.
typedef struct {
  char *data;
  size_t len;
  size_t cap;
} EchoText;

static bool echo_append(void *sink, const char *bytes, size_t n) {
  EchoText *text = (EchoText *)sink;
  if (n >= text->cap - text->len) {
    return false;
  }
  memcpy(text->data + text->len, bytes, n);
  text->len += n;
  text->data[text->len] = '\0';
  return true;
}

static bool echo_put(EchoText *text, const char *bytes) { return echo_append(text, bytes, strlen(bytes)); }

// The echo reply as JSON, the client's text quoted by the shared JSON escaper,
// so a quote or a control byte cannot end a string early and no length is cut
// off (#414). `quoted` gets the original alone, for the log line. False when
// the text is not UTF-8 or the buffers cannot be had.
static bool echo_reply(EchoText *reply, EchoText *quoted, const char *text, size_t length) {
  size_t prefix = sizeof(WS_ECHO_PREFIX) - 1;
  size_t widest = (prefix + length) * JSON_ESCAPE_WIDEST + 2;
  *quoted = (EchoText){malloc(widest + 1), 0, widest + 1};
  *reply = (EchoText){malloc(2 * widest + WS_ECHO_FRAME_BYTES), 0, 2 * widest + WS_ECHO_FRAME_BYTES};
  char *echoed = malloc(prefix + length);
  bool built = quoted->data && reply->data && echoed;
  if (built) {
    memcpy(echoed, WS_ECHO_PREFIX, prefix);
    memcpy(echoed + prefix, text, length);
    char stamp[48];
    (void)snprintf(stamp, sizeof(stamp), ",\"timestamp\":\"%lld\"}", (long long)time(NULL));
    built = json_quote_to(echo_append, quoted, text, length) &&
            echo_put(reply, "{\"type\":\"echo\",\"original\":") && echo_put(reply, quoted->data) &&
            echo_put(reply, ",\"echo\":") && json_quote_to(echo_append, reply, echoed, prefix + length) &&
            echo_put(reply, stamp);
  }
  free(echoed);
  return built;
}

// The echo the server answers each text message with. The log line carries the
// same quoted form, so control and ANSI bytes never reach a terminal raw. A text
// the escaper refuses ends the connection with 1011 rather than a broken reply,
// and an echo that cannot be sent whole ends it too, never silently dropped.
static bool echo_message(int fd, const char *text, size_t length) {
  EchoText reply;
  EchoText quoted;
  bool built = echo_reply(&reply, &quoted, text, length);
  if (built) {
    fprintf(stderr, "WebSocket received: %s\n", quoted.data);
  }
  bool sent = built && send_websocket_frame(fd, reply.data) >= 0;
  if (!sent) {
    send_websocket_close(fd, WS_CLOSE_INTERNAL);
  }
  free(reply.data);
  free(quoted.data);
  return sent;
}

// Acts on every event the bytes held make: false once the connection is over.
static bool serve_events(int fd, WsStream *stream) {
  for (;;) {
    WsEvent event = ws_stream_next(stream);
    switch (event.kind) {
    case WS_EVENT_NONE:
      return true;
    case WS_EVENT_MESSAGE:
      if (event.payload_len > 0 && !echo_message(fd, event.payload, event.payload_len)) {
        free(event.payload);
        return false;
      }
      break;
    case WS_EVENT_PING:
      send_websocket_message(fd, WS_OP_PONG, event.payload, event.payload_len, false);
      break;
    case WS_EVENT_CLOSE:
      send_websocket_close(fd, event.close_code);
      return false;
    }
    free(event.payload);
  }
}

// Reads frames into whole messages, echoing each, answering pings and the
// closing handshake, until the peer goes, a frame is refused or the server stops
// [BUILTIN-WEBSOCKET-FRAMING].
static void serve_messages(const WebSocketServer *server, int fd) {
  WsStream *stream = calloc(1, sizeof(WsStream));
  if (!stream) {
    send_websocket_close(fd, WS_CLOSE_INTERNAL);
    return;
  }
  for (bool open = true; open;) {
    size_t room = sizeof(stream->data) - stream->held;
    int received = recv_until_stopped(server, fd, stream->data + stream->held, room);
    stream->held += received > 0 ? (size_t)received : 0;
    open = received > 0 && serve_events(fd, stream);
  }
  ws_stream_release(stream);
}

// An upgrade request that is not a handshake is answered 400, as the HTTP
// server answers a request it cannot read, rather than left waiting or served.
static void refuse_upgrade(int fd) {
  static const char refusal[] =
      "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
  (void)osp_socket_send(fd, refusal, sizeof(refusal) - 1);
}

// Sends the handshake's answer and serves the connection while it lives. A
// request that asks for websocket but is not a handshake is refused.
static void serve_upgrade(WebSocketServer *server, int fd, const char *request) {
  HttpUpgrade upgrade = http_read_upgrade(request, strlen(request));
  if (!upgrade.upgrade) {
    return;
  }
  char *response = create_websocket_accept_response(&upgrade);
  if (!response) {
    refuse_upgrade(fd);
    return;
  }
  if (osp_socket_send(fd, response, strlen(response)) > 0) {
    WebSocket *ws = register_connection(server, fd);
    if (ws) {
      serve_messages(server, fd);
      unregister_connection(server, ws);
    }
  }
  free(response);
}

// Handle WebSocket client connection in separate thread. Its last act says it has
// finished: stop frees the server as soon as the last one has.
void *handle_websocket_connection(void *arg) {
  ConnectionData *data = (ConnectionData *)arg;
  WebSocketServer *server = data->server;
  int client_fd = data->client_fd;
  free(data);
  osp_socket_deadline(client_fd, WS_TICK_MS);
  char buffer[MAX_HTTP_BUFFER];
  int bytes_received = recv_until_stopped(server, client_fd, buffer, sizeof(buffer) - 1);
  if (bytes_received > 0) {
    buffer[bytes_received] = '\0';
    serve_upgrade(server, client_fd, buffer);
  }
  close(client_fd);
  pthread_mutex_lock(&server->mutex);
  server->handler_count--;
  pthread_cond_broadcast(&server->handlers_gone);
  pthread_mutex_unlock(&server->mutex);
  return NULL;
}

// Server listening thread
void *websocket_server_thread(void *arg) {
  WebSocketServer *server = (WebSocketServer *)arg;

  struct sockaddr_in client_addr;
  socklen_t client_len = sizeof(client_addr);

  while (server->is_listening) {
    int client_fd =
        accept(server->socket_fd, (struct sockaddr *)&client_addr, &client_len);
    if (client_fd < 0) {
      if (server->is_listening) {
        fprintf(stderr, "WebSocket server accept error: %s\n", strerror(errno));
      }
      continue;
    }

    // The program's stdout is the program's: logs go to stderr, as the HTTP server's do.
    fprintf(stderr, "WebSocket server: New connection from %s\n",
            inet_ntoa(client_addr.sin_addr));

    // Create connection data and spawn thread
    ConnectionData *data = malloc(sizeof(ConnectionData));
    if (!data) {
      close(client_fd);
      continue;
    }
    (void)osp_socket_configure_no_sigpipe(client_fd);
    data->server = server;
    data->client_fd = client_fd;
    data->client_addr = client_addr;

    pthread_t connection_thread;
    // The handler thread runs user callbacks that allocate on the shared heap
    // concurrently with this accept loop — lock the memory backend first.
    osp_mem_notify_multithreaded();
    pthread_mutex_lock(&server->mutex);
    server->handler_count++;
    pthread_mutex_unlock(&server->mutex);
    if (osp_thread_start(&connection_thread, handle_websocket_connection, data,
                         false) != 0) {
      fprintf(stderr, "Failed to create connection thread\n");
      close(client_fd);
      free(data);
      pthread_mutex_lock(&server->mutex);
      server->handler_count--;
      pthread_mutex_unlock(&server->mutex);
    } else {
      pthread_detach(connection_thread);
    }
  }

  return NULL;
}

// Create WebSocket server - returns server_id or negative error
int64_t websocket_create_server(int64_t port, char *address, char *path) {
  if (port < 1 || port > 65535) {
    return -1;
  }

  if (!address || !path) {
    return -2;
  }

  int64_t id = get_next_id();
  if (!valid_websocket_server_id(id) || id == 0) {
    return -3;
  }
  WebSocketServer *server = malloc(sizeof(WebSocketServer));
  if (!server) {
    return -3;
  }

  server->id = id;
  server->port = (int)port;
  server->address = strdup(address);
  server->path = strdup(path);
  server->socket_fd = -1;
  server->is_listening = false;
  server->thread_started = false;
  server->connection_count = 0;
  server->handler_count = 0;
  pthread_mutex_init(&server->mutex, NULL);
  pthread_cond_init(&server->handlers_gone, NULL);

  // Initialize connections array
  for (int i = 0; i < MAX_CONNECTIONS_PER_SERVER; i++) {
    server->connections[i] = NULL;
  }

  pthread_mutex_lock(&runtime_mutex);
  websocket_servers[id] = server;
  pthread_mutex_unlock(&runtime_mutex);

  return id;
}

// The server registered under `server_id` with its mutex held, or NULL for an
// id out of range or an empty slot. Lock order runtime_mutex -> server->mutex:
// the record is pinned before the slot lock drops, so a racing stop waits for
// the caller to unlock it (OF-22, #559).
static WebSocketServer *pinned_server(int64_t server_id) {
  if (!valid_websocket_server_id(server_id)) {
    return NULL;
  }
  pthread_mutex_lock(&runtime_mutex);
  WebSocketServer *server = websocket_servers[server_id];
  if (server) {
    pthread_mutex_lock(&server->mutex);
  }
  pthread_mutex_unlock(&runtime_mutex);
  return server;
}

// Closes a listen that failed and forgets its descriptor, so a later stop
// cannot close whatever socket reuses the number. Returns `status`.
static int64_t abandon_listen(WebSocketServer *server, int64_t status) {
  close(server->socket_fd);
  server->socket_fd = -1;
  return status;
}

// Binds and starts the accept thread for a server whose mutex the caller holds.
static int64_t listen_pinned(WebSocketServer *server) {
  // Create socket
  server->socket_fd = socket(AF_INET, SOCK_STREAM, 0);
  if (server->socket_fd < 0) {
    return -2;
  }

  // Set socket options
  int opt = 1;
  // optval is `const char *` on Winsock, `const void *` on POSIX.
  if (setsockopt(server->socket_fd, SOL_SOCKET, OSP_LISTEN_REUSE, (const char *)&opt,
                 sizeof(opt)) < 0) {
    return abandon_listen(server, -3);
  }

  // Bind socket
  struct sockaddr_in server_addr;
  server_addr.sin_family = AF_INET;
  server_addr.sin_port = htons(server->port);
  server_addr.sin_addr.s_addr = inet_addr(server->address);

  if (bind(server->socket_fd, (struct sockaddr *)&server_addr,
           sizeof(server_addr)) < 0) {
    return abandon_listen(server, -4);
  }

  // Start listening
  if (listen(server->socket_fd, SOMAXCONN) < 0) {
    return abandon_listen(server, -5);
  }

  server->is_listening = true;

  // The server thread accepts and dispatches concurrently with the caller.
  osp_mem_notify_multithreaded();
  // Start server thread
  if (pthread_create(&server->server_thread, NULL, websocket_server_thread,
                     server) != 0) {
    server->is_listening = false;
    return abandon_listen(server, -6);
  }
  server->thread_started = true;

  return 0;
}

// Start WebSocket server listening - returns 0 on success
int64_t websocket_server_listen(int64_t server_id) {
  WebSocketServer *server = pinned_server(server_id);
  if (!server) {
    return -1;
  }
  int64_t result = listen_pinned(server);
  pthread_mutex_unlock(&server->mutex);
  return result;
}

// Broadcast message to all connections - returns number of connections sent to
int64_t websocket_server_broadcast(int64_t server_id, char *message) {
  if (!message) {
    return -1;
  }
  WebSocketServer *server = pinned_server(server_id);
  if (!server) {
    return -2;
  }

  int sent_count = 0;
  for (int i = 0; i < server->connection_count; i++) {
    WebSocket *ws = server->connections[i];
    if (ws && ws->is_connected) {
      if (send_websocket_frame(ws->socket_fd, message) > 0) {
        sent_count++;
      } else {
        // It missed a frame, or got part of one, so its stream can't go on. Its
        // handler wakes to this and unlists it.
        ws->is_connected = false;
        (void)shutdown(ws->socket_fd, WS_SHUTDOWN_BOTH);
      }
    }
  }
  pthread_mutex_unlock(&server->mutex);

  return sent_count;
}

// Ends every connection and waits for the threads serving them, which read the server
// to their last. The accept thread has gone, so no more can start. A handler still
// shaking hands isn't listed, and notices the stop within a tick.
static void end_connections(WebSocketServer *server) {
  pthread_mutex_lock(&server->mutex);
  for (int i = 0; i < server->connection_count; i++) {
    WebSocket *ws = server->connections[i];
    ws->is_connected = false;
    (void)shutdown(ws->socket_fd, WS_SHUTDOWN_BOTH);
  }
  while (server->handler_count > 0) {
    pthread_cond_wait(&server->handlers_gone, &server->mutex);
  }
  pthread_mutex_unlock(&server->mutex);
}

// Stop WebSocket server - returns 0 on success
int64_t websocket_stop_server(int64_t server_id) {
  if (!valid_websocket_server_id(server_id)) {
    return -1;
  }
  pthread_mutex_lock(&runtime_mutex);
  WebSocketServer *server = websocket_servers[server_id];
  websocket_servers[server_id] = NULL;
  pthread_mutex_unlock(&runtime_mutex);
  if (!server) {
    return 0;
  }
  // Wait out a listen or broadcast still holding the record, then read the
  // state it left (OF-22, #559).
  pthread_mutex_lock(&server->mutex);
  atomic_store(&server->is_listening, false);
  pthread_mutex_unlock(&server->mutex);
  // SHUT DOWN before closing, or the join below never returns. A `close()`
  // does NOT interrupt a thread already blocked in `accept()` on Linux — the
  // descriptor goes away and the thread stays parked on it forever. macOS
  // does wake it, which is why this suite passed here and hung for the whole
  // 60-minute CI budget on the runner, killed as an orphan process with no
  // failing assertion to name. `shutdown` wakes a blocked `accept()` on both,
  // and `is_listening` is already false above, so the loop ends rather than
  // spinning on the error.
  if (server->socket_fd >= 0) {
    (void)shutdown(server->socket_fd, WS_SHUTDOWN_BOTH);
    close(server->socket_fd);
  }
  if (server->thread_started) {
    pthread_join(server->server_thread, NULL);
  }
  end_connections(server);
  free(server->address);
  free(server->path);
  pthread_cond_destroy(&server->handlers_gone);
  pthread_mutex_destroy(&server->mutex);
  free(server);
  return 0;
}

// Keep WebSocket server alive - blocks until interrupted
void websocket_keep_alive(void) {
  printf("🔄 WebSocket server running - Press Ctrl+C to stop\n");

  // Set up signal handling for graceful shutdown
  signal(SIGINT, handle_shutdown_signal);
  signal(SIGTERM, handle_shutdown_signal);

  // Keep running until shutdown signal received
  while (keep_runtime_running) {
    sleep(1);
  }

  printf("🛑 Shutting down all WebSocket servers...\n");

  // Stop all servers
  for (int i = 0; i < MAX_WEBSOCKET_SERVERS; i++) {
    websocket_stop_server(i);
  }
}
