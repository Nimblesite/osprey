# osprey: flavor=python
"""The @osprey/chromecast suite: the port against the reference CAST v2 sender.

Every frame, parse, browse result and loop decision below was computed by
the reference script's own functions (src/osprey/packages/chromecast/oracle/chromecast.cpython). The
device cases in `chromecast_tests.Device` then drive the whole sender over
real TLS against a scripted device. Everything runs through
`testing.Check.strictly`, so an integer fault stops the suite.
"""
from chromecast import Discovery, Dns, Hex, Media, Protocol, Session, Wire
from chromecast_expected import Expected
from chromecast_tests import Device, Visual
from testing import Check


def at(xs, i):
    """Element `i` of a string list, "" past its end."""
    return unwrap_or(listGet(xs, i), "")


def at_int(xs, i):
    """Element `i` of an int list, 0 past its end."""
    return unwrap_or(listGet(xs, i), 0)


def each(name, n, case):
    """`case(name.i, i)` for every index below `n`, plus a count check."""
    return listAppend(toList(map(range(0, n), lambda i: case(f"{name}.{i}", i))), Check.passed(f"{name}.count"))


def varint_cases():
    """varint against the reference encoding, and read_varint back to the value."""
    n = len(Expected.VARINT_IN)
    encode = each("varint.encode", n, lambda name, i: Check.equal(name, Protocol.varint(at_int(Expected.VARINT_IN, i)), at(Expected.VARINT_HEX, i)))
    decode = each("varint.decode", n, lambda name, i: Check.equal(name, Protocol.read_varint(at(Expected.VARINT_HEX, i), 0).value, at_int(Expected.VARINT_IN, i)))
    return listConcat(listConcat(encode, decode), handler_frame_cases())


def handler_frame_cases():
    """#582: Protocol.varint, field, frame, quote and parse run inside Wire handler arms."""
    @handler(Wire.Wire)
    class in_memory_cast:
        def write(_handle, hex):
            reply = Protocol.frame("receiver-0", "media", "{}")
            launched = Protocol.frame("receiver-0", "receiver", Protocol.launch(1))
            return length(hex) + length(reply) + length(launched)

        def read(_handle, _count, _timeout_ms):
            return Protocol.frame("receiver-0", "receiver", Protocol.quote("Café 😀"))

    sent = in_memory_cast(lambda: perform(Wire.Wire.write(1, Protocol.varint(-1))))
    want_sent = length("ffffffffffffffffff01") + length(Protocol.frame("receiver-0", "media", "{}")) + length(Protocol.frame("receiver-0", "receiver", Protocol.launch(1)))
    received_hex = in_memory_cast(lambda: perform(Wire.Wire.read(1, 0, 0)))
    parsed = Protocol.parse(drop(unwrap_or(received_hex, ""), 8))
    return [
        Check.equal("handler.varint_max", Protocol.varint(-1), "ffffffffffffffffff01"),
        Check.equal("handler.frame_write", toString(unwrap_or(sent, -1)), toString(want_sent)),
        Check.equal("handler.frame_read", parsed.payload, Protocol.quote("Café 😀")),
    ]


def short_read_cases():
    """A `Wire` that answers fewer bytes than asked sent nothing the sender can use:
    the poll ends with what `status` says, and never waits for the rest."""
    answers = lambda status: polled_short("", status) + "; " + polled_short("0000", status)
    return [
        Check.equal("short.quiet", answers(1), "ok 0; ok 0"),
        Check.equal("short.closed", answers(2), "error device closed the connection; error device closed the connection"),
        Check.equal("short.no_reason", answers(0), "error read failed; error read failed"),
    ]


def polled_short(hex, code):
    """What a poll says when every read answers `hex` and every status `code`."""
    @handler(Wire.Wire)
    class short:
        def read(_handle, _count, _timeout_ms):
            return hex

        def status(_handle):
            return code

    match short(lambda: Session.poll(Session.Session(handle=1), 16)):
        case Success(value=messages):
            return f"ok {length(messages)}"
        case Error(message=message):
            return f"error {message}"


