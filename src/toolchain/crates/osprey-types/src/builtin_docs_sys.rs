//! Built-in documentation data (system, network & runtime). Generated companion to
//! `builtins.rs`: every entry's prose pairs with the type scheme of the
//! same name. Edit prose here; edit types in `builtins.rs`. The parity
//! test in `builtin_docs.rs` guarantees the two stay in lockstep.
//!
//! Param order and count MUST match the builtin's real arity.

use crate::builtin_docs::BuiltinDoc;
use crate::builtin_docs_lang::builtin_doc;

const JSON_DECODE_EXAMPLE: &str = "fn encode(value) = match jsonEncode(value) {\n    Success { value } => value\n    Error { message: error } => error\n}\nmatch jsonDecode(\"[1]\") {\n    Success { value } => print(encode(value))\n    Error { message: error } => print(error)\n}";

const JSON_ENCODE_EXAMPLE: &str = "match jsonEncode(JsonArray([JsonInt(1)])) {\n    Success { value } => print(value)\n    Error { message: error } => print(error)\n}";

const JSON_DOCUMENT_EXAMPLE: &str = "fn inspect(document) = {\n    let summary = \"name=${jsonGet(document, \"name\")}; items=${jsonLength(document, \"items\")}\"\n    let released = jsonFree(document)\n    \"${summary}; released=${released}\"\n}\nmatch jsonParse(\"{\\\"name\\\":\\\"osprey\\\",\\\"items\\\":[1,2]}\") {\n    Success { value } => print(inspect(value))\n    Error { message: error } => print(error)\n}";

const PROCESS_EXAMPLE: &str = "fn onEvent(_pid, kind, data) = print(\"${kind}: ${trim(data)}\")\nmatch spawnProcess(\"echo hello\", onEvent) {\n    Success { value } => {\n        let exitCode = awaitProcess(value)\n        cleanupProcess(value)\n        print(\"exit: ${exitCode}\")\n    }\n    Error { message: error } => print(\"Process failed: ${error}\")\n}";

const KILL_EXAMPLE: &str = "fn onEvent(_pid, _kind, data) = print(trim(data))\nmatch spawnProcess(\"sleep 60\", onEvent) {\n    Success { value } => {\n        let ended = match killProcess(value) {\n            Success { value: _ } => \"ended\"\n            Error { message: error } => error\n        }\n        print(\"${ended}; exit: ${awaitProcess(value)}\")\n        cleanupProcess(value)\n    }\n    Error { message: error } => print(\"Process failed: ${error}\")\n}";

const SPAWN_ARGV_EXAMPLE: &str = "fn onEvent(_pid, kind, data) = print(\"${kind}: ${trim(data)}\")\nmatch spawnArgv(\"echo\", [\"hello\"], \"\", [\"null\", \"pipe\", \"pipe\"], onEvent) {\n    Success { value } => {\n        let exitCode = awaitProcess(value)\n        cleanupProcess(value)\n        print(\"exit: ${exitCode}\")\n    }\n    Error { message: error } => print(\"Process failed: ${error}\")\n}";

const HTTP_CLIENT_EXAMPLE: &str = "let port = testPort(2)\nprint(match httpCreateClient(\"http://127.0.0.1:${port}\", 1000) {\n    Success { value } => \"closed: ${httpCloseClient(value) ?: -1}\"\n    Error { message: error } => \"client error: ${error}\"\n})";

const RAW_KEY_EXAMPLE: &str = "// Run in an interactive terminal; raw mode is restored before printing.\nfn read() = {\n    let key = termReadKey() ?: \"no key\"\n    match termRawMode(0) {\n        Success { value: _ } => key\n        Error { message } => message\n    }\n}\nmatch termRawMode(1) {\n    Success { value: _ } => print(read())\n    Error { message } => print(message)\n}";

const CURSOR_EXAMPLE: &str = "let hidden = termHideCursor()\nlet moved = termMoveCursor(1, 1)\nlet shown = termShowCursor()\nprint(\"hide=${hidden}; move=${moved}; show=${shown}\")";

const WEBSOCKET_EXAMPLE: &str = "fn communicate(server, connection) = {\n    let sent = websocketSend(connection, \"Hello\")\n    let broadcast = websocketServerBroadcast(server, \"Welcome\")\n    let closed = websocketClose(connection)\n    \"sent=${sent}; broadcast=${broadcast}; closed=${closed}\"\n}\nfn exchange(server, port) = match websocketConnect(\"ws://127.0.0.1:${port}/chat\") {\n    Success { value } => communicate(server, value)\n    Error { message: error } => \"connection error: ${error}\"\n}\nfn serve(server, port) = match websocketServerListen(server) {\n    Success { value: _ } => exchange(server, port)\n    Error { message: error } => \"listen error: ${error}\"\n}\nlet port = testPort(3)\nprint(match websocketCreateServer(port, \"127.0.0.1\", \"/chat\") {\n    Success { value } => serve(value, port)\n    Error { message: error } => \"server error: ${error}\"\n})";

