//! The capability sandbox: `--sandbox` / `--no-http` / `--no-websocket` /
//! `--no-fs` / `--no-ffi` gate which built-in capabilities a program may use.
//! Enforcement is a pre-codegen pass over the parsed program: a gated builtin
//! referenced anywhere (or an `extern` declaration under `--no-ffi`) is a
//! compile error, so untrusted code is rejected before any IR exists.
//! Implements [SECURITY-CAPABILITY-GATES] and [SECURITY-FFI-GATE].

use osprey_ast::{Program, Stmt};

/// Which capability groups the invocation allows. Everything defaults to on;
/// `--sandbox` turns every group off at once.
#[expect(
    clippy::struct_excessive_bools,
    reason = "a capability sandbox is by nature a set of independent on/off switches"
)]
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    /// Permit HTTP and raw network operations.
    pub http: bool,
    /// Permit WebSocket operations.
    pub websocket: bool,
    /// Permit filesystem access.
    pub fs: bool,
    /// Permit foreign declarations.
    pub ffi: bool,
    /// Permit child process creation and management.
    pub process: bool,
}

impl Policy {
    /// Return a policy that grants every capability.
    #[must_use]
    pub fn allow_all() -> Policy {
        Policy {
            http: true,
            websocket: true,
            fs: true,
            ffi: true,
            process: true,
        }
    }

    /// `--sandbox`: every risky capability off.
    #[must_use]
    pub fn sandbox() -> Policy {
        Policy {
            http: false,
            websocket: false,
            fs: false,
            ffi: false,
            process: false,
        }
    }
}

/// Builtins that use HTTP.
pub const HTTP_FNS: &[&str] = &[
    "httpCreateServer",
    "httpListen",
    "httpStopServer",
    "httpClientGone",
    "httpKeepAlive",
    "httpCreateClient",
    "httpGet",
    "httpPost",
    "httpPut",
    "httpDelete",
    "httpCloseClient",
    "httpGetResponse",
    "httpPostResponse",
    "httpResponseStatus",
    "httpResponseBody",
    "httpResponseBodyBytes",
    "httpResponseHeader",
    "httpResponseFree",
];
/// Builtins that use a WebSocket.
pub const WEBSOCKET_FNS: &[&str] = &[
    "websocketConnect",
    "websocketSend",
    "websocketKeepAlive",
    "websocketClose",
    "websocketCreateServer",
    "websocketServerListen",
    "websocketServerBroadcast",
];
const FS_FNS: &[&str] = &[
    "readFile",
    "readFileBytes",
    "fileSize",
    "writeFile",
    "writeFileBytes",
    "loadTensor",
    "gpuLoadTensor",
    "gpuLoad",
    "gpuMapFile",
    "listDir",
    "kindOf",
    "makeDir",
    "pathKind",
    "fileMode",
    "linkCount",
    "removeFile",
    "removeTree",
    "renamePath",
    "makeDirExclusive",
    "findOnPath",
];
/// Raw TLS sessions, the local route and the file server: network reach beyond
/// HTTP, gated with it.
pub const NETWORK_FNS: &[&str] = &[
    "tlsConnect",
    "tlsSendHex",
    "tlsRecvHex",
    "tlsStatus",
    "tlsClose",
    "netLocalAddress",
    "fileServerStart",
    "fileServerStop",
];
/// Builtins that manage child processes.
pub const PROCESS_FNS: &[&str] = &[
    "spawnProcess",
    "spawnArgv",
    "awaitProcess",
    "cleanupProcess",
    "killProcess",
    "runArgv",
    "runStatus",
    "runSignal",
    "runStdout",
    "runStderr",
    "runFree",
];
/// The visualiser render runs ffmpeg, so it is process spawning.
pub const MEDIA_FNS: &[&str] = &["mediaRender", "mediaUnrender"];
/// The transport builtins that read a file: the file server and the render.
const TRANSPORT_FILE_FNS: &[&str] = &["fileServerStart", "mediaRender"];

/// Every policy violation in `program`, as ready-to-print messages. Empty means
/// the program is allowed to compile under `policy`.
#[must_use]
pub fn violations(program: &Program, policy: Policy) -> Vec<String> {
    violations_with_ffi(program, policy, |_| false, false)
}