def built():
    """The messages the sender builds, in the oracle's MESSAGES order."""
    first = [Protocol.connect(), Protocol.ping(), Protocol.pong(), Protocol.launch(1), Protocol.get_status(1), Protocol.stop("7E0C-1F2A", 2), Protocol.connect()]
    loads = [Protocol.load("http://192.168.1.20:5123/media", "audio/mpeg", "Blue Monday", 2), Protocol.load("http://10.0.0.5:8000/media.m3u8", "application/x-mpegURL", "Say \"hi\" \\ bye", 2)]
    controls = [Protocol.media("PAUSE", "1", "", 3), Protocol.media("PLAY", "1", "", 4), Protocol.media("STOP", "1", "", 5), Protocol.media("SEEK", "1", "\"currentTime\": 30.5", 6), Protocol.media("SET_PLAYBACK_RATE", "1", "\"playbackRate\": 1.5", 7), Protocol.set_volume(0.25, 8)]
    return listConcat(listConcat(first, loads), controls)


def message_cases():
    """Each builder writes json.dumps's text; each frame is the reference frame."""
    texts = built()
    n = len(Expected.MESSAGE_TEXT)
    payloads = each("message.payload", n, lambda name, i: Check.equal(name, at(texts, i), at(Expected.MESSAGE_TEXT, i)))
    frames = each("message.frame", n, lambda name, i: Check.equal(name, Protocol.frame(at(Expected.MESSAGE_DST, i), at(Expected.MESSAGE_NS, i), at(texts, i)), at(Expected.FRAME_HEX, i)))
    return listConcat(payloads, frames)


def received(i):
    """Received frame `i` parsed from its body."""
    return Protocol.parse(drop(at(Expected.RECEIVED_HEX, i), 8))


def parse_cases():
    """parse reads each device frame's namespace and payload; the length prefix matches."""
    n = len(Expected.RECEIVED_HEX)
    spaces = each("parse.namespace", n, lambda name, i: Check.equal(name, received(i).namespace, at(Expected.RECEIVED_NS, i)))
    payloads = each("parse.payload", n, lambda name, i: Check.equal(name, received(i).payload, at(Expected.RECEIVED_TEXT, i)))
    sizes = each("parse.length", n, lambda name, i: Check.equal(name, Protocol.frame_length(at(Expected.RECEIVED_HEX, i)), Hex.byte_count(at(Expected.RECEIVED_HEX, i)) - 4))
    return listConcat(listConcat(spaces, payloads), sizes)


def launch_of(i):
    payload = received(i).payload
    return Protocol.launch_step(Protocol.read(payload), payload)


def reading_cases():
    """The launch decision and the volume the sender reads from each payload."""
    n = len(Expected.RECEIVED_TEXT)
    kinds = each("launch.kind", n, lambda name, i: Check.equal(name, launch_of(i).kind, at(Expected.LAUNCH_KIND, i)))
    values = each("launch.value", n, lambda name, i: Check.equal(name, launch_of(i).value, at(Expected.LAUNCH_VALUE, i)))
    volumes = each("read.volume", n, lambda name, i: Check.equal(name, Protocol.read(received(i).payload).volume, at(Expected.RECEIVED_VOLUME, i)))
    media = each("read.media", n, lambda name, i: Check.equal(name, media_of(Protocol.read(received(i).payload)), at(Expected.RECEIVED_MEDIA, i)))
    ready = Protocol.Reading(kind="RECEIVER_STATUS", transport_id="web-9", sessions=[], volume="", states=[], idle_reasons=[], media_session="", position="", duration="", rate="", commands="")
    records = [Check.truth("parse.record", structuralEquals(received(0), Protocol.Message(namespace="urn:x-cast:com.google.cast.tp.heartbeat", payload="{\"type\":\"PING\"}")), "parsed record differs"), Check.truth("launch.record", structuralEquals(Protocol.launch_step(ready, ""), Protocol.Step(kind="ready", value="web-9")), "launch step differs")]
    sessions = records + [Check.equal("read.sessions", join(Protocol.read(received(1).payload).sessions, ","), "7E0C-1F2A"), Check.equal("read.unparseable", Protocol.read("{oops").kind, "")]
    return listConcat(listConcat(listConcat(listConcat(kinds, values), volumes), media), sessions)


