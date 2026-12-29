# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Protocol
"""The CAST v2 wire protocol: protobuf framing and the JSON messages.

A frame is a big-endian 32-bit length followed by one `CastMessage`:
protocol version 0, `sender-0` as the source, a destination id, a namespace,
payload type 0 and a UTF-8 JSON payload. `frame` builds that as hex and
`parse` reads it back, exactly as the reference sender's `frame` and `parse`
do. The message builders write the same JSON text the reference's
`json.dumps` writes, so the frames are byte-identical. `read` turns a
received payload into the few facts the sender acts on, and `launch_step`
and `media_step` are the reference loops' decisions, one message at a time.
"""

from chromecast import Hex

__all__ = [
    "APP", "NS", "Message", "Reading", "Step", "MediaStep", "varint", "read_varint", "frame",
    "frame_length", "parse", "quote", "connect", "ping", "pong", "launch", "get_status", "stop",
    "load", "media", "set_volume", "read", "launch_step", "media_step",
]

APP = "CC1AD845"
"""The application id of Google's Default Media Receiver, which plays a media URL.

    # Examples
    ```osprey
    def show():
        print(f"LAUNCH {APP} asks the receiver to start it on {NS}receiver")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    LAUNCH CC1AD845 asks the receiver to start it on urn:x-cast:com.google.cast.receiver
    ```
"""
NS = "urn:x-cast:com.google.cast."
"""The prefix every CAST v2 namespace shares.

    # Examples
    ```osprey
    def show():
        print(f"{NS}tp.heartbeat {NS}media")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    urn:x-cast:com.google.cast.tp.heartbeat urn:x-cast:com.google.cast.media
    ```
"""
FINISHED = ["FINISHED", "ERROR", "CANCELLED", "INTERRUPTED"]
REQUEST_ID = ", \"requestId\": "
"""The JSON member every request closes with, before its integer id."""


class Message:
    """One parsed frame: its full namespace and its JSON payload text."""
    namespace: str
    payload: str


class Varint:
    """A decoded varint and the byte index just past it."""
    value: int
    next: int


class Reading:
    """What the sender needs from a received payload: the message type, the
    Default Media Receiver's transport id (when its application is listed),
    every listed session id, the volume level as text, and each media
    status's player state with its idle reason. From the first media status
    it also keeps the media session id, the position, the duration, the
    playback rate and the supported-commands bitmask, each as text ("" when
    absent)."""
    kind: str
    transport_id: str
    sessions: list[str]
    volume: str
    states: list[str]
    idle_reasons: list[str]
    media_session: str
    position: str
    duration: str
    rate: str
    commands: str


class Step:
    """A launch decision: `error` with the message, `ready` with the transport
    id, or `wait`."""
    kind: str
    value: str


class MediaStep:
    """A media decision: the `STATE` lines a message adds, the last state seen
    afterwards, and how the session ended (`DONE <reason>`, `ERROR`, or "")."""
    lines: list[str]
    last: str
    end: str


def varint(n):
    """The base-128 varint of a non-negative integer, as hex.

    # Examples
    ```osprey
    def show():
        print(f"{varint(0)} {varint(127)} {varint(300)} {varint(16384)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    00 7f ac02 808001
    ```
"""
    return varint_step(n, 0)


def varint_step(n, step):
    """At most ten base-128 digits encode every 64-bit integer."""
    low = bitAnd(n, 127)
    rest = shiftRightLogical(n, 7)
    if step < 9:
        if rest == 0:
            return Hex.byte_hex(low)
        else:
            return Hex.byte_hex(bitOr(low, 128)) + varint_step(rest, wrapAdd(step, 1))
    else:
        return Hex.byte_hex(low)


def read_varint(hex, i) -> Varint:
    """The varint starting at byte `i` of a hex text.

    # Examples
    ```osprey
    def show():
        first = read_varint("ac02", 0)
        middle = read_varint("808001", 1)
        print(f"{first.value} ends at byte {first.next}; {middle.value} ends at byte {middle.next}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    300 ends at byte 2; 128 ends at byte 3
    ```
"""
    return read_varint_from(hex, i, Hex.byte_count(hex), 0, 0)