const FIBER_EXAMPLE: &str = "fn work() = \"done\"\nlet worker = spawn work()\nlet result = await(worker)\nprint(\"${result}; finished=${fiberDone(worker)}\")";

const DAEMON_EXAMPLE: &str = "fn serve(n) = serve(wrapAdd(n, 1))\nfn main(daemon: DaemonToken) = {\n    let server = spawnDaemon(daemon) serve(0)\n    print(\"serving: ${fiberDone(server)}\")\n}";
const CHANNEL_EXAMPLE: &str = "fn receive(channel) = recv(channel)\nfn deliver(channel) = {\n    let worker = spawn(deadline: 1000) receive(channel)\n    send(channel, 42)\n    print(\"${await(worker) ?: 0}\")\n}\nmatch Channel(1) {\n    Success { value } => deliver(value)\n    Error { message: error } => print(\"no channel: ${error}\")\n}";

macro_rules! http_example {
    ($action:literal) => { http_example!("", $action) };
    ($helpers:literal, $action:literal) => {
        concat!($helpers, "fn reply(_method, _path, _headers, _body) = HttpResponse {\n    status: 200, headers: \"X-Demo: hi\\r\\n\", contentType: \"text/plain\",\n    streamFd: -1, isComplete: true, partialBody: \"hello\"\n}\nfn runRequest(client) = {\n    let result = ", $action, "\n    let closed = httpCloseClient(client) ?: -1\n    \"${result}; client close=${closed}\"\n}\nfn request(port) = match httpCreateClient(\"http://127.0.0.1:${port}\", 1000) {\n    Success { value } => runRequest(value)\n    Error { message: error } => \"client error: ${error}\"\n}\nfn serve(server, port) = {\n    let result = match httpListen(server, reply) {\n        Success => request(port)\n        Error { message: error } => \"listen error: ${error}\"\n    }\n    let stopped = httpStopServer(server) ?: -1\n    \"${result}; server stop=${stopped}\"\n}\nlet port = testPort(2)\nprint(match httpCreateServer(port, \"127.0.0.1\") {\n    Success { value } => serve(value, port)\n    Error { message: error } => \"server error: ${error}\"\n})")
    };
}
macro_rules! http_response_example {
    () => { http_example!("fn inspect(response) = {\n    let summary = \"status=${httpResponseStatus(response)}; body=${httpResponseBody(response)}; header=${httpResponseHeader(response, \"X-Demo\")}\"\n    let released = httpResponseFree(response)\n    \"${summary}; released=${released}\"\n}\n", "match httpGetResponse(client, \"/\", \"\") {\n        Success { value } => inspect(value)\n        Error { message: error } => error\n    }") };
}

