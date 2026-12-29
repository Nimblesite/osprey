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

__all__ = ["Wire", "Native", "reason_of"]


def reason_of(failure):
    """The reason at the end of a runtime failure, without the call and the
    subject before it.

    # Examples
    ```osprey
    print(reason_of("tlsConnect: 192.168.1.20: host does not resolve"))
    ```
    ```output
    host does not resolve
    ```
    """
    parts = unwrap_or(split(failure, ": "), [failure])
    return unwrap_or(listGet(listReverse(parts), 0), failure)


@effect
class Wire:
    """The sender's I/O. Every operation that can fail answers a `Result` whose
    `Error` names the reason. `dial` returns a session handle of at least 1;
    `write` sends hex bytes and returns 0; `read` returns exactly `count` bytes
    as hex, and fails when they did not arrive within `timeout_ms`; `status`
    says why the last read or write on a handle ended (0 ok, 1 timed out,
    2 closed, 3 failed); `close` ends a session. `route` is the local address
    that reaches a host; `serve` serves a file at `/media`, or a folder's files
    by name, on that address and returns its port; `unserve` stops it. `render`
    turns an audio file into a visualiser video as HLS and returns the folder
    holding `media.m3u8` ([FFI-MEDIA-RENDER]); `unrender` stops that render and
    deletes the folder."""
    def dial(host: str, port: int, timeout_ms: int) -> Result[int, str]:
        """Dials `host` on `port` for a TLS session, giving up after `timeout_ms`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def dial(host, _port, _timeout_ms):
                    return Success(value=1) if host == "192.168.1.20" else Error(message="host does not resolve")

            tv = lab(lambda: perform(Wire.dial("192.168.1.20", 8009, 10000)))
            gone = lab(lambda: perform(Wire.dial("no-such-host.invalid", 8009, 10000)))
            print(f"{tv} {gone}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(1) Error(host does not resolve)
        ```
        """
        ...

    def write(handle: int, hex: str) -> Result[int, str]:
        """Sends the bytes `hex` spells on session `handle`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def write(handle, hex):
                    print(f"sending {hex}")
                    return Success(value=0) if handle == 1 else Error(message="no session with that handle")

            sent = lab(lambda: perform(Wire.write(1, "0800")))
            refused = lab(lambda: perform(Wire.write(9, "0800")))
            print(f"{sent} {refused}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        sending 0800
        sending 0800
        Success(0) Error(no session with that handle)
        ```
        """
        ...

    def read(handle: int, count: int, timeout_ms: int) -> Result[str, str]:
        """Reads exactly `count` bytes on session `handle`, waiting at most `timeout_ms`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def read(handle, count, _timeout_ms):
                    return Success(value=take("00000055", 2 * count)) if handle == 1 else Error(message="the bytes did not arrive in time")

                def status(handle):
                    return 0 if handle == 1 else 1

            header = lab(lambda: perform(Wire.read(1, 4, 1000)))
            late = lab(lambda: perform(Wire.read(9, 4, 1000)))
            why = lab(lambda: perform(Wire.status(9)))
            print(f"{header} {late} {why}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(00000055) Error(the bytes did not arrive in time) Success(1)
        ```
        """
        ...

    def status(handle: int) -> Result[int, str]:
        """Why the last read or write on `handle` ended.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def status(handle):
                    return Success(value=handle) if handle < 4 else Error(message="no session with that handle")

            ok = lab(lambda: perform(Wire.status(0)))
            closed = lab(lambda: perform(Wire.status(2)))
            unknown = lab(lambda: perform(Wire.status(99)))
            print(f"{ok} {closed} {unknown}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(0) Success(2) Error(no session with that handle)
        ```
        """
        ...

    def close(handle: int) -> Result[int, str]:
        """Ends session `handle`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def close(handle):
                    return Success(value=0) if handle >= 1 else Error(message="no session with that handle")

            closed = lab(lambda: perform(Wire.close(1)))
            stale = lab(lambda: perform(Wire.close(0)))
            print(f"{closed} {stale}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(0) Error(no session with that handle)
        ```
        """
        ...

    def route(host: str) -> Result[str, str]:
        """The local address that reaches `host`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def route(host):
                    return Error(message="no local address routes to the host") if host == "10.0.0.5" else Success(value="192.168.1.20")

            tv = lab(lambda: perform(Wire.route("192.168.1.20")))
            remote = lab(lambda: perform(Wire.route("10.0.0.5")))
            print(f"{tv} {remote}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(192.168.1.20) Error(no local address routes to the host)
        ```
        """
        ...

    def serve(path: str, content_type: str, address: str) -> Result[int, str]:
        """Serves `path` as `content_type` on `address`; the port, or why not.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def serve(path, content_type, address):
                    print(f"sharing [{path}] as {content_type} on {address}")
                    return Success(value=5123) if path != "" else Error(message="not a file or a folder that can be read")

            song = lab(lambda: perform(Wire.serve("/Users/me/Music/Blue Monday.mp3", "audio/mpeg", "192.168.1.20")))
            nothing = lab(lambda: perform(Wire.serve("", "audio/mpeg", "192.168.1.20")))
            print(f"{song} {nothing}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        sharing [/Users/me/Music/Blue Monday.mp3] as audio/mpeg on 192.168.1.20
        sharing [] as audio/mpeg on 192.168.1.20
        Success(5123) Error(not a file or a folder that can be read)
        ```
        """
        ...

    def unserve(port: int) -> Result[int, str]:
        """Stops the server on `port`.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def unserve(port):
                    return Success(value=0) if port == 5123 else Error(message="no server runs on that port")

            stopped = lab(lambda: perform(Wire.unserve(5123)))
            stale = lab(lambda: perform(Wire.unserve(0)))
            print(f"{stopped} {stale}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(0) Error(no server runs on that port)
        ```
        """
        ...

    def render(audio: str) -> Result[str, str]:
        """Turns `audio` into a visualiser video; the folder holding `media.m3u8`, or why not.

        # Examples
        ```osprey
        def told(rendered):
            match rendered:
                case Success(value=folder):
                    return "ok " + folder
                case Error(message=reason):
                    return "error " + reason

        def show():
            @handler(Wire)
            class lab:
                def render(audio):
                    return Success(value="/tmp/render-1") if audio != "/silence.mp3" else Error(message="mediaRender: /silence.mp3: ffprobe reports no duration")

            song = lab(lambda: perform(Wire.render("/Users/me/Music/Blue Monday.mp3")))
            silence = lab(lambda: perform(Wire.render("/silence.mp3")))
            print(f"{told(song)}\\n{told(silence)}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        ok /tmp/render-1
        error mediaRender: /silence.mp3: ffprobe reports no duration
        ```
        """
        ...

    def unrender(folder: str) -> Result[int, str]:
        """Stops the render in `folder` and deletes it.

        # Examples
        ```osprey
        def show():
            @handler(Wire)
            class lab:
                def unrender(folder):
                    return Success(value=0) if folder != "" else Error(message="no render in that folder")

            dropped = lab(lambda: perform(Wire.unrender("/tmp/render-1")))
            stale = lab(lambda: perform(Wire.unrender("")))
            print(f"{dropped} {stale}")
        match attempt(show):
            case Success(_):
                pass
            case Error(message=e):
                print(e)
        ```
        ```output
        Success(0) Error(no render in that folder)
        ```
        """
        ...


@handler(Wire)
class Native:
    """Runs `work` against real devices: TLS sessions, the local routing table
    and the runtime's one-file HTTP server.

    # Examples
    ```osprey native
    from chromecast import Cast, Discovery

    def ended(result):
        match result:
            case Success(value=ending):
                print(f"ended {ending}")
            case Error(message=failure):
                print(failure)

    def report(line):
        print(f"STATE {line}")

    living = Discovery.Device(name="Living Room", host="living-room.local", port=8009)
    match attempt(lambda: ended(Native(lambda: Cast.cast(living, "/Users/me/Music/Blue Monday.mp3", report)))):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
"""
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