def read_varint_from(hex, i, n, acc, shift) -> Varint:
    """Bytes past the end of `hex` end the varint, so the walk stops at `n`."""
    if i < n:
        b = Hex.byte_at(hex, i)
        value = bitOr(acc, shiftLeft(bitAnd(b, 127), shift))
        if bitAnd(b, 128) == 0:
            return Varint(value=value, next=i + 1)
        else:
            return read_varint_from(hex, wrapAdd(i, 1), n, value, shift + 7)
    else:
        return Varint(value=acc, next=i + 1)


def field(number, text):
    """A length-delimited protobuf field: tag, byte length, UTF-8 bytes."""
    return Hex.byte_hex(bitOr(shiftLeft(number, 3), 2)) + varint(length(text)) + Hex.of_text(text)


def int32_hex(n):
    """A big-endian 32-bit length prefix."""
    bytes = [shiftRightLogical(n, 24), shiftRightLogical(n, 16), shiftRightLogical(n, 8), n]
    return foldList(bytes, "", lambda acc, b: acc + Hex.byte_hex(bitAnd(b, 255)))


def frame(dst, ns, payload):
    """A complete frame for `payload` to `dst` in the `ns` namespace, as hex.

    # Examples
    ```osprey
    from chromecast import Hex

    def show():
        hex = frame("receiver-0", "tp.connection", connect())
        print(f"{take(hex, 8)} announces {Hex.byte_count(hex) - 4} body bytes of {Hex.byte_count(hex)} in all")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    00000059 announces 89 body bytes of 93 in all
    ```
"""
    body = "0800" + field(2, "sender-0") + field(3, dst) + field(4, NS + ns) + "2800" + field(6, payload)
    return int32_hex(Hex.byte_count(body)) + body


def frame_length(header):
    """The body length a 4-byte frame header announces.

    # Examples
    ```osprey
    def show():
        header = take(frame("receiver-0", "tp.heartbeat", ping()), 8)
        print(f"{header} {frame_length(header)} {frame_length("00000000")}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    00000055 85 0
    ```
"""
    return foldList(range_bytes(header, 4), 0, lambda acc, b: acc * 256 + b)


def range_bytes(hex, n):
    """The first `n` bytes of a hex text."""
    return toList(map(range(0, n), lambda i: Hex.byte_at(hex, i)))


def parse(body) -> Message:
    """The namespace and payload of a frame body (the bytes after the length).

    # Examples
    ```osprey
    def show():
        message = parse(drop(frame("receiver-0", "receiver", launch(1)), 8))
        print(f"[{message.namespace}] {message.payload} [{parse("").namespace}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [urn:x-cast:com.google.cast.receiver] {"type": "LAUNCH", "appId": "CC1AD845", "requestId": 1} []
    ```
"""
    return parse_fields(body, 0, Hex.byte_count(body), 0, Message(namespace="", payload=""))


def parse_fields(body, i, n, fields, message) -> Message:
    """Every field takes at least one byte, so at most `n` fields are read."""
    if fields < n:
        if i >= n:
            return message
        else:
            key = read_varint(body, i)
            if bitAnd(key.value, 7) == 0:
                return parse_fields(body, read_varint(body, key.next).next, n, wrapAdd(fields, 1), message)
            else:
                size = read_varint(body, key.next)
                if size.value < 0 or size.value > n - size.next:
                    return message
                else:
                    end = size.next + size.value
                    text = Hex.to_text(unwrap_or(substring(body, 2 * size.next, 2 * end), ""))
                    return parse_fields(body, end, n, wrapAdd(fields, 1), keep(message, shiftRightLogical(key.value, 3), text))
    else:
        return message