/// The browser sandbox permits typed web notifications and the selected UI host imports.
#[must_use]
pub fn browser_violations(program: &Program, host_import: fn(&str) -> bool) -> Vec<String> {
    violations_with_ffi(
        program,
        Policy::sandbox(),
        |name| crate::wasm_abi::is_web_import(name) || host_import(name),
        crate::wasm_abi::dispatcher(program).is_some(),
    )
}

fn violations_with_ffi(
    program: &Program,
    policy: Policy,
    permit_extern: impl Fn(&str) -> bool + Copy,
    virtual_read: bool,
) -> Vec<String> {
    let idents = crate::referenced_idents(program);
    let mut out = Vec::new();
    let gated: &[(bool, &[&str], &str)] = &[
        (policy.http, HTTP_FNS, "--no-http"),
        (policy.http, NETWORK_FNS, "--no-http"),
        (policy.websocket, WEBSOCKET_FNS, "--no-websocket"),
        (policy.fs, FS_FNS, "--no-fs"),
        (policy.process, PROCESS_FNS, "--sandbox"),
        (policy.process, MEDIA_FNS, "--sandbox"),
        (policy.fs, TRANSPORT_FILE_FNS, "--no-fs"),
    ];
    for (allowed, fns, flag) in gated {
        if *allowed {
            continue;
        }
        for f in fns.iter().filter(|f| idents.contains(**f)) {
            if virtual_read && *f == "readFile" {
                continue;
            }
            out.push(format!("security: `{f}` is disabled by {flag}"));
        }
    }
    if !policy.ffi {
        extern_violations(&program.statements, permit_extern, &mut out);
    }
    out
}