def media_of(reading):
    """A reading's media facts in RECEIVED_MEDIA's order."""
    return join([reading.media_session, reading.position, reading.rate, reading.commands, reading.duration], "|")


def run_start(r):
    """Where media run `r` starts in MEDIA_RUN_FRAMES."""
    return fold(range(0, r), 0, lambda acc, k: acc + at_int(Expected.MEDIA_RUN_LENGTHS, k))


def media_run(r):
    """The media loop over run `r`, stopping at the first end, as the reference does."""
    start = Protocol.MediaStep(lines=[], last="", end="")
    frames = range(run_start(r), run_start(r) + at_int(Expected.MEDIA_RUN_LENGTHS, r))
    return fold(frames, start, lambda step, k: step if step.end != "" else media_next(step, Protocol.media_step(Protocol.read(received(at_int(Expected.MEDIA_RUN_FRAMES, k)).payload), step.last)))


def media_next(before, step):
    """A step's lines appended to everything printed before it."""
    return Protocol.MediaStep(lines=listConcat(before.lines, step.lines), last=step.last, end=step.end)


def media_cases():
    """The STATE lines and the ending of every media run."""
    n = len(Expected.MEDIA_RUN_END)
    lines = each("media.lines", n, lambda name, r: Check.equal(name, join(media_run(r).lines, "\n"), at(Expected.MEDIA_RUN_LINES, r)))
    ends = each("media.end", n, lambda name, r: Check.equal(name, media_run(r).end if media_run(r).end != "" else "OPEN", at(Expected.MEDIA_RUN_END, r)))
    return listConcat(lines, ends)


def browse_cases():
    """dns-sd browse parsing, named lookup and a live browse that must not fail."""
    devices = Discovery.browse(Expected.BROWSE_TEXT)
    n = len(Expected.BROWSE_NAME)
    names = each("browse.name", n, lambda name, i: Check.equal(name, device_at(devices, i).name, at(Expected.BROWSE_NAME, i)))
    return listConcat(names, browse_detail_cases(devices))


def device_at(devices, i):
    return unwrap_or(listGet(devices, i), Discovery.Device(name="", host="", port=0))


def browse_detail_cases(devices):
    hosts = toList(map(range(0, len(Expected.BROWSE_HOST)), lambda i: Check.equal(f"browse.host.{i}", device_at(devices, i).host, at(Expected.BROWSE_HOST, i))))
    ports = toList(map(range(0, len(Expected.BROWSE_PORT)), lambda i: Check.equal(f"browse.port.{i}", device_at(devices, i).port, at_int(Expected.BROWSE_PORT, i))))
    found = Check.equal("browse.named", Device.outcome(Discovery.named(devices, "Kitchen TV"), lambda d: f"{d.host}:{d.port}"), "ok kitchen-cast.local:8010")
    missing = Check.equal("browse.missing", Device.outcome(Discovery.named(devices, "Attic"), lambda d: d.host), "error no Cast device named Attic")
    live = Check.truth("discover.runs", len(Dns.discover(1)) >= 0, "discover failed")
    return listConcat(listConcat(hosts, ports), [found, missing, live, Check.equal("browse.empty", len(Discovery.browse("")), 0)])