def keep(message, number, text):
    """A message with field 4 (namespace) or 6 (payload) filled in."""
    if number == 4:
        return update(message, namespace=text)
    elif number == 6:
        return update(message, payload=text)
    else:
        return message


def escaped(cp):
    """A code point as `json.dumps` writes it: escapes for `"`, `\\`, the
    short controls, `\\u00XX` for other controls and `\\uXXXX` (surrogate
    pairs above U+FFFF) for everything outside ASCII."""
    if cp == 34:
        return "\\\""
    elif cp == 92:
        return "\\\\"
    elif cp == 10:
        return "\\n"
    elif cp == 13:
        return "\\r"
    elif cp == 9:
        return "\\t"
    elif cp == 8:
        return "\\b"
    elif cp == 12:
        return "\\f"
    elif cp < 32 or cp > 126:
        return unicode_escape(cp)
    else:
        return unwrap_or(fromCodePoint(cp), "")


def hex_u16(unit):
    """One UTF-16 code unit as `\\uXXXX`."""
    return "\\u" + Hex.byte_hex(shiftRightLogical(unit, 8)) + Hex.byte_hex(bitAnd(unit, 255))


def unicode_escape(cp):
    """`\\uXXXX`, or a surrogate pair for a code point above U+FFFF."""
    if cp > 65535:
        rest = cp - 65536
        return hex_u16(55296 + shiftRightLogical(rest, 10)) + hex_u16(56320 + bitAnd(rest, 1023))
    else:
        return hex_u16(cp)


def quote(text):
    """`text` as a JSON string literal, spelled as `json.dumps` spells it.

    # Examples
    ```osprey
    def show():
        print(f"{quote("Say \\"hi\\" \\\\ bye")}\\n{quote("Café ☕")}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    "Say \\"hi\\" \\\\ bye"
    "Caf\\u00e9 \\u2615"
    ```
"""
    return "\"" + foldList(Hex.code_points(text), "", lambda acc, cp: acc + escaped(cp)) + "\""


def connect():
    """The CONNECT payload of the `tp.connection` namespace.

    # Examples
    ```osprey
    def show():
        print(connect())
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "CONNECT"}
    ```
"""
    return "{\"type\": \"CONNECT\"}"


def ping():
    """The PING heartbeat payload.

    # Examples
    ```osprey
    def show():
        print(ping())
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "PING"}
    ```
"""
    return "{\"type\": \"PING\"}"


def pong():
    """The PONG heartbeat payload.

    # Examples
    ```osprey
    def show():
        print(pong())
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "PONG"}
    ```
"""
    return "{\"type\": \"PONG\"}"


def launch(request_id):
    """LAUNCH the Default Media Receiver.

    # Examples
    ```osprey
    def show():
        print(launch(1))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "LAUNCH", "appId": "CC1AD845", "requestId": 1}
    ```
"""
    return "{\"type\": \"LAUNCH\", \"appId\": " + quote(APP) + REQUEST_ID + toString(request_id) + "}"


def get_status(request_id):
    """Ask the receiver for its status.

    # Examples
    ```osprey
    def show():
        print(get_status(1))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "GET_STATUS", "requestId": 1}
    ```
"""
    return "{\"type\": \"GET_STATUS\", \"requestId\": " + toString(request_id) + "}"


def stop(session_id, request_id):
    """STOP one running application session.

    # Examples
    ```osprey
    def show():
        print(stop("7E0C-1F2A", 2))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "STOP", "sessionId": "7E0C-1F2A", "requestId": 2}
    ```
"""
    return "{\"type\": \"STOP\", \"sessionId\": " + quote(session_id) + REQUEST_ID + toString(request_id) + "}"


