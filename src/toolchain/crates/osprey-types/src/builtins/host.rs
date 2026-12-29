use super::{i, mono, res, s, u, Type, TypeEnv};

pub(super) fn files(e: &mut TypeEnv) {
    // File surface [BUILTIN-FILE].
    mono(e, "readFile", vec![s()], res(s()));
    mono(e, "writeFile", vec![s(), s()], res(i()));
}

pub(super) fn http(e: &mut TypeEnv) {
    http_client(e);
    http_server(e);
}

fn http_client(e: &mut TypeEnv) {
    mono(e, "httpCreateClient", vec![s(), i()], res(i()));
    mono(e, "httpCloseClient", vec![i()], res(i()));
    mono(e, "httpGet", vec![i(), s(), s()], res(i()));
    mono(e, "httpGetResponse", vec![i(), s(), s()], res(i()));
    mono(e, "httpPostResponse", vec![i(), s(), s(), s()], res(i()));
    mono(e, "httpResponseBody", vec![i()], res(s()));
    // [BUILTIN-HTTP-RESPONSE-BYTES] A binary body, NUL included, as bytes.
    mono(e, "httpResponseBodyBytes", vec![i()], res(Type::list(i())));
    mono(e, "httpResponseFree", vec![i()], res(i()));
    mono(e, "httpResponseStatus", vec![i()], res(i()));
    mono(e, "httpResponseHeader", vec![i(), s()], res(s()));
    // (clientId, path, body, headers) for POST/PUT; (clientId, path, headers) for DELETE.
    mono(e, "httpPost", vec![i(), s(), s(), s()], res(i()));
    mono(e, "httpPut", vec![i(), s(), s(), s()], res(i()));
    mono(e, "httpDelete", vec![i(), s(), s()], res(i()));
}

fn http_server(e: &mut TypeEnv) {
    mono(e, "httpCreateServer", vec![i(), s()], res(i()));
    // The C runtime calls this handler with the four request strings and reads
    // the returned record using the built-in HttpResponse layout.
    mono(
        e,
        "httpListen",
        vec![
            i(),
            Type::fun(vec![s(), s(), s(), s()], Type::prim("HttpResponse")),
        ],
        res(i()),
    );
    mono(e, "httpStopServer", vec![i()], res(i()));
    // [HTTP-SERVER-KEEPALIVE] The process outlives its entry while this listens.
    mono(e, "httpKeepAlive", vec![i()], res(i()));
    // [HTTP-SERVER-CLIENT-GONE] A long handler asks whether anyone still waits.
    mono(e, "httpClientGone", vec![], i());
}

pub(super) fn websocket(e: &mut TypeEnv) {
    mono(e, "websocketCreateServer", vec![i(), s(), s()], res(i()));
    mono(e, "websocketServerListen", vec![i()], res(i()));
    mono(e, "websocketServerBroadcast", vec![i(), s()], res(i()));
    mono(e, "websocketKeepAlive", vec![], u());
    mono(e, "websocketConnect", vec![s()], res(i()));
    mono(e, "websocketSend", vec![i(), s()], res(i()));
    mono(e, "websocketClose", vec![i()], res(i()));
}

/// The shared-frame writers of `native_scene.c` ([NATIVE-SHM-VIEW],
/// [NATIVE-SHM-SCENE], [NATIVE-SHM-ASK]). Typed builtins whose C signatures the
/// compiler fixes, so `@osprey/native` declares no raw extern and the registry
/// publishes it [PACKAGE-CAPABILITY-CONFINEMENT]. Each returns the C status.
pub(super) fn native_frame(e: &mut TypeEnv) {
    let f = Type::float;
    let shape = vec![i(), i(), f(), f(), f(), f(), f(), i(), i(), s()];
    mono(e, "nativeSceneShape", shape, i());
    let row = vec![i(), i(), i(), s(), i(), i(), f(), f(), f(), f(), i()];
    mono(e, "nativeViewRow", row, i());
    let extend = vec![i(), f(), f(), f(), i(), i(), s()];
    mono(e, "nativeViewExtend", extend, i());
    mono(e, "nativeAsk", vec![i(), i(), s()], i());
}

