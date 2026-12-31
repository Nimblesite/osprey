# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Player
"""A cast a user interface can drive: every call returns at once.

`begin` serves the file, dials the device and asks it to LAUNCH the Default
Media Receiver; nothing waits for the answer. `poll` reads whatever the
device has said since the last call and folds it into the `Player`: the
receiver's transport (then CONNECT and LOAD are sent), the volume, the media
session, the player state, the position, the duration and the playback
rate. `pause`, `play`, `seek`, `volume`, `rate` and `stop` send one
command each; the player shows a change only once the device reports it, so
a user never sees an unconfirmed state. `end` closes the session and stops
serving. `Cast.cast` is this same loop run to the end for a script.

All I/O is `Wire` effects, so a test plays the device in memory.
"""

from chromecast import Media, Protocol, Session

__all__ = ["BEAT_MS", "Player", "idle", "begin", "poll", "elapsed", "pause", "play", "seek", "volume", "rate", "stop", "end"]

BEAT_MS = 5000
"""How often `poll` sends the device a PING, in milliseconds, as the CAST v2 heartbeat expects.

    # Examples
    ```osprey
    def show():
        print(f"a device hears a PING every {BEAT_MS} ms while a player polls it")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    a device hears a PING every 5000 ms while a player polls it
    ```
"""


class Player:
    """One cast. `phase` is `launching` (waiting for the receiver), `loading`
    (LOAD sent, no media status yet), `playing` (media reported, whatever its
    state) or `ended`; `ending` then says how: `DONE <reason>` or an `ERROR`.
    `player_state` is the last player state the device reported, and `lines` the
    STATE lines the last `poll` saw change. `position` was reported at host
    time `heard_at`; `beat_at` is when the last PING went out. `commands` is
    the device's supported-commands bitmask (1 pause, 2 seek)."""
    session: Session.Session
    served: Media.Served
    title: str
    phase: str
    ending: str
    transport: str
    media_session: str
    player_state: str
    lines: list[str]
    position: float
    duration: float
    rate: float
    volume: float
    commands: int
    heard_at: int
    beat_at: int
    request: int


def fresh(session, served, title, phase, now, request) -> Player:
    """A player the device has not reported on yet."""
    return Player(session=session, served=served, title=title, phase=phase, ending="", transport="", media_session="", player_state="", lines=[], position=0.0, duration=0.0, rate=1.0, volume=-1.0, commands=0, heard_at=now, beat_at=now, request=request)


def idle() -> Player:
    """A player with nothing cast: ended, on no session, serving nothing.
    A UI holds one until `begin` returns a live player.

    # Examples
    ```osprey
    def show():
        idle_player = idle()
        print(f"{idle_player.phase} on handle {idle_player.session.handle}, serving port {idle_player.served.port}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ended on handle 0, serving port 0
    ```
"""
    return fresh(Session.Session(handle=0), Media.NOTHING, "", "ended", 0, 0)


def number(text, otherwise):
    """A reported number, or `otherwise` when the device did not report it."""
    return otherwise if text == "" else unwrap_or(parseFloat(text), otherwise)


def launched(session, served, path, now):
    return fresh(session, served, Media.title(path), "launching", now, 3)


def dialed(device, served, path, now):
    """Opens the session and asks for the receiver; stops serving on failure."""
    match Session.open(device.host, device.port):
        case Success(value=session):
            match Session.write(session, "receiver-0", "receiver", Protocol.launch(1)):
                case Success():
                    return Success(value=launched(session, served, path, now))
                case Error(message=failure):
                    _closed = Session.close(session)
                    _stopped = Media.unserve(served)
                    return Error(message=failure)
        case Error(message=failure):
            _stopped = Media.unserve(served)
            return Error(message=failure)