def title_cases():
    """The media title is the base name without its extension."""
    titles = each("title", len(Expected.TITLE), lambda name, i: Check.equal(name, Media.title(at(Expected.TITLE_PATH, i)), at(Expected.TITLE, i)))
    return titles


def hex_cases():
    """UTF-8 through hex and back, every sequence width, JSON quoting and the reason in a failure."""
    text = "Aé☕😀\x01"
    return [
        Check.equal("hex.of_text", Hex.of_text(text), "41c3a9e29895f09f988001"),
        Check.equal("hex.to_text", Hex.to_text(Hex.of_text(text)), text),
        Check.ints_equal("hex.byte_at", mapList([0, 1, 2, 3], lambda i: Hex.byte_at("00fF7F", i)), [0, 255, 127, 0]),
        Check.equal("hex.byte_hex", Hex.byte_hex(10), "0a"),
        Check.ints_equal("hex.code_points", Hex.code_points(text), [65, 233, 9749, 128512, 1]),
        Check.equal("quote.escapes", Protocol.quote("\"\\\n\r\t\b\f\x01é😀"), "\"\\\"\\\\\\n\\r\\t\\b\\f\\u0001\\u00e9\\ud83d\\ude00\""),
        Check.equal("quote.app", Protocol.APP + Protocol.NS, "CC1AD845urn:x-cast:com.google.cast."),
        Check.ints_equal("varint.truncated", mapList(["ff", "8080", ""], lambda hex: Protocol.read_varint(hex, 0).value), [127, 0, 0]),
        Check.ints_equal("varint.truncated.next", mapList(["ff", "8080", "", "ac02"], lambda hex: Protocol.read_varint(hex, 0).next), [2, 3, 1, 2]),
        Check.equal("parse.truncated", mapList(["ff", "22", "0a05", ""], lambda body: Protocol.parse(body).namespace + "|" + Protocol.parse(body).payload), ["|", "|", "|", "|"]),
        Check.equal("hex.truncated", Hex.to_text("41e2"), "A" + unwrap_or(fromCodePoint(8192), "")),
        Check.equal("wire.reason_of", mapList(["tlsConnect: 192.168.1.20: host does not resolve", "tcpWrite: closed", "timed out", ""], Wire.reason_of), ["host does not resolve", "closed", "timed out", ""]),
    ]


def repeat_double(s, times):
    """Repeat `s` `2 ** times` times in `times` doublings."""
    if times <= 0:
        return s
    else:
        return repeat_double(s + s, times - 1)


def depth_cases():
    """#351: parse_fields, points_from and read_varint_from run in constant stack,
    and hostile length varints never overflow signed arithmetic."""
    cps = Hex.code_points(repeat_double("a", 16))
    deep_msg = Protocol.parse(repeat_double("0800", 16) + "22026e7332026f6b")
    deep_varint = Protocol.read_varint(repeat_double("80", 16) + "01", 0)
    hostile = mapList(["22ffffffffffffffff7f", "22ffffffffffffffffff01"], lambda body: Protocol.parse(body).namespace + "|" + Protocol.parse(body).payload)
    return [
        Check.equal("depth.points_from", len(cps), 65536),
        Check.equal("depth.parse_fields", deep_msg.namespace + "|" + deep_msg.payload, "ns|ok"),
        Check.equal("depth.read_varint", deep_varint.next, 65537),
        Check.equal("parse.hostile_length", hostile, ["|", "|"]),
    ]


def all_cases():
    """Every suite case, in a fixed order for the golden."""
    pure = listConcat(listConcat(listConcat(varint_cases(), message_cases()), parse_cases()), listConcat(reading_cases(), short_read_cases()))
    more = listConcat(listConcat(listConcat(listConcat(media_cases(), browse_cases()), title_cases()), hex_cases()), depth_cases())
    return listConcat(listConcat(listConcat(pure, more), Visual.cases()), Device.cases())


def main():
    return Check.run(lambda: Wire.Native(all_cases))