/// The Cast sender's transport ([FFI-TLS-CLIENT], [FFI-FILE-SERVER],
/// [FFI-MEDIA-RENDER]): TLS sessions as hex bytes, the local route to a host,
/// the one-file HTTP server and the visualiser render. Typed builtins whose C
/// signatures the compiler fixes, so `@osprey/chromecast` declares no raw
/// extern and the registry classifies each one [PACKAGE-CAPABILITY-CONFINEMENT].
pub(super) fn transport(e: &mut TypeEnv) {
    mono(e, "tlsConnect", vec![s(), i(), i()], res(i()));
    mono(e, "tlsSendHex", vec![i(), s()], res(i()));
    mono(e, "tlsRecvHex", vec![i(), i(), i()], res(s()));
    mono(e, "tlsStatus", vec![i()], res(i()));
    mono(e, "tlsClose", vec![i()], res(i()));
    mono(e, "netLocalAddress", vec![s(), i()], res(s()));
    mono(e, "fileServerStart", vec![s(), s(), s()], res(i()));
    mono(e, "fileServerStop", vec![i()], res(i()));
    mono(e, "mediaRender", vec![s()], res(s()));
    mono(e, "mediaUnrender", vec![s()], res(i()));
}

pub(super) fn terminal(e: &mut TypeEnv) {
    mono(e, "termReadKey", vec![], res(s()));
    mono(e, "termRawMode", vec![i()], res(u()));
    mono(e, "termCols", vec![], res(i()));
    mono(e, "termRows", vec![], res(i()));
    mono(e, "termClear", vec![], res(i()));
    mono(e, "termMoveCursor", vec![i(), i()], res(i()));
    mono(e, "termHideCursor", vec![], res(i()));
    mono(e, "termShowCursor", vec![], res(i()));
    processes(e);
}

fn processes(e: &mut TypeEnv) {
    // External process control [BUILTIN-PROCESS]: spawning can fail before a
    // handle exists, and await on a handle that is dead or in its own callback.
    mono(
        e,
        "spawnProcess",
        vec![s(), Type::fun(vec![i(), i(), s()], u())],
        res(i()),
    );
    mono(e, "awaitProcess", vec![i()], res(i()));
    mono(e, "cleanupProcess", vec![i()], u());
    // [BUILTIN-PROCESS-KILL] Ends the process and its whole tree; Error for a
    // handle never issued or already released.
    mono(e, "killProcess", vec![i()], res(u()));
    // [BUILTIN-PROCESS-ARGV] A program from an argv list, no shell, captured
    // to completion; the handle is read by the accessors and freed by runFree.
    mono(e, "runArgv", vec![s(), Type::list(s()), s()], res(i()));
    // [BUILTIN-PROCESS-SPAWN-ARGV] argv with no shell, a cwd and file stdio,
    // streaming events to the callback like spawnProcess (#786).
    mono(
        e,
        "spawnArgv",
        vec![
            s(),
            Type::list(s()),
            s(),
            Type::list(s()),
            Type::fun(vec![i(), i(), s()], u()),
        ],
        res(i()),
    );
    mono(e, "runStatus", vec![i()], res(i()));
    mono(e, "runSignal", vec![i()], res(i()));
    mono(e, "runStdout", vec![i()], res(s()));
    mono(e, "runStderr", vec![i()], res(s()));
    mono(e, "runFree", vec![i()], res(i()));
}

/// The parameter index built-in `name`'s C runtime calls back through, when
/// it has one ([BUILTIN-PROCESS], [BUILTIN-PROCESS-SPAWN-ARGV]).
#[must_use]
pub fn c_callback_slot(name: &str) -> Option<usize> {
    match name {
        "httpListen" | "spawnProcess" => Some(1),
        "spawnArgv" => Some(4),
        _ => None,
    }
}

/// Whether built-in `name` hands one of its arguments to C as a callback
/// (`httpListen`, `spawnProcess`, `spawnArgv`) rather than to an Osprey-side
/// inline combinator (`map`, `fold`, `forEach`, `test`, `gpuMap`).
/// Implements [ERR-FIBER] and [EFFECTS-INSTANCE].
pub(crate) fn has_c_callback(name: &str) -> bool {
    c_callback_slot(name).is_some()
}

/// Whether argument `index` of `name` is that callback.
pub(crate) fn is_c_callback_slot(name: &str, index: usize) -> bool {
    c_callback_slot(name) == Some(index)
}

/// Whether built-in `name` needs what is written in its own call: a callback
/// that is shown to end, or the list literal whose conditions a test names
/// ([TESTING-ASSERT-ALL]). A function that only forwards to it has neither.
pub(crate) fn reads_its_call(name: &str) -> bool {
    has_c_callback(name) || matches!(name, "expectAll" | "checkAll")
}

/// Whether built-in `name` takes its values by place only, so naming one is
/// refused with the form to write instead [BUILTIN-MIN-MAX-TYPE].
pub(crate) fn takes_no_names(name: &str) -> bool {
    matches!(name, "min" | "max")
}