def begin(device, path, now) -> Result[Player, str]:
    """Serves `path` and asks `device` to launch its media receiver. `now` is
    the host clock in milliseconds; `poll` does the rest.

    # Examples
    ```osprey
    from chromecast import Discovery

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class launching:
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
            def close(_handle):
                return 0

        @handler(Wire.Wire)
        class unreachable:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffprobe reports no duration")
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
            def close(_handle):
                return 0

        @handler(Wire.Wire)
        class unopenable:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /missing.mp3: ffprobe reports no duration")
            def serve(_path, _content_type, _address):
                return Error(message="fileServerStart: /missing.mp3: not a file or a folder that can be read")
            def unrender(_folder):
                return 0
            def unserve(_port):
                return 0
            def dial(_host, _port, _timeout_ms):
                return 1
            def write(_handle, _hex):
                return 0
            def close(_handle):
                return 0

        tv = Discovery.Device(name="Living Room", host="192.168.1.20", port=8009)
        started = outcome(launching(lambda: begin(tv, "/Users/me/Music/Blue Monday.mp3", 0)), lambda p: f"{p.phase} {p.title} at {p.served.url} on handle {p.session.handle}")
        phase = lambda p: p.phase
        refused = outcome(unreachable(lambda: begin(tv, "/Users/me/Music/Blue Monday.mp3", 0)), phase)
        missing = outcome(unopenable(lambda: begin(tv, "/missing.mp3", 0)), phase)
        print(f"{started}\\n{refused}\\n{missing}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ok launching Blue Monday at http://192.168.1.20:5123/media on handle 1
    error 192.168.1.20:8009: connection refused or timed out
    error Cannot share missing.mp3: not a file or a folder that can be read
    ```
"""
    match Media.media_url(path, device.host):
        case Success(value=served):
            return dialed(device, served, path, now)
        case Error(message=failure):
            return Error(message=failure)


def loading(player, transport) -> Result[Player, str]:
    """CONNECTs to the receiver's transport and LOADs the served file."""
    match Session.write(player.session, transport, "tp.connection", Protocol.connect()):
        case Success():
            match Session.write(player.session, transport, "media", Protocol.load(player.served.url, player.served.content_type, player.title, 2)):
                case Success():
                    return Success(value=update(player, phase="loading", transport=transport))
                case Error(message=failure):
                    return Error(message=failure)
        case Error(message=failure):
            return Error(message=failure)


def ended(player, ending):
    return update(player, phase="ended", ending=ending)


def receiver(player, reading, payload):
    """A receiver message while launching: the transport, or a launch error."""
    step = Protocol.launch_step(reading, payload)
    if step.kind == "error":
        return Success(value=ended(player, "ERROR " + step.value))
    elif step.kind == "ready":
        return loading(player, step.value)
    else:
        return Success(value=player)


def reported(player, reading, now) -> Player:
    """A media status folded in: state, lines, position and how it ended."""
    step = Protocol.media_step(reading, player.player_state)
    heard = update(player, phase="playing", player_state=step.last, lines=listConcat(player.lines, step.lines), heard_at=now)
    facts = update(heard, media_session=reading.media_session if reading.media_session != "" else player.media_session, position=number(reading.position, player.position), duration=number(reading.duration, player.duration), rate=number(reading.rate, player.rate), commands=unwrap_or(floatToInt(number(reading.commands, toFloat(player.commands))), player.commands))
    if step.end == "ERROR":
        return ended(facts, "ERROR the device refused the media")
    elif step.end != "":
        return ended(facts, step.end)
    else:
        return facts


def heard(player, message, now):
    """One message from the device folded into the player."""
    reading = Protocol.read(message.payload)
    tuned = update(player, volume=number(reading.volume, player.volume))
    if tuned.phase == "ended":
        return Success(value=tuned)
    elif tuned.phase == "launching":
        return receiver(tuned, reading, message.payload)
    else:
        return Success(value=reported(tuned, reading, now)) if reading.kind != "RECEIVER_STATUS" else Success(value=tuned)


def folded(player, messages, i, now):
    match listGet(messages, i):
        case Success(value=message):
            match heard(player, message, now):
                case Success(value=next):
                    return folded(next, messages, i + 1, now)
                case Error(message=failure):
                    return Error(message=failure)
        case Error:
            return Success(value=player)


def beat(player, now) -> Result[Player, str]:
    """A PING when `BEAT_MS` have passed since the last one."""
    if now - player.beat_at < BEAT_MS:
        return Success(value=player)
    else:
        match Session.write(player.session, "receiver-0", "tp.heartbeat", Protocol.ping()):
            case Success():
                return Success(value=update(player, beat_at=now))
            case Error(message=failure):
                return Error(message=failure)