def load(url, content_type, title, request_id):
    """LOAD a buffered stream of `content_type` and start playing it from the top.

    # Examples
    ```osprey
    def show():
        print(load("http://192.168.1.20:5123/media", "audio/mpeg", "Blue Monday", 2))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "LOAD", "requestId": 2, "autoplay": true, "currentTime": 0, "media": {"contentId": "http://192.168.1.20:5123/media", "contentType": "audio/mpeg", "streamType": "BUFFERED", "metadata": {"metadataType": 3, "title": "Blue Monday"}}}
    ```
"""
    media = "{\"contentId\": " + quote(url) + ", \"contentType\": " + quote(content_type) + ", \"streamType\": \"BUFFERED\", \"metadata\": {\"metadataType\": 3, \"title\": " + quote(title) + "}}"
    return "{\"type\": \"LOAD\", \"requestId\": " + toString(request_id) + ", \"autoplay\": true, \"currentTime\": 0, \"media\": " + media + "}"


def media(kind, media_session, extra, request_id):
    """A media-namespace command for the loaded media: `PAUSE`, `PLAY`,
    `STOP`, `SEEK` (extra `"currentTime": s`) or `SET_PLAYBACK_RATE` (extra
    `"playbackRate": r`). `extra` is "" or one more JSON member.

    # Examples
    ```osprey
    def show():
        print(f"{media("PAUSE", "1", "", 3)}\\n{media("SEEK", "1", "\\"currentTime\\": 30.5", 6)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "PAUSE", "mediaSessionId": 1, "requestId": 3}
    {"type": "SEEK", "mediaSessionId": 1, "currentTime": 30.5, "requestId": 6}
    ```
"""
    more = "" if extra == "" else ", " + extra
    return "{\"type\": " + quote(kind) + ", \"mediaSessionId\": " + media_session + more + REQUEST_ID + toString(request_id) + "}"


def set_volume(level, request_id):
    """Set the receiver's volume level, from 0 to 1.

    # Examples
    ```osprey
    def show():
        print(set_volume(0.25, 8))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    {"type": "SET_VOLUME", "volume": {"level": 0.25}, "requestId": 8}
    ```
"""
    return "{\"type\": \"SET_VOLUME\", \"volume\": {\"level\": " + toString(level) + "}, \"requestId\": " + toString(request_id) + "}"


def text_at(doc, path):
    """A scalar at `path` as text, or "" when absent."""
    return unwrap_or(jsonGet(doc, path), "")


def transport_of(doc, count):
    """The transport id of the Default Media Receiver among `count` applications."""
    found = filter(range(0, count), lambda i: text_at(doc, f"status.applications[{i}].appId") == APP)
    return fold(found, "", lambda _acc, i: text_at(doc, f"status.applications[{i}].transportId"))


def reading_of(doc) -> Reading:
    apps = unwrap_or(jsonLength(doc, "status.applications"), 0)
    statuses = unwrap_or(jsonLength(doc, "status"), 0)
    return Reading(
        kind=text_at(doc, "type"),
        transport_id=transport_of(doc, apps),
        sessions=toList(map(range(0, apps), lambda i: text_at(doc, f"status.applications[{i}].sessionId"))),
        volume=text_at(doc, "status.volume.level"),
        states=toList(map(range(0, statuses), lambda i: text_at(doc, f"status[{i}].playerState"))),
        idle_reasons=toList(map(range(0, statuses), lambda i: text_at(doc, f"status[{i}].idleReason"))),
        media_session=text_at(doc, "status[0].mediaSessionId"),
        position=text_at(doc, "status[0].currentTime"),
        duration=text_at(doc, "status[0].media.duration"),
        rate=text_at(doc, "status[0].playbackRate"),
        commands=text_at(doc, "status[0].supportedMediaCommands"),
    )


def empty_reading() -> Reading:
    return Reading(kind="", transport_id="", sessions=[], volume="", states=[], idle_reasons=[], media_session="", position="", duration="", rate="", commands="")


