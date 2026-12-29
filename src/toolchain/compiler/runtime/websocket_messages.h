// Reading one WebSocket connection's messages and answering each, split from
// websocket_server_runtime.c (its only includer) to keep that unit under the repo
// size budget [BUILTIN-WEBSOCKET-SERVER].
#ifndef OSPREY_WEBSOCKET_MESSAGES_H
#define OSPREY_WEBSOCKET_MESSAGES_H

#include "http_shared.h"
#include "websocket_echo.h"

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

#endif
