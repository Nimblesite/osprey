# osprey: flavor=python
# osprey: namespace=chromecast_tests
# osprey: module=Device
"""The sender end to end against a scripted Cast device.

`openssl s_server` plays the device: it presents a self-signed certificate,
as a real Chromecast does, and writes a canned sequence of device frames
(the oracle's RECEIVED payloads, framed by the port) to whoever connects,
while the session under test writes its CONNECT, LAUNCH, LOAD, PING and
PONG messages back. Each scenario gets its own random port and scratch
directory, so the GC and ARC runs of this suite can overlap.
"""
from chromecast import Cast, Discovery, Hex, Media, Player, Protocol, Session
from chromecast_expected import Expected
from testing import Check

__all__ = ["cases", "outcome"]


class Lab:
    """A scratch directory holding the device's certificate, and a base port."""
    dir: str
    port: int


def outcome(result, show):
    """A Result as text a golden can pin: `ok <value>` or `error <message>`."""
    match result:
        case Success(value=value):
            return "ok " + show(value)
        case Error(message=message):
            return "error " + message


def same(text):
    return text


def ignore(_pid, _kind, _text):
    return


def spawn_sh(script, command):
    """Starts `command` under `sh` from the file `script`: a process runs in
    `cmd.exe` on Windows and `sh` elsewhere, so the lab writes its POSIX
    commands to a file rather than quoting them for either. MSYS must not
    rewrite openssl's `/CN=device` subject as a path."""
    written = writeFile(script, f"MSYS2_ARG_CONV_EXCL='*'; export MSYS2_ARG_CONV_EXCL\n{command}\n")
    match written:
        case Success():
            return spawnProcess(f"sh {script}", ignore)
        case Error(message=message):
            return Error(message=message)


def sh(script, command):
    """Runs a shell command to completion and returns its exit status."""
    match spawn_sh(script, command):
        case Success(value=pid):
            code = unwrap_or(awaitProcess(pid), -1)
            cleanupProcess(pid)
            return code
        case Error:
            return -1


# The scripted devices listen on the lab's base port plus 0..9. Outgoing connections take
# ephemeral ports from 32768 on Linux and 49152 on macOS and Windows, so a base inside those
# ranges can find its port held by another connection on a busy machine and refuse the client.
LAB_PORTS_FIRST = 20000
LAB_PORTS_USED = 10
EPHEMERAL_FIRST = 32768


def lab():
    """A fresh lab with a self-signed device certificate."""
    n = unwrap_or(random(), 0)
    dir = f".osprey/scratch/chromecast-tests-{n}"
    made = sh(f".chromecast-lab-{n}.sh", f"mkdir -p {dir} && openssl req -x509 -newkey rsa:2048 -nodes -keyout {dir}/k.pem -out {dir}/c.pem -days 1 -subj /CN=device >/dev/null 2>&1; made=$?; rm -f \"$0\"; exit $made")
    span = EPHEMERAL_FIRST - LAB_PORTS_USED - LAB_PORTS_FIRST
    return Lab(dir=dir if made == 0 else "", port=LAB_PORTS_FIRST + unwrap_or(randomBelow(span), 0))


def device_frame(i):
    """Received frame `i` as the device sends it."""
    ns = drop(unwrap_or(listGet(Expected.RECEIVED_NS, i), ""), length(Protocol.NS))
    return Protocol.frame("sender-0", ns, unwrap_or(listGet(Expected.RECEIVED_TEXT, i), ""))


def device(l, k):
    """The scripted device of scenario `k`."""
    return Discovery.Device(name="scripted", host="127.0.0.1", port=l.port + k)


def octal(hex):
    """The bytes of `hex` as `printf` octal escapes, which every `sh` writes back as bytes."""
    return foldList(toList(range(0, Hex.byte_count(hex))), "", lambda acc, i: acc + octal_byte(Hex.byte_at(hex, i)))


def octal_byte(b):
    return f"\\{b // 64}{(b // 8) % 8}{b % 8}"


def windows_device(tls, posix, file, frames, accepts):
    """The device's command on Windows, where `s_server` takes a piped stdin as
    always ready, reads it before the handshake and drops a connection at its
    end, so it shakes hands only when input arrives. A device with nothing to
    say answers `-WWW`, which never reads stdin and is silent until a GET, and
    goes away by being stopped. A second connection is shaken hands with by a
    few bytes more, ticking until the first has gone: a device's write to it is
    what ends it."""
    if len(frames) == 0:
        return f"openssl s_server -WWW {tls} >/dev/null 2>&1 & device=$!; sleep 2; kill $device"
    elif accepts > 1:
        return f"(cat {file}; for tick in 1 2 3 4 5; do sleep 1; printf x; done) | openssl s_server -quiet {tls} >/dev/null 2>&1"
    else:
        return posix


