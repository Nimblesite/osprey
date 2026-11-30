# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Wire
"""Every byte the sender exchanges with the outside world, as one effect.

`Session`, `Cast` and `Player` never call the runtime directly: they
`perform` a `Wire` operation. `Native` answers each operation with the
compiler's transport builtins ([FFI-TLS-CLIENT], [FFI-FILE-SERVER]), so a program runs its casting
code under `Native(work)`. A test runs the same code under its own handler
instead, which can play a whole Cast device in memory: it sees every frame
the sender writes and decides every byte the sender reads.
"""

__all__ = ["Wire", "Native"]












@effect
class Wire:
    """The sender's I/O. `dial` returns a session handle of at least 1, or a
    negative reason; `write` sends hex bytes and returns 0 or a negative code;
    `read` returns exactly `count` bytes as hex, or "" when they did not
    arrive within `timeout_ms`; `status` says why the last read or write on
    a handle ended (0 ok, 1 timed out, 2 closed, 3 failed, -1 unknown);
    `close` ends a session. `route` is the local address that reaches a host,
    "" if none; `serve` serves a file at `/media`, or a folder's files by
    name, on that address and returns its port or a negative reason;
    `unserve` stops it (0, or -1). `render` turns an audio file into a
    visualiser video as HLS and returns the folder holding `media.m3u8`, ""
    when it cannot ([FFI-MEDIA-RENDER]); `unrender` stops that render and
    deletes the folder (0, or -1)."""
    def dial(host: str, port: int, timeout_ms: int) -> int: ...
    def write(handle: int, hex: str) -> int: ...
    def read(handle: int, count: int, timeout_ms: int) -> str: ...
    def status(handle: int) -> int: ...
    def close(handle: int) -> int: ...
    def route(host: str) -> str: ...
    def serve(path: str, content_type: str, address: str) -> int: ...
    def unserve(port: int) -> int: ...
    def render(audio: str) -> str: ...
    def unrender(folder: str) -> int: ...


@handler(Wire)
class Native:
    """Runs `work` against real devices: TLS sessions, the local routing table
    and the runtime's one-file HTTP server."""
    def dial(host, port, timeout_ms):
        return tlsConnect(host, port, timeout_ms)

    def write(handle, hex):
        return tlsSendHex(handle, hex)

    def read(handle, count, timeout_ms):
        return tlsRecvHex(handle, count, timeout_ms)

    def status(handle):
        return tlsStatus(handle)

    def close(handle):
        return tlsClose(handle)

    def route(host):
        return netLocalAddress(host, 9)

    def serve(path, content_type, address):
        return fileServerStart(path, content_type, address)

    def unserve(port):
        return fileServerStop(port)

    def render(audio):
        return mediaRender(audio)

    def unrender(folder):
        return mediaUnrender(folder)