def poll(player, now, wait_ms) -> Result[Player, str]:
    """The player after everything the device said within `wait_ms` (at least
    1); `lines` holds only this poll's STATE lines. An `Error` means the
    connection is lost: the device may still be playing.

    # Examples
    ```osprey
    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class quiet:
            def write(_handle, _hex):
                print("the device gets a PING")
                return 0
            def read(_handle, _count, _timeout_ms):
                return Error(message="tlsRecvHex: handle: the bytes did not arrive in time")
            def status(_handle):
                return 1

        @handler(Wire.Wire)
        class hung_up:
            def write(_handle, _hex):
                return 0
            def read(_handle, _count, _timeout_ms):
                return Error(message="tlsRecvHex: handle: the bytes did not arrive in time")
            def status(_handle):
                return 2

        fresh = outcome(quiet(lambda: poll(idle(), 100000, 16)), lambda p: f"{p.phase} lines {toString(p.lines)} beat {p.beat_at}")
        phase = lambda p: p.phase
        lost = outcome(hung_up(lambda: poll(idle(), 0, 16)), phase)
        print(f"{fresh}\\n{lost}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets a PING
    ok ended lines [] beat 100000
    error device closed the connection
    ```
"""
    match Session.poll(player.session, wait_ms):
        case Success(value=messages):
            match folded(update(player, lines=[]), messages, 0, now):
                case Success(value=next):
                    return beat(next, now)
                case Error(message=failure):
                    return Error(message=failure)
        case Error(message=failure):
            return Error(message=failure)


def elapsed(player, now):
    """The position now, in seconds: the last report, advanced at the
    reported rate while playing and held at the duration.

    # Examples
    ```osprey
    def show():
        playing = update(idle(), phase="playing", player_state="PLAYING", position=10.0, duration=180.0, rate=1.0)
        paused = update(playing, player_state="PAUSED")
        unbounded = update(playing, duration=0.0)
        print(f"{elapsed(playing, 500)} {elapsed(playing, 600000)} {elapsed(paused, 5000)} {elapsed(unbounded, 2000)} {elapsed(idle(), 9000)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    10.5 180.0 10.0 12.0 0.0
    ```
"""
    since = toFloat(now - player.heard_at) / 1000.0 * player.rate if player.player_state == "PLAYING" else 0.0
    moved = player.position + since
    return moved if player.duration <= 0.0 or moved < player.duration else player.duration


def attempt(player, written) -> Result[Player, str]:
    """A write the device accepted bumps the request counter; a refusal is the
    caller's error."""
    match written:
        case Success():
            return Success(value=update(player, request=player.request + 1))
        case Error(message=failure):
            return Error(message=failure)


def commanded(player, payload):
    """Sends one media command for the loaded media."""
    if player.media_session == "":
        return Error(message="nothing is playing yet")
    else:
        return attempt(player, Session.write(player.session, player.transport, "media", payload))


def command(player, kind, extra):
    """One media command of `kind` for the loaded media, `extra` being its body."""
    return commanded(player, Protocol.media(kind, player.media_session, extra, player.request))


def pause(player) -> Result[Player, str]:
    """Asks the device to pause.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        phase = lambda p: p.phase
        sent = outcome(recording(lambda: pause(update(idle(), transport="web-7", media_session="1", request=3))), lambda p: f"request {p.request}")
        unloaded = outcome(recording(lambda: pause(idle())), phase)
        print(f"{sent}\\n{unloaded}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "PAUSE", "mediaSessionId": 1, "requestId": 3}
    ok request 4
    error nothing is playing yet
    ```
"""
    return command(player, "PAUSE", "")


def play(player) -> Result[Player, str]:
    """Asks the device to play from where it paused.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        phase = lambda p: p.phase
        sent = outcome(recording(lambda: play(update(idle(), transport="web-7", media_session="1", request=3))), lambda p: f"request {p.request}")
        unloaded = outcome(recording(lambda: play(idle())), phase)
        print(f"{sent}\\n{unloaded}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "PLAY", "mediaSessionId": 1, "requestId": 3}
    ok request 4
    error nothing is playing yet
    ```
"""
    return command(player, "PLAY", "")