def wait_for_listener(l, k):
    """Waits for the receiver to bind without consuming a Cast connection."""
    pid = f"{l.dir}/{k}-listener.pid"
    port = l.port + k
    linux = f"hex=$(printf '%04X' {port}); inode=$(awk -v port=\"$hex\" '$4 == \"0A\" && substr($2, length($2)-3) == port {{ print $10; exit }}' /proc/net/tcp /proc/net/tcp6); test -n \"$inode\" && readlink /proc/\"$device\"/fd/* 2>/dev/null | grep -Fxq \"socket:[$inode]\""
    probe = f"case \"$system\" in Linux) {linux} ;; *) lsof -nP -a -p \"$device\" -iTCP:{port} -sTCP:LISTEN >/dev/null 2>&1 ;; esac"
    poll = f"for attempt in $(seq 1 100); do if test -s {pid}; then device=$(cat {pid}); if ({probe}); then touch {l.dir}/{k}-listening; sleep 1; exit 0; fi; fi; sleep 0.05; done"
    stop = f"if test -s {pid}; then kill \"$(cat {pid})\" 2>/dev/null; fi; exit 1"
    return sh(f"{l.dir}/{k}-ready.sh", f"system=$(uname -s); case \"$system\" in MINGW*|MSYS*) sleep 1 ;; *) {poll}; {stop} ;; esac")


def serve(l, k, frames, delay, accepts):
    """Starts scenario `k`'s device: after `delay` seconds it writes `frames`
    to each of `accepts` connections in turn. Returns its process handle."""
    file = f"{l.dir}/{k}.bin"
    hex = foldList(frames, "", lambda acc, i: acc + device_frame(i))
    _written = sh(f"{l.dir}/{k}-bytes.sh", f"printf '{octal(hex)}' > {file}")
    script = f"(sleep {delay}; cat {file}; sleep 3)"
    tls = f"-naccept {accepts} -accept {l.port + k} -cert {l.dir}/c.pem -key {l.dir}/k.pem"
    quiet = f"{script} | openssl s_server -quiet {tls} >/dev/null 2>&1"
    source = f"(for attempt in $(seq 1 120); do if test -f {l.dir}/{k}-listening; then {script}; exit; fi; sleep 0.05; done)"
    posix = f"{source} | openssl s_server -quiet {tls} >/dev/null 2>&1 & device=$!; printf '%s' \"$device\" >{l.dir}/{k}-listener.pid; wait \"$device\""
    windows = windows_device(tls, quiet, file, frames, accepts)
    pid = unwrap_or(spawn_sh(f"{l.dir}/{k}-device.sh", f"case \"$(uname -s)\" in MINGW*|MSYS*) {windows} ;; *) {posix} ;; esac"), -1)
    _ready = wait_for_listener(l, k)
    return pid


def done(pid):
    """Waits for a scripted device to finish."""
    code = unwrap_or(awaitProcess(pid), -1)
    cleanupProcess(pid)
    return code


def cast_case(l, k, frames, want):
    """Casts a file to scenario `k`'s device and compares how it ended."""
    pid = serve(l, k, frames, 0, 1)
    got = Cast.cast(device(l, k), f"{l.dir}/song.mp3", lambda _line: ())
    _done = done(pid)
    return Check.equal(f"device.cast.{k}", outcome(got, same), want)


def played(player, now):
    """Polls a player until playback ends, collecting every STATE line."""
    match Player.poll(player, now, 200):
        case Success(value=next):
            return next if next.phase == "ended" else played(update(next, lines=listConcat(player.lines, next.lines)), now + 1000)
        case Error(message=message):
            return update(player, ending="lost " + message)


def controls(player):
    """Every media command, sent once the device has named its media session."""
    sent = [Player.pause(player), Player.play(player), Player.seek(player, 30.5), Player.rate(player, 1.5), Player.volume(player, 0.25), Player.stop(player)]
    return join(mapList(sent, lambda r: outcome(r, lambda p: toString(p.request))), ",")


