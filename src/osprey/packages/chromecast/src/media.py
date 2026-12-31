# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Media
"""Serving the file a device will fetch.

A Cast device plays a URL, so the sender serves the local file over HTTP on
the interface that routes to the device ([FFI-FILE-SERVER]) through the
`Wire` effect, and names the media after the file. A receiver shows only
still artwork for audio, so when the sender can render it the file is cast
as a visualiser video instead: an HLS stream whose picture moves with the
music ([FFI-MEDIA-RENDER]). When the render fails the audio is cast as it is
and `Served.without_video` says why.
"""

from chromecast import Wire

__all__ = ["Served", "NOTHING", "title", "media_url", "unserve"]


class Served:
    """The media's URL, the port of the server behind it, the render folder
    ("" when the audio is served as it is) and the content type to LOAD.
    `without_video` is why the audio is served without its visualiser video,
    "" when the video is served."""
    url: str
    port: int
    folder: str
    content_type: str
    without_video: str


NOTHING = Served(url="", port=0, folder="", content_type="", without_video="")
"""Nothing served, as an idle player holds.

    # Examples
    ```osprey
    def show():
        print(f"nothing served: port {NOTHING.port}, url [{NOTHING.url}], folder [{NOTHING.folder}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    nothing served: port 0, url [], folder []
    ```
"""


def base_name(path):
    """The last part of `path`, cut at a slash or a backslash as `ntpath.basename` cuts it."""
    parts = unwrap_or(split(unwrap_or(replace(path, "\\", "/"), path), "/"), [path])
    return unwrap_or(listGet(parts, len(parts) - 1), path)


def leading_dots(s):
    """How many `.` characters a name starts with."""
    return fold(range(0, length(s)), 0, lambda n, i: n + 1 if n == i and take(drop(s, i), 1) == "." else n)


def title(path):
    """The media title: the file's base name without its extension, as
    `os.path.splitext` cuts it (leading dots are not an extension).

    # Examples
    ```osprey
    def show():
        print(f"{title("/Users/me/Music/Blue Monday.mp3")} {title("/tmp/archive.tar.gz")} {title("/a/b/.hidden")} {title("song")}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    Blue Monday archive.tar .hidden song
    ```
"""
    name = base_name(path)
    dots = leading_dots(name)
    parts = unwrap_or(split(drop(name, dots), "."), [])
    if len(parts) <= 1:
        return name
    else:
        kept = toList(map(range(0, len(parts) - 1), lambda i: unwrap_or(listGet(parts, i), "")))
        return take(name, dots) + join(kept, ".")


def served(address, port, folder, without_video):
    """The record for a server on `port`: the HLS playlist of a render, else the audio."""
    if folder != "":
        return Served(url=f"http://{address}:{port}/media.m3u8", port=port, folder=folder, content_type="application/x-mpegURL", without_video="")
    else:
        return Served(url=f"http://{address}:{port}/media", port=port, folder="", content_type="audio/mpeg", without_video=without_video)


def shared(path, address, folder, without_video) -> Result[Served, str]:
    """Serves the render in `folder`, or the audio at `path` when that is "".
    A failure names the song, never the private folder."""
    match perform(Wire.Wire.serve(folder if folder != "" else path, "audio/mpeg", address)):
        case Success(value=port):
            return Success(value=served(address, port, folder, without_video))
        case Error(message=failure):
            _dropped = dropped(folder)
            return Error(message=f"Cannot share {base_name(path)}: {Wire.reason_of(failure)}")


def dropped(folder):
    """Ends the render in `folder`; 0 when there is none."""
    return perform(Wire.Wire.unrender(folder)) if folder != "" else Success(value=0)


def media_url(path, host) -> Result[Served, str]:
    """Serves `path` on the interface that routes to `host`, as a visualiser
    video when it can be rendered, and returns what was served. When it can
    not, `without_video` holds the renderer's reason.

    # Examples
    ```osprey
    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        tv = "192.168.1.20"

        @handler(Wire.Wire)
        class sharing:
            def route(_host):
                return tv
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
            def serve(_path, _content_type, _address):
                return 5123
            def unrender(_folder):
                return 0

        @handler(Wire.Wire)
        class visualising:
            def route(_host):
                return tv
            def render(_audio):
                return Success(value="/tmp/render-1")
            def serve(_path, _content_type, _address):
                return 8000
            def unrender(_folder):
                return 0

        @handler(Wire.Wire)
        class unrouted:
            def route(_host):
                return Error(message="netLocalAddress: 192.168.1.20: no local address routes to the host")
            def render(_audio):
                return Error(message="mediaRender: /Users/me/Music/Blue Monday.mp3: ffprobe reports no duration")
            def serve(_path, _content_type, _address):
                return Error(message="fileServerStart: /song.mp3: an argument is missing")
            def unrender(_folder):
                return 0

        @handler(Wire.Wire)
        class unopenable:
            def route(_host):
                return tv
            def render(_audio):
                return Error(message="mediaRender: /missing.mp3: ffprobe reports no duration")
            def serve(_path, _content_type, _address):
                return Error(message="fileServerStart: /missing.mp3: not a file or a folder that can be read")
            def unrender(_folder):
                return 0

        song = "/Users/me/Music/Blue Monday.mp3"
        audio = outcome(sharing(lambda: media_url(song, tv)), lambda m: f"{m.url}, no video: {m.without_video}")
        video = outcome(visualising(lambda: media_url(song, tv)), lambda m: f"{m.url} from {m.folder} as {m.content_type}")
        url = lambda m: m.url
        nowhere = outcome(unrouted(lambda: media_url(song, tv)), url)
        missing = outcome(unopenable(lambda: media_url("/missing.mp3", tv)), url)
        print(f"{audio}\\n{video}\\n{nowhere}\\n{missing}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ok http://192.168.1.20:5123/media, no video: mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH
    ok http://192.168.1.20:8000/media.m3u8 from /tmp/render-1 as application/x-mpegURL
    error 192.168.1.20: no route to the device
    error Cannot share missing.mp3: not a file or a folder that can be read
    ```
"""
    match perform(Wire.Wire.route(host)):
        case Success(value=address):
            return rendered(path, address)
        case Error(message=_):
            return Error(message=f"{host}: no route to the device")


def rendered(path, address):
    """Serves the video of `path` when it can be rendered, else its audio."""
    match perform(Wire.Wire.render(path)):
        case Success(value=folder):
            return shared(path, address, folder, "")
        case Error(message=reason):
            return shared(path, address, "", reason)


def unserve(media):
    """Stops serving `media` and its render; an `Error` if no server runs on its port.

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
        class lab:
            def unrender(_folder):
                return 0
            def unserve(port):
                return Success(value=0) if port == 5123 else Error(message="fileServerStop: port: no server runs on that port")

        served = Served(url="http://192.168.1.20:5123/media", port=5123, folder="", content_type="audio/mpeg", without_video="mediaRender: /Users/me/Music/Blue Monday.mp3: ffmpeg is not on the PATH")
        stopped = lab(lambda: unserve(served))
        stale = lab(lambda: unserve(NOTHING))
        print(f"{stopped} {stale}")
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
    _dropped = dropped(media.folder)
    return perform(Wire.Wire.unserve(media.port))
