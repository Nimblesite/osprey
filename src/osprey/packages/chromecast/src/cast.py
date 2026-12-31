# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Cast
"""Casting from a script: the reference sender's `cast`, `--status` and `--stop`.

`cast` runs a `Player` to the end, handing each `STATE` line to a callback,
and returns how playback ended. A user interface drives `Player` itself.
`status` and `stop_all` ask the receiver once over a short session. Run them
under `Wire.Native` to reach real devices.
"""

from typing import Callable

from chromecast import Player, Protocol, Session

__all__ = ["cast", "status", "stop_all"]


def played(player, now, report):
    """Polls until playback ends, reporting each STATE line. A quiet second
    counts as a second on the heartbeat clock."""
    match Player.poll(player, now, 1000):
        case Error(message=failure):
            return Error(message=failure)
        case Success(value=next):
            forEachList(next.lines, report)
            if next.phase != "ended":
                return played(next, now + 1000, report)
            elif startsWith(next.ending, "ERROR"):
                return Error(message=next.ending)
            else:
                return Success(value=next.ending)


def cast(device, path, report: Callable[[str], None]) -> Result[str, str]:
    """Casts `path` to `device`, reporting each STATE line, and returns how
    playback ended (`DONE FINISHED`, `DONE CANCELLED`, ...). When the
    visualiser video cannot be made, the first line reported is `AUDIO ONLY`
    and the reason.

    # Examples
    ```osprey
    from chromecast import Protocol
    from chromecast import Discovery

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        frame = Protocol.frame("sender-0", "receiver", '{"requestId":1,"status":{"applications":[{"appId":"CC1AD845","displayName":"Default Media Receiver","sessionId":"7E0C-1F2A","transportId":"web-7"}],"volume":{"level":0.35,"muted":false}},"type":"RECEIVER_STATUS"}')

        @handler(Wire.Wire)
        class hung_up:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return 1
            def write(_handle, _hex):
                return 0
            def read(_handle, _count, _timeout_ms):
                return Error(message="tlsRecvHex: handle: the bytes did not arrive in time")
            def status(_handle):
                return 2
            def close(_handle):
                return 0

        @handler(Wire.Wire)
        class unreachable:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return Error(message="tlsConnect: 192.168.1.20: connection refused or timed out")
            def write(_handle, _hex):
                return 0
            def read(_handle, count, _timeout_ms):
                return take(frame, 8) if count == 4 else drop(frame, 8)
            def status(_handle):
                return 0
            def close(_handle):
                return 0

        tv = Discovery.Device(name="Living Room", host="192.168.1.20", port=8009)
        lines = lambda line: print(line)
        shown = lambda ending: ending
        dropped = outcome(hung_up(lambda: cast(tv, "/Users/me/Music/Blue Monday.mp3", lines)), shown)
        refused = outcome(unreachable(lambda: cast(tv, "/Users/me/Music/Blue Monday.mp3", lines)), shown)
        print(f"{dropped}\\n{refused}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    AUDIO ONLY mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH
    error device closed the connection
    error 192.168.1.20:8009: connection refused or timed out
    ```
"""
    match Player.begin(device, path, 0):
        case Error(message=failure):
            return Error(message=failure)
        case Success(value=player):
            _told = report(f"AUDIO ONLY {player.served.without_video}") if player.served.without_video != "" else ()
            outcome = played(player, 0, report)
            _finished = Player.end(player)
            return outcome


def replied(session, request):
    """Sends one receiver request on an open session and reads the reply."""
    match Session.write(session, "receiver-0", "receiver", request):
        case Error(message=failure):
            return Error(message=failure)
        case Success():
            match Session.receive(session, Session.QUIET_MS):
                case Success(value=message):
                    return Success(value=Protocol.read(message.payload))
                case Error(message=failure):
                    return Error(message=failure)


def asked(device, request):
    """Opens a session, sends one receiver request and reads the reply."""
    match Session.open(device.host, device.port):
        case Error(message=failure):
            return Error(message=failure)
        case Success(value=session):
            reply = replied(session, request)
            _closed = Session.close(session)
            return reply