def player_case(l, k):
    """A player driven poll by poll, as a UI does, with every control."""
    pid = serve(l, k, [1, 7, 15, 8], 0, 1)
    match Player.begin(device(l, k), f"{l.dir}/song.mp3", 0):
        case Success(value=player):
            last = played(player, 6000)
            sent = controls(last)
            _ended = Player.end(last)
            _done = done(pid)
            return [
                Check.equal("player.launching", player.phase, "launching"),
                Check.equal("player.title", player.title, "song"),
                Check.equal("player.ending", last.ending, "DONE FINISHED"),
                Check.equal("player.transport", last.transport, "web-7"),
                Check.equal("player.media", f"{last.media_session} {last.position} {last.duration} {last.rate} {last.commands} {last.volume}", "1 12.25 248.0 1.5 15 0.35"),
                Check.equal("player.player_state", last.player_state, "IDLE"),
                Check.equal("player.beat", last.beat_at >= 6000, True),
                Check.equal("player.controls", sent, "ok 4,ok 4,ok 4,ok 4,ok 4,ok 4"),
            ]
        case Error(message=message):
            _done = done(pid)
            return [Check.failed("player", message)]


def stale_player(handle):
    """A player whose session is gone."""
    return Player.Player(session=Session.Session(handle=handle), served=Media.Served(url="", port=-5, folder="", content_type="audio/mpeg", without_video=""), title="", phase="playing", ending="", transport="web-0", media_session="", player_state="PLAYING", lines=[], position=10.0, duration=12.0, rate=2.0, volume=1.0, commands=0, heard_at=0, beat_at=0, request=3)


def elapsed_cases():
    """The interpolated position, held while paused and at the duration."""
    p = stale_player(999)
    return [
        Check.equal("elapsed.playing", Player.elapsed(p, 500), 11.0),
        Check.equal("elapsed.clamped", Player.elapsed(p, 5000), 12.0),
        Check.equal("elapsed.paused", Player.elapsed(update(p, player_state="PAUSED"), 5000), 10.0),
        Check.equal("elapsed.unknown", Player.elapsed(update(p, duration=0.0), 5000), 20.0),
        Check.equal("player.unloaded", outcome(Player.pause(p), lambda q: q.player_state), "error nothing is playing yet"),
        Check.equal("player.beat_ms", Player.BEAT_MS, 5000),
        Check.equal("player.idle", f"{Player.idle().phase} {Player.idle().session.handle} {Player.end(Player.idle())}", "ended 0 Error(tlsClose: handle: no session with that handle)"),
    ]


def receiver_cases(l):
    """status and stop_all ask the receiver once each."""
    status_pid = serve(l, 3, [1], 0, 1)
    status = Cast.status(device(l, 3))
    _status_done = done(status_pid)
    stop_pid = serve(l, 4, [1], 0, 2)
    stopped = Cast.stop_all(device(l, 4))
    _stop_done = done(stop_pid)
    return [Check.equal("device.status", outcome(status, same), "ok 0.35"), Check.equal("device.stop_all", outcome(stopped, lambda xs: join(xs, ",")), "ok 7E0C-1F2A")]


def quiet_case(l):
    """A quiet device gets a PING; the frame that follows is still delivered."""
    case = "device.quiet"
    pid = serve(l, 5, [1], 2, 1)
    match Session.open("127.0.0.1", l.port + 5):
        case Success(value=session):
            got = Session.receive(session, 300)
            _closed = Session.close(session)
            _done = done(pid)
            match got:
                case Success(value=message):
                    return Check.equal(case, message.payload, unwrap_or(listGet(Expected.RECEIVED_TEXT, 1), ""))
                case Error(message=failure):
                    return Check.failed(case, failure)
        case Error(message=failure):
            _done = done(pid)
            return Check.failed(case, failure)


def closed_case(l):
    """A device that hangs up is reported, not waited on forever."""
    pid = serve(l, 6, [], 0, 1)
    got = Cast.status(Discovery.Device(name="gone", host="127.0.0.1", port=l.port + 6))
    _done = done(pid)
    return Check.equal("device.closed", outcome(got, same), "error device closed the connection")


def serve_cases(l):
    """media_url serves the file whole over HTTP; unserve stops it."""
    match Media.media_url(f"{l.dir}/song.mp3", "127.0.0.1"):
        case Success(value=served):
            client = unwrap_or(httpCreateClient(f"http://127.0.0.1:{served.port}", 5000), -1)
            body = unwrap_or(body_of(httpGetResponse(client, "/media", "")), "")
            _closed = unwrap_or(httpCloseClient(client), -1)
            return [Check.truth("serve.record", structuralEquals(served, Media.Served(url=served.url, port=served.port, folder="", content_type="audio/mpeg", without_video=served.without_video)), "served record differs"), Check.truth("serve.without_video", startsWith(served.without_video, f"mediaRender: {l.dir}/song.mp3: "), served.without_video), Check.equal("serve.url", served.url, f"http://127.0.0.1:{served.port}/media"), Check.equal("serve.body", body, "ID3 scripted audio"), Check.equal("serve.unserve", outcome(Media.unserve(served), toString), "ok 0"), Check.equal("serve.unserve.again", outcome(Media.unserve(served), toString), "error fileServerStop: port: no server runs on that port")]
        case Error(message=message):
            return [Check.failed("serve.url", message)]