def read(payload) -> Reading:
    """The facts in a received JSON payload; an unreadable payload reads as empty.

    # Examples
    ```osprey
    def show():
        launched = read('{"requestId":1,"status":{"applications":[{"appId":"CC1AD845","displayName":"Default Media Receiver","sessionId":"7E0C-1F2A","transportId":"web-7"}],"volume":{"level":0.35,"muted":false}},"type":"RECEIVER_STATUS"}')
        playing = read('{"requestId":0,"status":[{"mediaSessionId":1,"playerState":"PLAYING","currentTime":1.5}],"type":"MEDIA_STATUS"}')
        unreadable = read('{oops')
        print(f"{launched.kind} {launched.transport_id} {toString(launched.sessions)} {launched.volume}\\n{playing.kind} {playing.media_session} {playing.position} {toString(playing.states)} [{unreadable.kind}] [{unreadable.volume}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    RECEIVER_STATUS web-7 ["7E0C-1F2A"] 0.35
    MEDIA_STATUS 1 1.5 ["PLAYING"] [] []
    ```
"""
    match jsonParse(payload):
        case Success(value=doc):
            reading = reading_of(doc)
            _freed = unwrap_or(jsonFree(doc), 0)
            return reading
        case Error:
            return empty_reading()


def launch_step(reading, payload) -> Step:
    """The reference launch loop's decision for one received message.

    # Examples
    ```osprey
    def show():
        launched = read('{"requestId":1,"status":{"applications":[{"appId":"CC1AD845","displayName":"Default Media Receiver","sessionId":"7E0C-1F2A","transportId":"web-7"}],"volume":{"level":0.35,"muted":false}},"type":"RECEIVER_STATUS"}')
        refused = read('{"reason":"NOT_FOUND","requestId":1,"type":"LAUNCH_ERROR"}')
        beat = read(ping())
        print(f"{launch_step(launched, "").kind} {launch_step(launched, "").value} {launch_step(refused, "the payload").kind} {launch_step(beat, "").kind}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ready web-7 error wait
    ```
"""
    if reading.kind == "LAUNCH_ERROR":
        return Step(kind="error", value=payload)
    elif reading.kind == "RECEIVER_STATUS" and reading.transport_id != "":
        return Step(kind="ready", value=reading.transport_id)
    else:
        return Step(kind="wait", value="")


def media_status(step, state, reason) -> MediaStep:
    """One media status folded into a step; nothing changes after the end."""
    if step.end != "":
        return step
    else:
        lines = step.lines if state == step.last else listAppend(step.lines, "STATE " + state)
        done = state == "IDLE" and listContains(FINISHED, reason)
        return MediaStep(lines=lines, last=state, end="DONE " + reason if done else "")


def media_step(reading, last) -> MediaStep:
    """The reference media loop's decision for one received message, given
    the last player state it printed.

    # Examples
    ```osprey
    def show():
        playing = read('{"requestId":0,"status":[{"mediaSessionId":1,"playerState":"PLAYING","currentTime":1.5}],"type":"MEDIA_STATUS"}')
        finished = read('{"requestId":0,"status":[{"mediaSessionId":1,"playerState":"IDLE","idleReason":"FINISHED"}],"type":"MEDIA_STATUS"}')
        refused = read('{"requestId":2,"detailedErrorCode":104,"type":"LOAD_FAILED"}')
        first = media_step(playing, "BUFFERING")
        last = media_step(finished, first.last)
        print(f"{toString(first.lines)} [{first.end}] {toString(last.lines)} [{last.end}] [{media_step(refused, "").end}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ["STATE PLAYING"] [] ["STATE IDLE"] [DONE FINISHED] [ERROR]
    ```
"""
    if listContains(["LOAD_FAILED", "LOAD_CANCELLED", "INVALID_REQUEST"], reading.kind):
        return MediaStep(lines=[], last=last, end="ERROR")
    elif reading.kind != "MEDIA_STATUS":
        return MediaStep(lines=[], last=last, end="")
    else:
        start = MediaStep(lines=[], last=last, end="")
        return fold(range(0, len(reading.states)), start, lambda step, i: media_status(step, unwrap_or(listGet(reading.states, i), ""), unwrap_or(listGet(reading.idle_reasons, i), "")))