def status(device) -> Result[str, str]:
    """The device's volume level, as the receiver reports it.

    # Examples
    ```osprey
    from chromecast import Protocol
    from chromecast import Discovery

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def same(text):
        return text

    def show():
        frame = Protocol.frame("sender-0", "receiver", '{"requestId":1,"status":{"applications":[{"appId":"CC1AD845","displayName":"Default Media Receiver","sessionId":"7E0C-1F2A","transportId":"web-7"}],"volume":{"level":0.35,"muted":false}},"type":"RECEIVER_STATUS"}')

        @handler(Wire.Wire)
        class talking:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return 1
            def write(_handle, _hex):
                return 0
            def read(_handle, count, _timeout_ms):
                return take(frame, 8) if count == 4 else drop(frame, 8)
            def status(_handle):
                return 0
            def close(_handle):
                return 0

        @handler(Wire.Wire)
        class refusing:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return Error(message="tlsConnect: 192.168.1.20: connection refused or timed out")
            def write(_handle, _hex):
                return 0
            def read(_handle, count, _timeout_ms):
                return take(frame, 8) if count == 4 else drop(frame, 8)
            def status(_handle):
                return 0
            def close(_handle):
                return 0

        tv = Discovery.Device(name="Living Room", host="192.168.1.20", port=8009)
        level = outcome(talking(lambda: status(tv)), same)
        refused = outcome(refusing(lambda: status(tv)), same)
        print(f"{level}\\n{refused}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ok 0.35
    error 192.168.1.20:8009: connection refused or timed out
    ```
"""
    match asked(device, Protocol.get_status(1)):
        case Success(value=reading):
            return Success(value=reading.volume)
        case Error(message=failure):
            return Error(message=failure)


def stopped_one(session, id):
    """Whether the STOP for one application session was written."""
    match Session.write(session, "receiver-0", "receiver", Protocol.stop(id, 2)):
        case Success():
            return True
        case Error:
            return False


def stopped_sessions(device, sessions):
    """STOPs each listed application session over one connection and returns
    the ids whose STOP was written."""
    match Session.open(device.host, device.port):
        case Error(message=failure):
            return Error(message=failure)
        case Success(value=session):
            written = filterList(sessions, lambda id: stopped_one(session, id))
            _closed = Session.close(session)
            return Success(value=written)


def stop_all(device) -> Result[list[str], str]:
    """Stops every application running on the device; returns the session ids.

    # Examples
    ```osprey
    from chromecast import Protocol
    from chromecast import Discovery

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        frame = Protocol.frame("sender-0", "receiver", '{"requestId":1,"status":{"applications":[{"appId":"CC1AD845","displayName":"Default Media Receiver","sessionId":"7E0C-1F2A","transportId":"web-7"}],"volume":{"level":0.35,"muted":false}},"type":"RECEIVER_STATUS"}')

        @handler(Wire.Wire)
        class talking:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return 1
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0
            def read(_handle, count, _timeout_ms):
                return take(frame, 8) if count == 4 else drop(frame, 8)
            def status(_handle):
                return 0
            def close(_handle):
                return 0

        @handler(Wire.Wire)
        class refusing:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return Error(message="tlsConnect: 192.168.1.20: connection refused or timed out")
            def write(_handle, _hex):
                return 0
            def read(_handle, count, _timeout_ms):
                return take(frame, 8) if count == 4 else drop(frame, 8)
            def status(_handle):
                return 0
            def close(_handle):
                return 0

        tv = Discovery.Device(name="Living Room", host="192.168.1.20", port=8009)
        listed = lambda ids: toString(ids)
        stopped = outcome(talking(lambda: stop_all(tv)), listed)
        refused = outcome(refusing(lambda: stop_all(tv)), listed)
        print(f"{stopped}\\n{refused}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "CONNECT"}
    the device gets {"type": "GET_STATUS", "requestId": 1}
    the device gets {"type": "CONNECT"}
    the device gets {"type": "STOP", "sessionId": "7E0C-1F2A", "requestId": 2}
    ok ["7E0C-1F2A"]
    error 192.168.1.20:8009: connection refused or timed out
    ```
"""
    match asked(device, Protocol.get_status(1)):
        case Success(value=reading):
            return stopped_sessions(device, reading.sessions)
        case Error(message=failure):
            return Error(message=failure)