def body_of(response):
    """The body of a retained response, which is then freed."""
    match response:
        case Success(value=handle):
            body = httpResponseBody(handle)
            _freed = httpResponseFree(handle)
            return body
        case Error(message=message):
            return Error(message=message)


def stale_cases():
    """A cast whose session is gone fails every call instead of hanging."""
    send_failed = "error send failed: no session with that handle"
    stale = update(stale_player(999), media_session="1")
    return [
        Check.equal("stale.poll", outcome(Player.poll(stale, 0, 1), lambda p: p.phase), "error read failed"),
        Check.equal("stale.pause", outcome(Player.pause(stale), lambda p: p.phase), send_failed),
        Check.equal("stale.volume", outcome(Player.volume(stale, 0.5), lambda p: p.phase), send_failed),
        Check.equal("stale.write", outcome(Session.write(stale.session, "receiver-0", "receiver", Protocol.ping()), lambda _u: "sent"), send_failed),
        Check.equal("stale.end", outcome(Player.end(stale), toString), "error tlsClose: handle: no session with that handle"),
        Check.equal("stale.unserve.nothing", outcome(Media.unserve(Media.NOTHING), toString), "error fileServerStop: port: no server runs on that port"),
        Check.equal("stale.quiet_ms", Session.QUIET_MS, 10000),
    ]


def failure_cases(l):
    """Every way of not reaching a device names its reason."""
    nowhere = Discovery.Device(name="nowhere", host="no-such-host.invalid", port=8009)
    refused = Discovery.Device(name="refused", host="127.0.0.1", port=l.port + 9)
    return [
        Check.equal("fail.resolve", outcome(Session.open(nowhere.host, nowhere.port), lambda _s: "session"), "error no-such-host.invalid:8009: host does not resolve"),
        Check.equal("fail.refused", outcome(Cast.status(refused), same), f"error 127.0.0.1:{l.port + 9}: connection refused or timed out"),
        Check.equal("fail.stop_all", outcome(Cast.stop_all(refused), lambda xs: join(xs, ",")), f"error 127.0.0.1:{l.port + 9}: connection refused or timed out"),
        Check.equal("fail.start", outcome(Player.begin(refused, f"{l.dir}/song.mp3", 0), lambda p: p.transport), f"error 127.0.0.1:{l.port + 9}: connection refused or timed out"),
        Check.equal("fail.no_route", outcome(Media.media_url(f"{l.dir}/song.mp3", "no-such-host.invalid"), lambda m: m.url), "error no-such-host.invalid: no route to the device"),
        Check.equal("fail.no_file", outcome(Media.media_url(f"{l.dir}/missing.mp3", "127.0.0.1"), lambda m: m.url), "error Cannot share missing.mp3: not a file or a folder that can be read"),
    ]


def cases():
    """Every device scenario, in a fixed order for the golden."""
    l = lab()
    _song = writeFile(f"{l.dir}/song.mp3", "ID3 scripted audio")
    first = [
        Check.truth("device.lab", l.dir != "", "openssl could not make a certificate"),
        Check.truth("device.ports", LAB_PORTS_FIRST <= l.port and l.port + LAB_PORTS_USED <= EPHEMERAL_FIRST, f"lab ports {l.port}..{l.port + LAB_PORTS_USED} reach the ephemeral range"),
        cast_case(l, 0, [0, 5, 1, 6, 7, 7, 8], "ok DONE FINISHED"),
        cast_case(l, 1, [4], "error ERROR " + unwrap_or(listGet(Expected.RECEIVED_TEXT, 4), "")),
        cast_case(l, 2, [1, 11], "error ERROR the device refused the media"),
    ]
    rest = listConcat(listConcat(listConcat(player_case(l, 7), elapsed_cases()), receiver_cases(l)), [quiet_case(l), closed_case(l)])
    all = listConcat(listConcat(first, rest), listConcat(listConcat(serve_cases(l), stale_cases()), failure_cases(l)))
    _cleaned = sh(f".chromecast-lab-{l.port}.sh", f"rm -rf {l.dir}; rm -f \"$0\"")
    return all