/// `files` built-in documentation. Prose only — types come from the
/// authoritative scheme in `builtins.rs`, joined by name.
pub(crate) static FILES: &[BuiltinDoc] = &[
    builtin_doc!(
        "readFile",
        "Reads a text file into a `Result<string, string>`. The NUL-terminated string ABI is not a binary-buffer interface.",
        ["filename" => "Path to the file to read"],
        "match readFile(\"input.txt\") {\n    Success { value } => print(value)\n    Error { message: error } => print(error)\n}",
    ),
    builtin_doc!(
        "writeFile",
        "Writes text, creating the file if needed. Returns `Result<int, string>` containing the number of bytes written.",
        ["filename" => "Path to the file to write", "content" => "Content to write to the file"],
        "match writeFile(\"output.txt\", \"Hello, World!\") {\n    Success { value } => print(\"${value} bytes written\")\n    Error { message: error } => print(error)\n}",
    ),
    builtin_doc!(
        "readFileBytes",
        "Reads at most `count` bytes from byte `offset` of a binary file as a `List<int>` of 0 to 255; NUL is an ordinary byte. The list is shorter only when the file ends first.",
        ["path" => "Path to the file", "offset" => "First byte to read", "count" => "Most bytes to read"],
        "match readFileBytes(\"model.gguf\", 0, 4) {\n    Success { value } => print(\"${listLength(value)} bytes\")\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "writeFileBytes",
        "Writes a `List<int>` of bytes 0 to 255 to a binary file, replacing any file there; NUL is an ordinary byte. An element outside 0 to 255 is refused before the file is touched. Returns `Result<int, string>` with the number of bytes written.",
        ["path" => "Path to the file", "bytes" => "Bytes to write, each 0 to 255"],
        "match writeFileBytes(\"logo.png\", [137, 80, 78, 71]) {\n    Success { value } => print(\"${value} bytes written\")\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "listDir",
        "Lists one directory's entries as full child paths; directories carry a trailing `/`, and `.` and `..` never appear. Returns `Result<List<string>, string>`.",
        ["path" => "Path to the directory"],
        "match listDir(\"src\") {\n    Success { value } => forEachList(value, print)\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "kindOf",
        "Classifies one path as `\"dir\"`, `\"file\"` or `\"other\"` as `stat` reports it. A path that cannot be stated is a `Error` naming the reason.",
        ["path" => "Path to classify"],
        "match kindOf(\"src\") {\n    Success { value } => print(value)\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "makeDir",
        "Creates one directory, idempotently: an existing directory is success. Returns `Result<int, string>`.",
        ["path" => "Path of the directory to create"],
        "match makeDir(\"out/notes\") {\n    Success { value } => print(\"ready\")\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "pathKind",
        "Classifies one path without following a symlink: `\"missing\"`, `\"dir\"`, `\"file\"`, `\"symlink\"` or `\"other\"`. An absent path is `\"missing\"`; only a path that cannot be checked (an unreadable parent) is a `Error` naming the reason.",
        ["path" => "Path to classify"],
        "match pathKind(\"osprey.lock\") {
    Success { value } => print(value)
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "fileMode",
        "The permission bits of one path (`0o755` is `493`), without following a symlink. Windows has no permission bits: a read-only file is `0o444`, anything else `0o666`, and no file is executable.",
        ["path" => "Path to inspect"],
        "match fileMode(\"run.sh\") {
    Success { value } => print(\"executable: ${value % 128 >= 64}\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "linkCount",
        "How many hard links name one path's file, without following a symlink. Returns `Result<int, string>`.",
        ["path" => "Path to inspect"],
        "match linkCount(\"data.bin\") {
    Success { value } => print(\"${value} links\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "removeFile",
        "Deletes one file or symlink, idempotently: an absent path is success. A directory or a permission failure is a `Error` naming the reason.",
        ["path" => "Path of the file to delete"],
        "match removeFile(\"out/stale.txt\") {
    Success { value } => print(\"gone\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "removeTree",
        "Deletes a file or a whole directory tree, never following a symlink out of it; an absent path is success. Returns `Result<int, string>`.",
        ["path" => "Path of the tree to delete"],
        "match removeTree(\"build\") {
    Success { value } => print(\"clean\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "renamePath",
        "Moves `from` to `to`, replacing a file already at `to`, atomically where the OS allows (same file system). Returns `Result<int, string>`.",
        ["from" => "Current path", "to" => "New path"],
        "match renamePath(\"lock.tmp\", \"osprey.lock\") {
    Success { value } => print(\"published\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "makeDirExclusive",
        "Creates one owner-only directory (mode 700 on POSIX) and fails if anything already exists there, so it works as a lock or a private scratch claim.",
        ["path" => "Path of the directory to claim"],
        "match makeDirExclusive(\"${tempDir()}/login-${random() ?: 0}\") {
    Success { value } => print(\"claimed\")
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "tempDir",
        "The directory for scratch files, with no trailing separator: `TMPDIR` (Windows: `TEMP`, then `TMP`), else `/tmp` or the Windows temp directory.",
        [],
        "let scratch = \"${tempDir()}/osprey-work\""
    ),
    builtin_doc!(
        "findOnPath",
        "The first runnable program called `name` along `PATH`, as `command -v` finds it (Windows also tries `.exe`, `.cmd`, `.bat` and `.com`). A missing program is a `Error`.",
        ["name" => "Bare program name, with no separator"],
        "match findOnPath(\"git\") {
    Success { value } => print(value)
    Error { message: error } => print(error)
}"
    ),
    builtin_doc!(
        "fileSize",
        "The byte length of a regular file, as `stat` reports it. A missing path or a path that is not a regular file is a `Error` naming the reason.",
        ["path" => "Path to the file"],
        "match fileSize(\"model.gguf\") {\n    Success { value } => print(\"${value} bytes\")\n    Error { message: error } => print(error)\n}"
    ),
    builtin_doc!(
        "loadTensor",
        "Reads one named F64, F32, F16 or BF16 tensor out of a safetensors file as a `List<float>`, every element widened exactly. Nothing touches the GPU surface.",
        ["path" => "Path to the .safetensors file", "name" => "Tensor name in its header, e.g. \"wte.weight\""],
        "// Supply a safetensors file containing the named tensor.\nmatch loadTensor(\"model.safetensors\", \"wte.weight\") {\n  Success { value } => print(\"${listLength(value)} floats\")\n  Error { message: error } => print(error)\n}",
    ),
];

/// HTTP built-in documentation [BUILTIN-HTTP] [HTTP-RESPONSE-HANDLE]. Prose
/// only — types come from the authoritative scheme in `builtins.rs`.
pub(crate) static HTTP: &[BuiltinDoc] = &[
    builtin_doc!(
        "httpCreateClient",
        "Creates an HTTP client and answers its handle, or a Error.",
        ["base_url" => "Base URL for requests (e.g., \"http://api.example.com\")", "timeout" => "Request timeout in milliseconds"],
        HTTP_CLIENT_EXAMPLE,
    ),
    builtin_doc!(
        "httpCloseClient",
        "Closes the HTTP client and answers 0, or a Error.",
        ["clientID" => "Client identifier to close"],
        HTTP_CLIENT_EXAMPLE,
    ),
    builtin_doc!(
        "httpGet",
        "Makes an HTTP GET request and answers its status code, or a Error on transport failure.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path (e.g., \"/api/users\")", "headers" => "Additional headers (e.g., \"Authorization: Bearer token\")"],
        http_example!("toString(httpGet(client, \"/\", \"\") ?: -1)"),
    ),
    builtin_doc!(
        "httpGetResponse",
        "Sends an HTTP GET request and returns a response handle for inspecting the status, headers, and body.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path, e.g. \"/api/users\"", "headers" => "Additional request headers, or \"\" for none"],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpPostResponse",
        "Sends an HTTP POST request and returns a response handle as Result<int, string>; inspect and free it like a GET response.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path", "body" => "Request body", "headers" => "Additional request headers"],
        http_example!("match httpPostResponse(client, \"/\", \"hello\", \"Content-Type: text/plain\") {\n        Success { value } => {\n            let status = httpResponseStatus(value)\n            let released = httpResponseFree(value)\n            \"status=${status}; released=${released}\"\n        }\n        Error { message: error } => error\n    }"),
    ),
    builtin_doc!(
        "httpResponseBody",
        "Returns a copy of the response body as `Result<string, string>`. An invalid or released handle returns Error; the copied body survives httpResponseFree.",
        ["responseID" => "Handle returned by httpGetResponse"],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpResponseBodyBytes",
        "Returns a copy of the response body as `Result<List<int>, string>` of bytes 0 to 255, so a binary body arrives exactly, NUL included. An invalid or released handle returns Error.",
        ["responseID" => "Handle returned by httpGetResponse"],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpResponseFree",
        "Releases a response handle; an invalid handle or double free returns Error.",
        ["responseID" => "Handle returned by httpGetResponse"],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpResponseStatus",
        "Returns the HTTP status code, or Error for an invalid or released response handle.",
        ["responseID" => "Handle returned by httpGetResponse"],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpResponseHeader",
        "Returns the named header as `Result<string, string>`, matching its name without case sensitivity. A missing header or invalid handle returns Error.",
        ["responseID" => "Handle returned by httpGetResponse", "name" => "Header name, e.g. \"Content-Type\""],
        http_response_example!(),
    ),
    builtin_doc!(
        "httpPost",
        "Makes an HTTP POST request and answers its status code, or a Error on transport failure.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path", "body" => "Request body data", "headers" => "Additional headers"],
        http_example!("toString(httpPost(client, \"/\", \"hello\", \"Content-Type: text/plain\") ?: -1)"),
    ),
    builtin_doc!(
        "httpPut",
        "Makes an HTTP PUT request and answers its status code, or a Error on transport failure.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path", "body" => "Request body data", "headers" => "Additional headers"],
        http_example!("toString(httpPut(client, \"/\", \"updated\", \"Content-Type: text/plain\") ?: -1)"),
    ),
    builtin_doc!(
        "httpDelete",
        "Makes an HTTP DELETE request and answers its status code, or a Error on transport failure.",
        ["clientID" => "Client identifier from httpCreateClient", "path" => "Request path", "headers" => "Additional headers"],
        http_example!("toString(httpDelete(client, \"/\", \"\") ?: -1)"),
    ),
    builtin_doc!(
        "httpCreateServer",
        "Creates an HTTP server bound to the specified port and address, and answers its handle or a Error.",
        ["port" => "Port number to bind to (1-65535)", "address" => "IP address to bind to (e.g., \"127.0.0.1\", \"0.0.0.0\")"],
        http_example!("toString(httpGet(client, \"/\", \"\") ?: -1)"),
    ),
    builtin_doc!(
        "httpListen",
        "Starts the HTTP server with a request handler and answers 0, or a Error when it cannot bind.",
        ["serverID" => "Server identifier from httpCreateServer", "handler" => "Request handler function"],
        http_example!("toString(httpGet(client, \"/\", \"\") ?: -1)"),
    ),
    builtin_doc!(
        "httpStopServer",
        "Stops the HTTP server and answers 0, or a Error.",
        ["serverID" => "Server identifier to stop"],
        http_example!("toString(httpGet(client, \"/\", \"\") ?: -1)"),
    ),
    builtin_doc!(
        "httpClientGone",
        "1 once the client of the request this handler is serving has closed its connection, so a long handler can stop; 0 while it waits, and outside any handler.",
        [],
        http_example!("toString(httpClientGone())"),
    ),
    builtin_doc!(
        "httpKeepAlive",
        "Makes the server hold the process open after the program's entry returns, until the server stops; answers 0, or a Error for an unknown server.",
        ["serverID" => "Server identifier from httpCreateServer"],
        "fn held(server) = {\n    let kept = httpKeepAlive(server) ?: -1\n    let stopped = httpStopServer(server) ?: -1\n    \"kept=${kept}; server stop=${stopped}\"\n}\nlet port = testPort(0)\nprint(match httpCreateServer(port, \"127.0.0.1\") {\n    Success { value } => held(value)\n    Error { message: error } => \"server error: ${error}\"\n})",
    ),
];