def seek(player, seconds) -> Result[Player, str]:
    """Asks the device to play from `seconds`.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        phase = lambda p: p.phase
        sent = outcome(recording(lambda: seek(update(idle(), transport="web-7", media_session="1", request=3), 30.5)), lambda p: f"request {p.request}")
        unloaded = outcome(recording(lambda: seek(idle(), 30.5)), phase)
        print(f"{sent}\\n{unloaded}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "SEEK", "mediaSessionId": 1, "currentTime": 30.5, "requestId": 3}
    ok request 4
    error nothing is playing yet
    ```
"""
    return command(player, "SEEK", f"\"currentTime\": {seconds}")


def rate(player, speed) -> Result[Player, str]:
    """Asks the device to play at `speed` (1.0 is normal); the player's
    `rate` changes only if the device reports it.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        phase = lambda p: p.phase
        sent = outcome(recording(lambda: rate(update(idle(), transport="web-7", media_session="1", request=3), 1.5)), lambda p: f"request {p.request}")
        unloaded = outcome(recording(lambda: rate(idle(), 1.5)), phase)
        print(f"{sent}\\n{unloaded}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "SET_PLAYBACK_RATE", "mediaSessionId": 1, "playbackRate": 1.5, "requestId": 3}
    ok request 4
    error nothing is playing yet
    ```
"""
    return command(player, "SET_PLAYBACK_RATE", f"\"playbackRate\": {speed}")


def stop(player) -> Result[Player, str]:
    """Asks the device to stop; it then reports IDLE, which ends the cast.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        phase = lambda p: p.phase
        sent = outcome(recording(lambda: stop(update(idle(), transport="web-7", media_session="1", request=3))), lambda p: f"request {p.request}")
        unloaded = outcome(recording(lambda: stop(idle())), phase)
        print(f"{sent}\\n{unloaded}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "STOP", "mediaSessionId": 1, "requestId": 3}
    ok request 4
    error nothing is playing yet
    ```
"""
    return command(player, "STOP", "")


def volume(player, level) -> Result[Player, str]:
    """Asks the receiver to set its volume, from 0 to 1.

    # Examples
    ```osprey
    from chromecast import Protocol

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class recording:
            def write(_handle, hex):
                print(f"the device gets {Protocol.parse(drop(hex, 8)).payload}")
                return 0

        louder = outcome(recording(lambda: volume(update(idle(), transport="web-7", media_session="1", request=3), 0.25)), lambda p: f"request {p.request}")
        print(f"{louder}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    the device gets {"type": "SET_VOLUME", "volume": {"level": 0.25}, "requestId": 3}
    ok request 4
    ```
"""
    return attempt(player, Session.write(player.session, "receiver-0", "receiver", Protocol.set_volume(level, player.request)))


def end(player):
    """Closes the session and stops serving the file; the device keeps
    playing whatever it has buffered unless it was stopped first.

    # Examples
    ```osprey
    from chromecast import Media
    from chromecast import Session

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        @handler(Wire.Wire)
        class lab:
            def route(host):
                return host
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0
            def unserve(port):
                return Success(value=0) if port >= 1 else Error(message="fileServerStop: port: no server runs on that port")
            def dial(_host, _port, _timeout_ms):
                return 1
            def write(_handle, _hex):
                return 0
            def close(_handle):
                return 0

        live = update(update(idle(), transport="web-7", media_session="1", request=3), served=Media.Served(url="http://192.168.1.20:5123/media", port=5123, folder="", content_type="audio/mpeg", without_video=""), session=Session.Session(handle=1))
        ended = lab(lambda: end(live))
        nothing = lab(lambda: end(idle()))
        print(f"{ended} {nothing}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    Success(0) Error(fileServerStop: port: no server runs on that port)
    ```
"""
    closed = Session.close(player.session)
    stopped = Media.unserve(player.served)
    return andThen(closed, lambda _code: stopped)
