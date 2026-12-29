//! Cast transport prose ([FFI-TLS-CLIENT], [FFI-FILE-SERVER], [FFI-MEDIA-RENDER]);
//! signatures live in the canonical builtin table.
use crate::builtin_docs::BuiltinDoc;
use crate::builtin_docs_lang::builtin_doc;

const TLS_EXAMPLE: &str = "fn talk(session) = \"sent=${tlsSendHex(session, \"00\")}; read=${tlsRecvHex(session, 1, 200)}; status=${tlsStatus(session)}; closed=${tlsClose(session)}\"\nprint(match tlsConnect(\"127.0.0.1\", 1, 200) {\n    Success { value } => talk(value)\n    Error { message } => \"no session: ${message}\"\n})";

const SERVE_EXAMPLE: &str = "fn serve(address) = match fileServerStart(\"song.mp3\", \"audio/mpeg\", address) {\n    Success { value: port } => \"serving on ${port}; stopped=${fileServerStop(port)}\"\n    Error { message } => \"not served: ${message}\"\n}\nprint(match netLocalAddress(\"127.0.0.1\", 9) {\n    Success { value } => serve(value)\n    Error { message } => message\n})";

const MEDIA_EXAMPLE: &str = "print(match mediaRender(\"song.mp3\") {\n    Success { value } => \"rendered; removed=${mediaUnrender(value) ?: -1}\"\n    Error { message } => message\n})";

pub(crate) static TRANSPORT: &[BuiltinDoc] = &[
    builtin_doc!(
        "tlsConnect",
        "Opens a TLS session to a host and returns its handle, at least 1, or Error with the reason. The peer's certificate is not verified.",
        ["host" => "Host name or address", "port" => "TCP port", "timeoutMs" => "Connect timeout in milliseconds"],
        TLS_EXAMPLE,
    ),
    builtin_doc!(
        "tlsSendHex",
        "Sends bytes given as hex and returns 0, or Error with the reason.",
        ["handle" => "Session from tlsConnect", "hex" => "The bytes as hex"],
        TLS_EXAMPLE,
    ),
    builtin_doc!(
        "tlsRecvHex",
        "Reads exactly `count` bytes and returns them as hex, or Error when they did not arrive in time; tlsStatus says why.",
        ["handle" => "Session from tlsConnect", "count" => "Bytes to read", "timeoutMs" => "Read timeout in milliseconds"],
        TLS_EXAMPLE,
    ),
    builtin_doc!(
        "tlsStatus",
        "Why the last read or write ended: 0 ok, 1 timed out, 2 closed, 3 failed; Error for an unknown handle.",
        ["handle" => "Session from tlsConnect"],
        TLS_EXAMPLE,
    ),
    builtin_doc!(
        "tlsClose",
        "Closes a TLS session and returns 0, or Error for an unknown handle.",
        ["handle" => "Session from tlsConnect"],
        TLS_EXAMPLE,
    ),
    builtin_doc!(
        "netLocalAddress",
        "The local address that routes to a host, or Error when none does. Sends nothing.",
        ["host" => "The remote host", "port" => "Any UDP port used to pick the route"],
        SERVE_EXAMPLE,
    ),
    builtin_doc!(
        "fileServerStart",
        "Serves one file at /media, or a folder's files by name, on an address. Returns the port, or Error with the reason.",
        ["path" => "File or folder to serve", "contentType" => "The file's media type", "address" => "Local address to listen on"],
        SERVE_EXAMPLE,
    ),
    builtin_doc!(
        "fileServerStop",
        "Stops the server on a port and returns 0, or Error when none runs there.",
        ["port" => "Port from fileServerStart"],
        SERVE_EXAMPLE,
    ),
    builtin_doc!(
        "mediaRender",
        "Renders an audio file as an HLS visualiser video with ffmpeg and returns the folder holding media.m3u8, or an Error with the reason.",
        ["audio" => "Path to the audio file"],
        MEDIA_EXAMPLE,
    ),
    builtin_doc!(
        "mediaUnrender",
        "Stops a render and deletes its folder. Returns 0, or an Error with the reason when no render of this program is running there.",
        ["folder" => "Folder from mediaRender"],
        MEDIA_EXAMPLE,
    ),
];