/// `--no-ffi`: any `extern` declaration (including inside modules) is rejected.
/// [SECURITY-FFI-GATE]
fn extern_violations(
    statements: &[Stmt],
    permit: impl Fn(&str) -> bool + Copy,
    out: &mut Vec<String>,
) {
    for s in statements {
        match s {
            Stmt::Extern { name, .. } if !permit(name) => out.push(format!(
                "security: extern function `{name}` is disabled by --no-ffi"
            )),
            Stmt::Module { body, .. } => {
                for item in body {
                    extern_violations(std::slice::from_ref(item.declaration.as_ref()), permit, out);
                }
            }
            Stmt::Namespace { body, .. } => extern_violations(body, permit, out),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(src: &str) -> Program {
        osprey_syntax::parse_program(src).program
    }

    fn refs(names: &[&str]) -> Program {
        use std::fmt::Write as _;
        let mut source = String::new();
        for (index, name) in names.iter().enumerate() {
            writeln!(source, "let gated{index} = {name}").unwrap_or_default();
        }
        prog(&source)
    }

    #[test]
    fn allow_all_and_sandbox_set_every_switch() {
        let all = Policy::allow_all();
        assert!(all.http && all.websocket && all.fs && all.ffi && all.process);
        let none = Policy::sandbox();
        assert!(!none.http && !none.websocket && !none.fs && !none.ffi && !none.process);
        // A `Copy` policy survives being passed by value.
        let copy = all;
        assert!(copy.fs && all.fs);
    }

    #[test]
    fn allow_all_permits_gated_builtins() {
        let src = "let f = readFile(\"a.txt\")\nlet p = spawnProcess(\"echo hi\", f)\n";
        assert_eq!(
            violations(&prog(src), Policy::allow_all()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn no_fs_flags_file_builtins_only() {
        let mut policy = Policy::allow_all();
        policy.fs = false;
        let v = violations(
            &prog(
                "let b = readFileBytes(\"a\", 0, 1)\nlet c = readFile(\"a.txt\")\nlet n = fileSize(\"a.txt\")\nlet w = writeFile(\"b\", c)\nlet wb = writeFileBytes(\"b.bin\", [0, 255])\nlet m: Result<GpuBuffer<float32>, string> = gpuMapFile(\"m\", 0, 1)\nlet t = loadTensor(\"m\", \"w\")\nlet g = gpuLoadTensor(\"m\", \"w\")\nlet r = gpuLoad(\"m\", 0, 1)\nlet d = listDir(\".\")\nlet k = kindOf(\".\")\nlet md = makeDir(\"d\")\nlet pk = pathKind(\".\")\nlet fm = fileMode(\".\")\nlet lc = linkCount(\".\")\nlet rf = removeFile(\"b\")\nlet rt = removeTree(\"d\")\nlet rn = renamePath(\"a\", \"b\")\nlet mx = makeDirExclusive(\"x\")\nlet fp = findOnPath(\"git\")\n",
            ),
            policy,
        );
        assert_eq!(
            v.len(),
            20,
            "every builtin that reads or writes a file is gated: {v:?}"
        );
        assert!(v.iter().all(|m| m.contains("--no-fs")));
        for f in FS_FNS {
            assert!(v.iter().any(|m| m.contains(f)), "{f} is not gated: {v:?}");
        }
        // HTTP/process still allowed under --no-fs.
        assert_eq!(
            violations(&prog("let p = spawnProcess(\"echo\", f)\n"), policy),
            Vec::<String>::new()
        );
    }

    #[test]
    fn no_http_and_no_websocket_are_independent() {
        // [SECURITY-CAPABILITY-GATES] Every network builtin belongs to
        // exactly its own independently controlled capability group.
        only_flag_gates(HTTP_FNS, "--no-http", |policy| policy.http = false);
        only_flag_gates(NETWORK_FNS, "--no-http", |policy| policy.http = false);
        // websocket builtin is NOT gated when only http is off.
        let mut http_off = Policy::allow_all();
        http_off.http = false;
        assert_eq!(
            violations(&prog("let c = websocketConnect(\"ws://x\")\n"), http_off),
            Vec::<String>::new()
        );

        only_flag_gates(WEBSOCKET_FNS, "--no-websocket", |policy| {
            policy.websocket = false;
        });
    }

    /// Every builtin in `names` is gated by exactly its own capability:
    /// switching only that capability off refuses each one by name.
    fn only_flag_gates(names: &[&str], flag: &str, off: impl FnOnce(&mut Policy)) {
        let mut policy = Policy::allow_all();
        off(&mut policy);
        let messages = violations(&refs(names), policy);
        assert_eq!(messages.len(), names.len());
        assert!(names.iter().all(|name| {
            messages
                .iter()
                .any(|message| message == &format!("security: `{name}` is disabled by {flag}"))
        }));
    }

    #[test]
    fn sandbox_flags_process_builtins() {
        only_flag_gates(PROCESS_FNS, "--sandbox", |policy| policy.process = false);
        let v = violations(
            &prog("let p = spawnProcess(\"echo hi\", h)\n"),
            Policy::sandbox(),
        );
        assert!(v
            .iter()
            .any(|m| m.contains("spawnProcess") && m.contains("--sandbox")));
        let mut process_off = Policy::allow_all();
        process_off.process = false;
        let messages = violations(&refs(MEDIA_FNS), process_off);
        assert_eq!(messages.len(), MEDIA_FNS.len());
        assert!(messages
            .iter()
            .any(|m| m == "security: `mediaRender` is disabled by --sandbox"));
        // Serving or rendering a file reads it, so --no-fs refuses both too.
        let mut fs_off = Policy::allow_all();
        fs_off.fs = false;
        let fs = violations(
            &refs(&["fileServerStart", "mediaRender", "tlsConnect"]),
            fs_off,
        );
        assert_eq!(fs.len(), 2, "{fs:?}");
        assert!(fs
            .iter()
            .all(|m| m.ends_with("is disabled by --no-fs") && !m.contains("tlsConnect")));
    }

    #[test]
    fn no_ffi_rejects_extern_declarations_including_in_modules() {
        // [SECURITY-FFI-GATE]
        let mut policy = Policy::allow_all();
        policy.ffi = false;
        let src = "extern fn sqlite3_open(filename: string, ppDb: Ptr) -> int\n\
                   module Ffi { export extern fn log(message: string) }\n\
                   namespace Sys { extern fn exit(code: int) -> int }\n";
        let v = violations(&prog(src), policy);
        assert_eq!(v.len(), 3, "top/module/namespace externs all gated: {v:?}");
        assert!(v.iter().all(|m| m.contains("--no-ffi")));
        assert!(v.iter().any(|m| m.contains("sqlite3_open")));
        assert!(v.iter().any(|m| m.contains("log")));
        assert!(v.iter().any(|m| m.contains("exit")));
        // ffi allowed => the same externs compile.
        assert_eq!(
            violations(&prog(src), Policy::allow_all()),
            Vec::<String>::new()
        );
        // Two externs each get their own message.
        let two = "extern fn a() -> int\nextern fn b() -> int\n";
        assert_eq!(violations(&prog(two), policy).len(), 2);
    }
}
