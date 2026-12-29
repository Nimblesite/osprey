# osprey: flavor=python
# osprey: namespace=chromecast_tests
# osprey: module=Visual
"""[FFI-MEDIA-RENDER] A cast whose visualiser cannot be made still plays the
audio, and the sender can say why there is no video."""
from chromecast import Discovery, Media, Player, Wire
from testing import Check

__all__ = ["cases"]

FOLDER = "/tmp/render-1"
FOLDER_PORT = 8001
AUDIO_PORT = 8002
HOST = "192.168.1.20"
SONGS = ["/m/Blue Monday.mp3", "/m/日本 é😀.mp3", "C:\\m\\a.mp3", "a", ""]
NO_FFMPEG = "ffmpeg is not on the PATH"
REASONS = [NO_FFMPEG, "ffprobe is not on the PATH", "ffprobe reports no duration", "No space left on device", "raison é😀"]


def each(xs, cases_of):
    """The cases of every item, in order."""
    return foldList(xs, [], lambda all, x: listConcat(all, cases_of(x)))


def shown(result):
    """What a caller is given, every field of it."""
    match result:
        case Success(value=m):
            return f"{m.url} {m.port} [{m.folder}] {m.content_type} [{m.without_video}]"
        case Error(message=message):
            return "error " + message


def refused(song, reason):
    """The runtime's sentence for one failed render."""
    return f"mediaRender: {song}: {reason}"


def rendered(song, made, reason, unserved):
    """`media_url` where the render gives a folder when `made`, else `reason`.
    The port says which path was shared; `unserved` is why the server could
    not start, "" when it did."""
    @handler(Wire.Wire)
    class scripted:
        def route(_host):
            return HOST
        def render(audio):
            return Success(value=FOLDER) if made else Error(message=refused(audio, reason))
        def serve(path, _content_type, _address):
            shared = FOLDER_PORT if path == FOLDER else AUDIO_PORT
            named = Success(value=shared) if path == FOLDER or path == song else Error(message=f"fileServerStart: {path}: neither the song nor its render")
            return named if unserved == "" else Error(message=f"fileServerStart: {path}: {unserved}")
        def unrender(_folder):
            return 0

    return shown(scripted(lambda: Media.media_url(song, HOST)))


def song_cases(song, i):
    """One song: its video, and its audio with each reason carried whole."""
    audio = mapList(REASONS, lambda reason: Check.equal(f"visual.audio.{i}", rendered(song, False, reason, ""), f"http://{HOST}:8002/media 8002 [] audio/mpeg [mediaRender: {song}: {reason}]"))
    video = Check.equal(f"visual.video.{i}", rendered(song, True, "", ""), f"http://{HOST}:8001/media.m3u8 8001 [/tmp/render-1] application/x-mpegURL []")
    return listConcat([video], audio)


def unserved_cases():
    """A server that cannot start is the failure, with a video or without. It
    names the song and the reason, never the private folder."""
    reasons = ["an argument is missing", "not a file or a folder that can be read", "all 16 servers are in use", "the address cannot be bound", "no accept thread"]
    song = "/m/Blue Monday.mp3"
    return each([True, False], lambda made: mapList(toList(range(0, len(reasons))), lambda i: Check.equal(f"visual.unserved.{made}.{i}", rendered(song, made, NO_FFMPEG, unwrap_or(listGet(reasons, i), "?")), "error Cannot share Blue Monday.mp3: " + unwrap_or(listGet(reasons, i), "??"))))


def player_case():
    """A user interface reads the reason from the player it was given."""
    @handler(Wire.Wire)
    class scripted:
        def route(_host):
            return HOST
        def render(audio):
            return Error(message=refused(audio, NO_FFMPEG))
        def serve(_path, _content_type, _address):
            return AUDIO_PORT
        def dial(_host, _port, _timeout_ms):
            return 1
        def write(_handle, _hex):
            return 0

    tv = Discovery.Device(name="tv", host=HOST, port=8009)
    match scripted(lambda: Player.begin(tv, "/m/a.mp3", 0)):
        case Success(value=player):
            return [
                Check.equal("visual.player.reason", player.served.without_video, "mediaRender: /m/a.mp3: ffmpeg is not on the PATH"),
                Check.equal("visual.player.phase", player.phase, "launching"),
            ]
        case Error(message=message):
            return [Check.failed("visual.player", message)]


def native_case():
    """The real runtime: a missing file has a reason, whether or not ffmpeg is installed."""
    match perform(Wire.Wire.render("/no-such-folder/日本.mp3")):
        case Success(value=folder):
            return Check.failed("visual.native", folder)
        case Error(message=reason):
            start = "mediaRender: /no-such-folder/日本.mp3: "
            return Check.truth("visual.native", startsWith(reason, start) and length(reason) > length(start), reason)


def cases():
    """Every case, in a fixed order for the golden."""
    songs = each(toList(range(0, len(SONGS))), lambda i: song_cases(unwrap_or(listGet(SONGS, i), "?"), i))
    return listConcat(listConcat(songs, unserved_cases()), listConcat(player_case(), [native_case(), Check.equal("visual.nothing", Media.NOTHING.without_video, "")]))
