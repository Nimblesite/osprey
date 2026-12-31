//! The table of runtime builtins: the C symbol, parameters and return discipline
//! each lowers to.
use crate::llty::LType;

mod json_and_term;

/// How a runtime builtin's raw C return becomes an Osprey value.
#[derive(Clone, Copy)]
pub(super) enum Ret {
    /// Plain `i64` (status, handle, count, exit code).
    Int,
    /// Plain `double`.
    Float,
    /// Plain `i8*` string, taken as-is — the caller owns it. The type has no
    /// failure, so the runtime never answers null: a refused text ends the run
    /// [MEM-REFUSED-STOP].
    Str,
    /// `Option<string>`: the C `i8*` is `Some { value }` when non-null, `None` when null (`input()`).
    OptionStr,
    /// A fresh `List<string>` (`osp_string_list`), the caller owns it.
    Strs,
    /// `void` — yields Unit.
    Unit,
    /// C `i64` status discarded by a language-level Unit function.
    StatusUnit,
    /// `Result<int, _>`: the C `i64` is the success value; `< 0` ⇒ Error,
    /// with the same fallback rule as `ResultStr`.
    ResultInt(Option<&'static str>),
    /// `Result<int, string>`: a C `i64` that may be negative on success, so
    /// only `OSP_NO_STATUS` (`io_error.h`) ⇒ Error, with the recorded reason.
    ResultStatus,
    /// `Result<Unit, _>`: a C `i64` status, `< 0` ⇒ Error, with the same
    /// fallback rule as `ResultStr`.
    ResultUnit(Option<&'static str>),
    /// `Result<string, _>`: the C `i8*` is the success value; `null` ⇒ Error.
    /// `Some(msg)` is the FALLBACK reason, used only when the call recorded
    /// none of its own on the failure channel [BUILTIN-FILE-ERRMSG].
    ResultStr(Option<&'static str>),
    /// `Result<List<float>, _>`: the C `i8*` is a fresh float list; `null` ⇒
    /// Error, with the same fallback rule as `ResultStr`.
    ResultFloats(Option<&'static str>),
    /// A fresh `List<int>` handle, or NULL with the reason recorded.
    ResultInts(Option<&'static str>),
    /// `Result<List<string>, _>`: the C `i8*` is a fresh managed-string list;
    /// `null` ⇒ Error, with the same fallback rule as `ResultStr`.
    ResultStrs(Option<&'static str>),
}

/// One builtin's lowering: its C symbol, parameter LLVM types, and return
/// discipline. A `Ptr` parameter is a string/handle/callback travelling as `i8*`.
#[derive(Clone, Copy)]
pub(super) struct Sig {
    pub(super) cname: &'static str,
    pub(super) params: &'static [LType],
    pub(super) ret: Ret,
}

/// The runtime-builtin table — `None` if `name` is not one (so the caller falls
/// through to a user call). Returns are read from the C signatures in
/// `runtime/system_runtime.c`, `http_*_runtime.c`, `json_runtime.c`; every
/// `Result<int>` builtin shares the `< 0 ⇒ Error` convention, every
/// `Result<string>` the `null ⇒ Error` one.
pub(super) fn lookup(name: &str) -> Option<Sig> {
    use LType::{Ptr, Str};
    let sig = |cname, params, ret| Sig { cname, params, ret };
    Some(match name {
        // --- cryptographically-secure random + stdin (random_runtime.c) ---
        // [BUILTIN-RANDOM] uniform non-negative int; [BUILTIN-RANDOM-BELOW]
        // unbiased [0, n) (negative ⇒ Error per ResultInt); [BUILTIN-INPUT]
        // one stdin line as a string.
        "random" => sig(
            "osp_random",
            &[],
            Ret::ResultInt(Some("random: the OS entropy source failed")),
        ),
        "randomBelow" => sig(
            "osp_random_below",
            &[I64],
            Ret::ResultInt(Some(
                "randomBelow: the bound is not positive, or the OS entropy source failed",
            )),
        ),
        "input" => sig("osp_input", &[], Ret::OptionStr),
        // [BUILTIN-PROCESS-ARGS] [BUILTIN-PROCESS-ENV] (string_runtime_list.c)
        "args" => sig("osp_process_args", &[], Ret::Strs),
        "env" => sig(
            "osp_process_env",
            &[Str],
            Ret::ResultStr(Some("env: variable is not set")),
        ),
        // --- file I/O [BUILTIN-FILE] (system_runtime.c) ---
        "readFile" => sig("read_file", &[Str], Ret::ResultStr(Some("File read error"))),
        "writeFile" => sig("write_file", &[Str, Str], Ret::ResultInt(None)),
        // [BUILTIN-FILE-TENSOR] (tensor_file.c): host floats, no GpuBuffer.
        "loadTensor" => sig(
            "osprey_load_tensor",
            &[Str, Str],
            Ret::ResultFloats(Some("loadTensor: could not read the tensor")),
        ),
        // [BUILTIN-FILE-BYTES] (tensor_list.c): binary bytes as List<int>.
        "readFileBytes" => sig(
            "osprey_read_file_bytes",
            &[Str, I64, I64],
            Ret::ResultInts(Some("readFileBytes: could not read the file")),
        ),
        // [BUILTIN-FILE-WRITE-BYTES] (tensor_list.c): a List<int> of 0..=255 as a binary file.
        "writeFileBytes" => sig("osprey_write_file_bytes", &[Str, Ptr], Ret::ResultInt(None)),
        // [BUILTIN-FILE-SIZE] (tensor_list.c): a regular file's byte length.
        "fileSize" => sig("osprey_file_size", &[Str], Ret::ResultInt(None)),
        // [BUILTIN-FILE-LISTDIR] (file_runtime.c): one directory's entries as
        // full child paths; directories carry a trailing separator.
        "listDir" => sig(
            "osprey_list_dir",
            &[Str],
            Ret::ResultStrs(Some("listDir: could not read the directory")),
        ),
        // [BUILTIN-FILE-KIND] (file_runtime.c): "dir", "file" or "other".
        "kindOf" => sig(
            "osprey_kind_of",
            &[Str],
            Ret::ResultStr(Some("kindOf: could not state the path")),
        ),
        // [BUILTIN-FILE-MAKEDIR] (file_runtime.c): one directory, idempotent.
        "makeDir" => sig("osprey_make_dir", &[Str], Ret::ResultInt(None)),
        // --- shell-free path and host builtins (file_paths_*.h, host_info.h) [#519] ---
        "pathKind" => sig(
            "osprey_path_kind",
            &[Str],
            Ret::ResultStr(Some("pathKind: could not state the path")),
        ),
        "fileMode" => sig("osprey_file_mode", &[Str], Ret::ResultInt(None)),
        "linkCount" => sig("osprey_link_count", &[Str], Ret::ResultInt(None)),
        "removeFile" => sig("osprey_remove_file", &[Str], Ret::ResultInt(None)),
        "removeTree" => sig("osprey_remove_tree", &[Str], Ret::ResultInt(None)),
        "renamePath" => sig("osprey_rename_path", &[Str, Str], Ret::ResultInt(None)),
        "makeDirExclusive" => sig("osprey_make_dir_exclusive", &[Str], Ret::ResultInt(None)),
        "tempDir" => sig("osprey_temp_dir", &[], Ret::Str),
        "findOnPath" => sig(
            "osprey_find_on_path",
            &[Str],
            Ret::ResultStr(Some("findOnPath: not found on PATH")),
        ),
        "osName" => sig("osprey_os_name", &[], Ret::Str),
        "nowUnixMillis" => sig("osprey_now_unix_millis", &[], Ret::Int),
        "monotonicMillis" => sig("osprey_monotonic_millis", &[], Ret::Int),
        "secureRandomBytes" => sig(
            "osprey_secure_random_bytes",
            &[I64],
            Ret::ResultInts(Some("secureRandomBytes: no bytes drawn")),
        ),
        // --- processes [BUILTIN-PROCESS] (system_runtime.c); arg 2 is callback ---
        "spawnProcess" => sig(
            "spawn_process_with_handler",
            &[Str, Ptr],
            Ret::ResultInt(None),
        ),
        "awaitProcess" => sig("fiber_await_process", &[I64], Ret::ResultStatus),
        "cleanupProcess" => sig("fiber_cleanup_process", &[I64], Ret::Unit),
        "killProcess" => sig(
            "fiber_kill_process",
            &[I64],
            Ret::ResultUnit(Some("killProcess: the process could not be ended")),
        ),
        // [BUILTIN-PROCESS-ARGV] (process_capture.h): argv, no shell, captured.
        "runArgv" => sig("osprey_run_argv", &[Str, Ptr, Str], Ret::ResultInt(None)),
        // [BUILTIN-PROCESS-SPAWN-ARGV]: runArgv's prefix, file stdio, then the
        // callback (slot 4), streaming like spawnProcess.
        "spawnArgv" => sig(
            "spawn_argv_with_handler",
            &[Str, Ptr, Str, Ptr, Ptr],
            Ret::ResultInt(None),
        ),
        "runStatus" => sig("osprey_run_status", &[I64], Ret::ResultInt(None)),
        "runSignal" => sig("osprey_run_signal", &[I64], Ret::ResultInt(None)),
        "runStdout" => sig("osprey_run_stdout", &[I64], Ret::ResultStr(None)),
        "runStderr" => sig("osprey_run_stderr", &[I64], Ret::ResultStr(None)),
        "runFree" => sig("osprey_run_free", &[I64], Ret::ResultInt(None)),
        // `sleep(ms)` is milliseconds via the fiber runtime. Its native status
        // is discarded by the Unit language surface [CONCURRENCY-SLEEP].
        "sleep" => sig("fiber_sleep", &[I64], Ret::StatusUnit),
        _ => return http_and_ws_lookup(name),
    })
}

/// A name, and how it is lowered.
type Row = (&'static str, Sig);

const fn row(name: &'static str, cname: &'static str, params: &'static [LType], ret: Ret) -> Row {
    (name, Sig { cname, params, ret })
}

/// The row of `rows` for `name`.
fn row_of(rows: &[Row], name: &str) -> Option<Sig> {
    rows.iter()
        .find(|(known, _)| *known == name)
        .map(|(_, sig)| *sig)
}

const I64: LType = LType::I64;
const STR: LType = LType::Str;

/// HTTP server/client (`http_*_runtime.c`) and WebSocket (`websocket_*_runtime.c`).
const HTTP_AND_WS: &[Row] = &[
    // --- HTTP server/client (http_*_runtime.c); httpListen arg1 is the handler ---
    row(
        "httpCreateServer",
        "http_create_server",
        &[I64, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpListen",
        "http_listen",
        &[I64, LType::Ptr],
        Ret::ResultInt(None),
    ),
    row(
        "httpStopServer",
        "http_stop_server",
        &[I64],
        Ret::ResultInt(None),
    ),
    row("httpClientGone", "http_client_gone", &[], Ret::Int),
    row(
        "httpKeepAlive",
        "http_keep_alive",
        &[I64],
        Ret::ResultInt(None),
    ),
    row(
        "httpCreateClient",
        "http_create_client",
        &[STR, I64],
        Ret::ResultInt(None),
    ),
    row(
        "httpGet",
        "http_get",
        &[I64, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpPost",
        "http_post",
        &[I64, STR, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpPut",
        "http_put",
        &[I64, STR, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpDelete",
        "http_delete",
        &[I64, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpCloseClient",
        "http_close_client",
        &[I64],
        Ret::ResultInt(None),
    ),
    row(
        "httpGetResponse",
        "http_get_response",
        &[I64, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpPostResponse",
        "http_post_response",
        &[I64, STR, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "httpResponseStatus",
        "http_response_status",
        &[I64],
        Ret::ResultInt(None),
    ),
    row(
        "httpResponseBody",
        "http_response_body",
        &[I64],
        Ret::ResultStr(None),
    ),
    row(
        "httpResponseBodyBytes",
        "http_response_body_bytes",
        &[I64],
        Ret::ResultInts(None),
    ),
    row(
        "httpResponseHeader",
        "http_response_header",
        &[I64, STR],
        Ret::ResultStr(None),
    ),
    row(
        "httpResponseFree",
        "http_response_free",
        &[I64],
        Ret::ResultInt(None),
    ),
    // --- WebSocket text transport (websocket_*_runtime.c) [BUILTIN-WEBSOCKET] ---
    row(
        "websocketCreateServer",
        "websocket_create_server",
        &[I64, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "websocketServerListen",
        "websocket_server_listen",
        &[I64],
        Ret::ResultInt(None),
    ),
    row(
        "websocketServerBroadcast",
        "websocket_server_broadcast",
        &[I64, STR],
        Ret::ResultInt(None),
    ),
    row("websocketKeepAlive", "websocket_keep_alive", &[], Ret::Unit),
    row(
        "websocketConnect",
        "websocket_connect",
        &[STR],
        Ret::ResultInt(None),
    ),
    row(
        "websocketSend",
        "websocket_send",
        &[I64, STR],
        Ret::ResultInt(None),
    ),
    row(
        "websocketClose",
        "websocket_close",
        &[I64],
        Ret::ResultInt(None),
    ),
];

fn http_and_ws_lookup(name: &str) -> Option<Sig> {
    row_of(HTTP_AND_WS, name)
        .or_else(|| row_of(json_and_term::JSON, name))
        .or_else(|| row_of(json_and_term::TERMINAL, name))
        .or_else(|| native_lookup(name))
}

/// The cast transport (`tls_client_runtime.c`, `file_server_runtime.c`, `media_render.c`).
const CAST: &[Row] = &[
    row(
        "tlsConnect",
        "osprey_tls_connect",
        &[STR, I64, I64],
        Ret::ResultInt(None),
    ),
    row(
        "tlsSendHex",
        "osprey_tls_send_hex",
        &[I64, STR],
        Ret::ResultInt(None),
    ),
    row(
        "tlsRecvHex",
        "osprey_tls_recv_hex",
        &[I64, I64, I64],
        Ret::ResultStr(None),
    ),
    row(
        "tlsStatus",
        "osprey_tls_status",
        &[I64],
        Ret::ResultInt(None),
    ),
    row("tlsClose", "osprey_tls_close", &[I64], Ret::ResultInt(None)),
    row(
        "netLocalAddress",
        "osprey_net_local_address",
        &[STR, I64],
        Ret::ResultStr(None),
    ),
    row(
        "fileServerStart",
        "osprey_file_server_start",
        &[STR, STR, STR],
        Ret::ResultInt(None),
    ),
    row(
        "fileServerStop",
        "osprey_file_server_stop",
        &[I64],
        Ret::ResultInt(None),
    ),
    row(
        "mediaRender",
        "osprey_media_render",
        &[STR],
        Ret::ResultStr(None),
    ),
    row(
        "mediaUnrender",
        "osprey_media_unrender",
        &[STR],
        Ret::ResultInt(None),
    ),
];

/// The shared frame writers (`native_scene.c`) [NATIVE-SHM-VIEW]: typed builtins whose C
/// signatures the compiler fixes, so no package declares a raw `extern` for them.
fn native_lookup(name: &str) -> Option<Sig> {
    use LType::Str;
    const DOUBLE: LType = LType::F64;
    let sig = |cname, params, ret| Sig { cname, params, ret };
    Some(match name {
        "nativeSceneShape" => sig(
            "osp_native_scene_shape",
            &[
                I64, I64, DOUBLE, DOUBLE, DOUBLE, DOUBLE, DOUBLE, I64, I64, Str,
            ],
            Ret::Int,
        ),
        "nativeViewRow" => sig(
            "osp_native_view_row",
            &[
                I64, I64, I64, Str, I64, I64, DOUBLE, DOUBLE, DOUBLE, DOUBLE, I64,
            ],
            Ret::Int,
        ),
        "nativeViewExtend" => sig(
            "osp_native_view_extend",
            &[I64, DOUBLE, DOUBLE, DOUBLE, I64, I64, Str],
            Ret::Int,
        ),
        "nativeAsk" => sig("osp_native_ask", &[I64, I64, Str], Ret::Int),
        _ => return row_of(CAST, name),
    })
}