/// `json` built-in documentation. Prose only — types come from the
/// authoritative scheme in `builtins.rs`, joined by name.
pub(crate) static JSON: &[BuiltinDoc] = &[
    builtin_doc!(
        "jsonParse",
        "Parses a JSON string and returns an opaque document handle for querying, or an error on malformed input.",
        ["text" => "The JSON text to parse"],
        JSON_DOCUMENT_EXAMPLE,
    ),
    builtin_doc!(
        "jsonGet",
        "Returns a JSON scalar at the given path as a string. Arrays, objects, invalid paths, and invalid handles return Error.",
        ["document" => "Handle returned by jsonParse", "path" => "Dotted keys and bracketed indices, e.g. \"user.items[0].name\""],
        JSON_DOCUMENT_EXAMPLE,
    ),
    builtin_doc!(
        "jsonLength",
        "Returns an array length or object member count at the given path, or Error for an invalid path, handle, or scalar.",
        ["document" => "Handle returned by jsonParse", "path" => "Path to an array or object; empty means the root"],
        JSON_DOCUMENT_EXAMPLE,
    ),
    builtin_doc!(
        "jsonFree",
        "Releases a parsed JSON document handle obtained from jsonParse.",
        ["document" => "Handle returned by jsonParse"],
        JSON_DOCUMENT_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonDecodeOpen",
        "Internal primitive of jsonDecode: parses a document into slots for the typed walk. Call jsonDecode instead.",
        ["text" => "The JSON text to decode"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonDecodePythonOpen",
        "Internal primitive of jsonDecodePython: Python last-wins keys, non-finite numbers, and escaped NUL. Native integer and nesting limits apply.",
        ["text" => "The JSON text to decode"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonDecodeClose",
        "Internal primitive of jsonDecode: frees a document the walk has finished with. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__utf16Length",
        "Internal primitive of the Dart flavor: the UTF-16 code units in the first bytes of a string. Use byteLength for its size in bytes.",
        ["text" => "The string to count in", "bytes" => "How many bytes to count, from the start"],
        "print(__utf16Length(\"héllo\", 6))  // 5",
    ),
    builtin_doc!(
        "__utf16Offset",
        "Internal primitive of the Dart flavor: the byte at which a UTF-16 code unit starts, -1 outside the string, or -2 inside a character that counts as two. Use substring with byte offsets instead.",
        ["text" => "The string to look in", "units" => "Zero-based code unit"],
        "print(__utf16Offset(\"héllo\", 2))  // 3",
    ),
    builtin_doc!(
        "__utf16Substring",
        "Internal primitive of the Dart flavor: the part of a string between two UTF-16 code units. An error outside the string, or inside a character that counts as two. Use substring with byte offsets instead.",
        ["text" => "The string to cut", "start" => "Zero-based first code unit", "end" => "The code unit after the last"],
        "print(__utf16Substring(\"héllo\", 1, 3) ?: \"\")  // él",
    ),
    builtin_doc!(
        "__jsonNodeKind",
        "Internal primitive of jsonDecode: the kind code of one value. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of a value; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeFirst",
        "Internal primitive of jsonDecode: the first slot of a container's children. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of a container; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeEnd",
        "Internal primitive of jsonDecode: the slot after a container's last child. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of a container; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeKey",
        "Internal primitive of jsonDecode: the member name of an object's child. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of an object member; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeText",
        "Internal primitive of jsonDecode: a string's value. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of a string; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeInt",
        "Internal primitive of jsonDecode: an integer's value. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of an integer; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonNodeFloat",
        "Internal primitive of jsonDecode: a float's value. Call jsonDecode instead.",
        ["document" => "Handle from __jsonDecodeOpen", "node" => "Slot of a float; the root is slot 0"],
        JSON_DECODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriterOpen",
        "Internal primitive of jsonEncode: opens a single-buffer writer. Call jsonEncode instead.",
        [],
        JSON_ENCODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriteRaw",
        "Internal primitive of jsonEncode: appends a structural token. Call jsonEncode instead.",
        ["writer" => "Handle from __jsonWriterOpen", "token" => "Literal JSON text"],
        JSON_ENCODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriteString",
        "Internal primitive of jsonEncode: appends one quoted, escaped string. Call jsonEncode instead.",
        ["writer" => "Handle from __jsonWriterOpen", "text" => "The string to quote"],
        JSON_ENCODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriteInt",
        "Internal primitive of jsonEncode: appends one integer. Call jsonEncode instead.",
        ["writer" => "Handle from __jsonWriterOpen", "number" => "The integer"],
        JSON_ENCODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriteFloat",
        "Internal primitive of jsonEncode: appends one finite float. Call jsonEncode instead.",
        ["writer" => "Handle from __jsonWriterOpen", "number" => "The float"],
        JSON_ENCODE_EXAMPLE,
    ),
    builtin_doc!(
        "__jsonWriterClose",
        "Internal primitive of jsonEncode: closes a writer and returns its document, or the first refusal. Call jsonEncode instead.",
        ["writer" => "Handle from __jsonWriterOpen"],
        JSON_ENCODE_EXAMPLE,
    ),
];

/// `concurrency` built-in documentation. Prose only — types come from the
/// authoritative scheme in `builtins.rs`, joined by name.
pub(crate) static CONCURRENCY: &[BuiltinDoc] = &[
    builtin_doc!(
        "await",
        "Waits for a fiber to finish and returns its result, suspending the current fiber until then.",
        ["fiber" => "The fiber to await"],
        FIBER_EXAMPLE,
    ),
    builtin_doc!(
        "fiberDone",
        "Returns 1 if the given fiber has finished, 0 otherwise.",
        ["fiber" => "The fiber to test"],
        FIBER_EXAMPLE,
    ),
    builtin_doc!(
        "yield",
        "Yields control from the current fiber, letting other ready fibers run.",
        [],
        "yield",
    ),
    builtin_doc!(
        "fiber_yield",
        "Yields control to the fiber scheduler and returns its integer value.",
        ["value" => "The value to yield"],
        "let result = fiber_yield(42)",
    ),
    builtin_doc!(
        "spawnDaemon",
        "Starts a worker that may run forever: `spawnDaemon(daemon) body` takes the `DaemonToken` only `main(daemon: DaemonToken)` receives.",
        ["daemon" => "The token `main` received"],
        DAEMON_EXAMPLE,
    ),
    builtin_doc!(
        "Channel",
        "Creates a buffered channel with a positive capacity, or a Error for a capacity it cannot honour.",
        ["capacity" => "Positive number of buffered values"],
        CHANNEL_EXAMPLE,
    ),
    builtin_doc!(
        "send",
        "Blocks while the channel is full, then sends a value and returns Unit.",
        ["channel" => "The channel to send to", "value" => "The value to send"],
        CHANNEL_EXAMPLE,
    ),
    builtin_doc!(
        "recv",
        "Blocks while the channel is empty, then receives its oldest value.",
        ["channel" => "The channel to receive from"],
        CHANNEL_EXAMPLE,
    ),
];

/// WebSocket built-in documentation [BUILTIN-WEBSOCKET]. Prose only — types
/// come from the authoritative scheme in `builtins.rs`, joined by name.
pub(crate) static WEBSOCKET: &[BuiltinDoc] = &[
    builtin_doc!(
        "websocketCreateServer",
        "Creates a WebSocket server and returns its handle, or Error with the reason.",
        ["port" => "Port number to bind to (1-65535)", "address" => "IP address to bind to (e.g., \"127.0.0.1\", \"0.0.0.0\")", "path" => "WebSocket endpoint path (e.g., \"/chat\", \"/live\")"],
        WEBSOCKET_EXAMPLE,
    ),
    builtin_doc!(
        "websocketServerListen",
        "Starts the WebSocket server and returns 0, or Error with the reason.",
        ["serverID" => "Server identifier from websocketCreateServer"],
        WEBSOCKET_EXAMPLE,
    ),
    builtin_doc!(
        "websocketServerBroadcast",
        "Broadcasts one text frame and returns the number of connections written, or Error for an invalid server handle.",
        ["serverID" => "Server identifier", "message" => "Message to broadcast to all clients"],
        WEBSOCKET_EXAMPLE,
    ),
    builtin_doc!(
        "websocketKeepAlive",
        "Blocks until SIGINT or SIGTERM so server threads remain alive.",
        [],
        "// A long-running server; Ctrl+C stops the keep-alive loop.\nfn serve(server) = match websocketServerListen(server) {\n    Success { value: _ } => {\n        print(\"listening\")\n        websocketKeepAlive()\n    }\n    Error { message: error } => print(\"listen error: ${error}\")\n}\nmatch websocketCreateServer(testPort(3), \"127.0.0.1\", \"/chat\") {\n    Success { value } => serve(value)\n    Error { message: error } => print(\"server error: ${error}\")\n}",
    ),
    builtin_doc!(
        "websocketConnect",
        "Connects to a ws:// URL and returns a connection handle, or Error with the reason. wss:// is rejected; incoming frames have no receive callback.",
        ["url" => "WebSocket URL, e.g. \"ws://localhost:8080/chat\""],
        WEBSOCKET_EXAMPLE,
    ),
    builtin_doc!(
        "websocketSend",
        "Sends one text frame and returns 0, or Error for a handle with no live connection.",
        ["wsID" => "WebSocket identifier from websocketConnect", "message" => "Message to send"],
        WEBSOCKET_EXAMPLE,
    ),
    builtin_doc!(
        "websocketClose",
        "Closes the WebSocket connection and returns 0, also when it is closed already.",
        ["wsID" => "WebSocket identifier to close"],
        WEBSOCKET_EXAMPLE,
    ),
];

/// `terminal` built-in documentation. Prose only — types come from the
/// authoritative scheme in `builtins.rs`, joined by name.
pub(crate) static TERMINAL: &[BuiltinDoc] = &[
    builtin_doc!(
        "termReadKey",
        "Reads a single keypress from the terminal and returns it as a string, or an `Error` once the input has ended.",
        [],
        RAW_KEY_EXAMPLE,
    ),
    builtin_doc!(
        "termRawMode",
        "Enables (1) or disables (0) raw terminal input mode, so keypresses arrive unbuffered. An `Error` says why the terminal refused, such as input that is a file or a pipe.",
        ["enabled" => "1 to enable raw mode, 0 to restore cooked mode"],
        RAW_KEY_EXAMPLE,
    ),
    builtin_doc!(
        "termCols",
        "Returns the terminal width in columns, or an `Error` when the output is not a terminal that knows its size.",
        [],
        "print(\"width: ${termCols() ?: 80}\")",
    ),
    builtin_doc!(
        "termRows",
        "Returns the terminal height in rows, or an `Error` when the output is not a terminal that knows its size.",
        [],
        "print(\"height: ${termRows() ?: 24}\")",
    ),
    builtin_doc!(
        "termClear",
        "Clears the terminal screen. `Success(0)`, or an `Error` when the output refused the write.",
        [],
        "let cleared = termClear()\nprint(\"clear status: ${cleared}\")",
    ),
    builtin_doc!(
        "termMoveCursor",
        "Moves the terminal cursor to the given row and column. `Success(0)`, or an `Error` when the output refused the write.",
        ["row" => "Target row (1-based)", "col" => "Target column (1-based)"],
        CURSOR_EXAMPLE,
    ),
    builtin_doc!(
        "termHideCursor",
        "Hides the terminal cursor. `Success(0)`, or an `Error` when the output refused the write.",
        [],
        CURSOR_EXAMPLE,
    ),
    builtin_doc!(
        "termShowCursor",
        "Shows the terminal cursor. `Success(0)`, or an `Error` when the output refused the write.",
        [],
        CURSOR_EXAMPLE,
    ),
    builtin_doc!(
        "spawnProcess",
        "Spawns a process and reports stdout, stderr and exit events through the required callback. Returns a handle for the running process.",
        ["command" => "The command to execute", "callback" => "Required callback receiving (processID, eventType, data); event types are stdout (1), stderr (2) and exit (3)"],
        PROCESS_EXAMPLE,
    ),
    builtin_doc!(
        "spawnArgv",
        "Spawns `program` (found on `PATH`) with `args` in the directory `cwd` (`\"\"` for the current one) through no shell, with each stream set by `stdio`, and reports stdout, stderr and exit events through the required callback like spawnProcess. Returns `Result<int, string>`: a handle for awaitProcess, killProcess and cleanupProcess, or an `Error` naming the reason.",
        ["program" => "Program name or path", "args" => "Arguments, passed through unchanged", "cwd" => "Working directory, or \"\" for the current one", "stdio" => "Three strings for stdin, stdout and stderr: `\"pipe\"` delivers the stream to the callback, `\"null\"` closes it, `\"<path\"` reads stdin from a file and `\">path\"` writes stdout or stderr to a new file (created with O_CREAT|O_EXCL, so an existing file is an `Error`)", "callback" => "Required callback receiving (processID, eventType, data); event types are stdout (1), stderr (2) and exit (3)"],
        SPAWN_ARGV_EXAMPLE,
    ),
    builtin_doc!(
        "awaitProcess",
        "Waits for a spawned process to complete. Returns `Result<int, string>`: `Success` with its status, `0`..`255` for a normal exit, `-N` when POSIX signal `N` ended it (e.g. `-11` for `SIGSEGV`, `-6` for `SIGABRT`, `-9` for `SIGKILL`), `-9` when `killProcess` ended it on any platform; `Error` for a handle never issued or already released by cleanupProcess, for a process that the host reaped first, or when called from the process's own callback.",
        ["handle" => "Process ID from spawnProcess or spawnArgv"],
        PROCESS_EXAMPLE,
    ),
    builtin_doc!(
        "cleanupProcess",
        "Releases a process handle. A process still running is ended first, with every process it started, and its last events arrive before this returns. Call it once you no longer need the handle; awaitProcess and killProcess refuse it afterwards.",
        ["handle" => "Process ID from spawnProcess or spawnArgv"],
        PROCESS_EXAMPLE,
    ),
    builtin_doc!(
        "killProcess",
        "Ends a spawned process and every process it started, so a hung child can be timed out. Returns `Result<Unit, string>`: `Success` once the tree is ended, or when the process had already finished (its exit code is kept). A handle never issued or already released by cleanupProcess is an `Error`. After a kill, awaitProcess returns -9.",
        ["handle" => "Process ID from spawnProcess or spawnArgv"],
        KILL_EXAMPLE,
    ),
    builtin_doc!(
        "runArgv",
        "Runs `program` (found on `PATH`) with `args` in the directory `cwd` (`\"\"` for the current one) through no shell, waits for it, and captures its stdout, stderr and exit status. Each argument reaches the program exactly as given on every OS. Returns `Result<int, string>`: a handle for `runStatus`, `runSignal`, `runStdout` and `runStderr`, released by `runFree`. A program that cannot start is an `Error` naming the reason. Anything the program leaves running ends when it exits.",
        ["program" => "Program name or path", "args" => "Arguments, passed through unchanged", "cwd" => "Working directory, or \"\" for the current one"],
        RUN_EXAMPLE,
    ),
    builtin_doc!(
        "runStatus",
        "The normal exit code of a finished `runArgv` run (`0`..`255` on POSIX). Returns `Error` naming the signal when a POSIX signal ended the run (never colliding with `128 + N` exit codes), or for an unknown or freed handle.",
        ["handle" => "Handle from runArgv"],
        RUN_EXAMPLE,
    ),
    builtin_doc!(
        "runSignal",
        "The POSIX signal number that ended a finished `runArgv` run (`11` for `SIGSEGV`, `6` for `SIGABRT`, `9` for `SIGKILL`), or `0` for a normal exit (and on Windows). Returns `Error` for an unknown or freed handle.",
        ["handle" => "Handle from runArgv"],
        RUN_EXAMPLE,
    ),
    builtin_doc!(
        "runStdout",
        "Everything a finished `runArgv` run wrote to stdout, as text. Returns `Result<string, string>`; a run that wrote nothing is `Success(\"\")` and an unknown or freed handle is an `Error`.",
        ["handle" => "Handle from runArgv"],
        RUN_EXAMPLE,
    ),
    builtin_doc!(
        "runStderr",
        "Everything a finished `runArgv` run wrote to stderr, as text. Returns `Result<string, string>`; a run that wrote nothing is `Success(\"\")` and an unknown or freed handle is an `Error`.",
        ["handle" => "Handle from runArgv"],
        RUN_EXAMPLE,
    ),
    builtin_doc!(
        "runFree",
        "Releases a `runArgv` handle and its captured output. Returns `Result<int, string>`; an unknown or freed handle is an `Error`.",
        ["handle" => "Handle from runArgv"],
        RUN_EXAMPLE,
    ),
];

const RUN_EXAMPLE: &str = "match runArgv(\"git\", [\"rev-parse\", \"HEAD\"], \"\") {\n    Success { value } => {\n        print(\"${runStatus(value) ?: -1}: ${trim(runStdout(value) ?: \"\")}${runStderr(value) ?: \"\"}\")\n        let _freed = runFree(value)\n    }\n    Error { message: error } => print(error)\n}";
