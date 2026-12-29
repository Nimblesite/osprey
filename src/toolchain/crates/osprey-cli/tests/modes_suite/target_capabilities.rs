//! Target restrictions fail before LLVM or an external toolchain is invoked.
use std::path::Path;
use std::process::{Command, Output};

/// Every target whose host or runtime cannot provide the full native surface.
/// The Mac slice is held to the iPhone rules so one program serves both.
/// [IOS-TARGET-MACOS]
const RESTRICTED_TARGETS: [&str; 6] = [
    "wasm32",
    "ios",
    "ios-sim",
    "macos",
    "android-arm64",
    "android-x64",
];

/// Runs the compiler on an existing program file for `target`.
fn compile_file(path: &Path, target: &str) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_osprey"))
        .args([path.as_os_str(), "--llvm".as_ref()])
        .arg(format!("--target={target}"))
        .output()
}

fn compile(source: &str, target: &str) -> std::io::Result<Output> {
    compile_as("check.osp", source, target)
}

/// Compiles `source`, in a file named `file`, whose ending says its flavor.
fn compile_as(file: &str, source: &str, target: &str) -> std::io::Result<Output> {
    let directory = std::env::temp_dir().join(format!(
        "osprey_target_caps_{}_{}",
        std::process::id(),
        // A Dart file's namespace is its folder's name, so digits only.
        format!("{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_digit(), "")
    ));
    std::fs::create_dir_all(&directory)?;
    let input = directory.join(file);
    std::fs::write(&input, source)?;
    let output = compile_file(&input, target);
    std::fs::remove_dir_all(directory)?;
    output
}

/// [IOS-HOST-ABI] [ANDROID-HOST-ABI] A library publishes what its entry file
/// declares. The runtime that a Clojure or Dart file is bundled with is
/// declared in the compiler's own source.
#[test]
fn bundled_runtime_functions_never_cross_the_boundary() -> std::io::Result<()> {
    let clojure = "(defn scale [n] (* n 3))\n(println (scale 2))\n";
    let dart = "int scale(int n) => n * 3;\nvoid main() { print(scale(2)); }\n";
    let osprey = "fn scale(n: int) -> int = wrapMul(n, 3)\nprint(scale(2))\n";
    for target in RESTRICTED_TARGETS.iter().filter(|name| **name != "wasm32") {
        for (file, source, own) in [
            ("scale.clj", clojure, &[][..]),
            ("scale.dart", dart, &["scale"][..]),
            ("scale.osp", osprey, &["scale"][..]),
        ] {
            let ir = succeeded(&compile_as(file, source, target)?);
            let exports: Vec<&str> = ir
                .lines()
                .filter(|line| line.starts_with("define "))
                .filter_map(|line| line.split_once(" @osprey_")?.1.split_once('('))
                .map(|(name, _)| name)
                .filter(|name| !["host_abi_version", "release_string", "main"].contains(name))
                .collect();
            let agree = |(export, own): (&&str, &&str)| export.ends_with(own);
            assert!(
                exports.len() == own.len() && exports.iter().zip(own).all(agree),
                "{file} on {target}: {exports:?}"
            );
            assert!(ir.contains(" @osprey_main("), "{file} on {target}");
        }
    }
    Ok(())
}

/// Compiles `source` for `target`, asserting success and returning its stdout.
fn accepts(source: &str, target: &str) -> std::io::Result<String> {
    Ok(succeeded(&compile(source, target)?))
}

/// The stdout of a compile that must have succeeded.
fn succeeded(output: &Output) -> String {
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{error}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Asserts the compile failed on `feature` with no IR emitted; returns stderr.
fn refused(output: &Output, feature: &str) -> String {
    let error = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!output.status.success(), "accepted `{feature}`");
    assert!(error.contains(feature), "{error}");
    assert!(output.stdout.is_empty(), "rejected program emitted LLVM IR");
    error
}

fn rejects(source: &str, target: &str, feature: &str) -> std::io::Result<()> {
    let error = refused(&compile(source, target)?, feature);
    assert!(error.contains(target), "{error}");
    assert!(error.contains("line"), "missing source location: {error}");
    Ok(())
}

#[test]
fn declared_control_requires_support_without_a_resume_expression() -> std::io::Result<()> {
    let source = "effect Supply { value: fn() -> int control stop: fn() -> int }\n\
                  let answer = {\n\
                      handle Supply {\n\
                          value => 41 stop => 0\n\
                      }\n\
                      perform Supply.stop()\n\
                  }\n\
                  print(answer)\n";
    for target in RESTRICTED_TARGETS {
        rejects(source, target, "a continuation for `Supply.stop`")?;
    }
    Ok(())
}

#[test]
fn resumable_effects_reject_for_both_flavors_before_ir() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    for extension in ["osp", "ospml"] {
        let path = root.join(format!(
            "src/osprey/tests/effects/resume/resume_value_rewrite.test.{extension}"
        ));
        for target in RESTRICTED_TARGETS {
            // [MULTI-WASM] The rejection names the OPERATION whose request
            // cannot be suspended, not the `resume` keyword: a row that cannot
            // say which effects will start working when stack switching lands
            // is a row that cannot be planned against.
            drop(refused(
                &compile_file(&path, target)?,
                "a continuation for `Supply.next`",
            ));
        }
    }
    Ok(())
}

/// A rejection must explain why THIS target cannot run the program. The
/// resumable-effect diagnostic once told every target about a WebAssembly
/// proposal, so an iPhone build was answered with a roadmap for a runtime it
/// does not use. [IOS-TARGET-CAPABILITIES] [WASM-TARGET-CAPABILITIES]
#[test]
fn a_continuation_rejection_explains_the_target_it_names() -> std::io::Result<()> {
    let source = "effect Supply { control next: fn() -> int }\n\
                  fn ask() = {\n\
                      handle Supply {\n\
                          next => resume(1)\n\
                      }\n\
                      perform Supply.next()\n\
                  }\n";
    for (target, expected, forbidden) in [
        ("wasm32", "stack-switching", "synchronous host call"),
        ("ios", "synchronous host call", "stack-switching"),
        ("ios-sim", "synchronous host call", "stack-switching"),
        ("macos", "synchronous host call", "stack-switching"),
        ("android-arm64", "synchronous host call", "stack-switching"),
    ] {
        let error = refused(
            &compile(source, target)?,
            "a continuation for `Supply.next`",
        );
        assert!(
            error.contains(expected),
            "{target} must explain itself: {error}"
        );
        assert!(
            !error.contains(forbidden),
            "{target} must not cite another target's roadmap: {error}"
        );
    }
    Ok(())
}

/// The Cast transport is in every native archive, so the casting app builds for its desktop and
/// mobile hosts; only wasm32 refuses it, at the call's source line. [FFI-TLS-CLIENT]
#[test]
fn transport_builtins_build_natively_and_reject_on_wasm() -> std::io::Result<()> {
    let source = "let address = netLocalAddress(\"127.0.0.1\", 9)\n\
                  let session = tlsConnect(address, 8009, 100)\n\
                  let port = fileServerStart(\"a.mp3\", \"audio/mpeg\", address)\n\
                  let folder = match mediaRender(\"a.mp3\") { Success { value } => value  Error { message } => message }\n\
                  print(\"${tlsRecvHex(session, 1, 10)} ${tlsSendHex(session, \"00\")} ${tlsStatus(session)} ${tlsClose(session)} ${fileServerStop(port)} ${mediaUnrender(folder)}\")\n";
    for target in ["macos", "ios", "ios-sim", "android-arm64", "android-x64"] {
        let ir = accepts(source, target)?;
        for symbol in [
            "osprey_tls_connect",
            "osprey_file_server_start",
            "osprey_media_render",
            "osprey_net_local_address",
        ] {
            assert!(
                ir.contains(&format!("@{symbol}(")),
                "{target} never calls {symbol}"
            );
        }
    }
    for name in [
        "netLocalAddress",
        "tlsConnect",
        "fileServerStart",
        "mediaRender",
    ] {
        rejects(&format!("let aliased = {name}\n"), "wasm32", name)?;
    }
    Ok(())
}

#[test]
fn unsupported_runtime_builtins_reject_through_aliases() -> std::io::Result<()> {
    for target in RESTRICTED_TARGETS {
        for name in [
            "httpGet",
            "websocketConnect",
            "spawnProcess",
            "spawnArgv",
            "killProcess",
            "runSignal",
        ] {
            rejects(&format!("let aliased = {name}\n"), target, name)?;
        }
    }
    Ok(())
}

#[test]
fn wasm_rejects_terminals_and_foreign_imports() -> std::io::Result<()> {
    for (source, feature) in [
        ("let columns = termCols()\n", "terminal"),
        ("extern fn absent(value: int) -> int\n", "absent"),
        (
            "extern fn fiber_set_deterministic_mode(enabled: bool) -> int\n",
            "fiber_set_deterministic_mode",
        ),
    ] {
        rejects(source, "wasm32", feature)?;
    }
    Ok(())
}

/// [CONCURRENCY-WASM] wasm32 runs fibers on its one thread, so every fiber and
/// channel form compiles there, to the same runtime calls as native.
#[test]
fn wasm_accepts_fibers_and_channels() -> std::io::Result<()> {
    for (source, calls) in [
        (
            "let task = spawn 1\nprint(await(task))\n",
            &["@fiber_spawn_env_owned", "@fiber_await"][..],
        ),
        (
            "let task = spawn 1\nprint(fiberDone(task))\n",
            &["@fiber_done"][..],
        ),
        (
            "let task = spawn 1\nprint(\"${task}\")\n",
            &["@fiber_id"][..],
        ),
        (
            "match Channel(1) {\n  Success { value } => {\n    send(value, 2)\n    print(recv(value))\n  }\n  Error { message: message } => print(message)\n}\n",
            &["@channel_create", "@channel_send", "@channel_recv"][..],
        ),
        ("sleep(1)\n", &["@fiber_sleep"][..]),
        ("let ms = 1\nms.sleep()\n", &["@fiber_sleep"][..]),
        ("print(yield 3)\n", &["@fiber_yield"][..]),
    ] {
        let ir = accepts(source, "wasm32")?;
        for call in calls {
            assert!(ir.contains(call), "{source}: no `{call}` in\n{ir}");
        }
    }
    Ok(())
}

/// The WASI libc diagnostic import must be declared once and called once
/// through the C ABI, with no process-terminating `abort` import emitted.
fn assert_wasi_perror_call(ir: &str) {
    for expected in ["declare void @perror(i8*)", "call void @perror(i8*"] {
        assert_eq!(
            ir.matches(expected).count(),
            1,
            "expected exactly one `{expected}`:\n{ir}"
        );
    }
    assert!(
        !ir.contains("@abort"),
        "wasm32 must not declare or call @abort:\n{ir}"
    );
}

/// First-class `perror` gets one forwarder at the Osprey function-value ABI.
fn assert_wasi_perror_closure(ir: &str) {
    let wrapper = "define internal i64 @__fnval_perror(";
    assert_eq!(
        ir.matches(wrapper).count(),
        1,
        "expected exactly one `{wrapper}`:\n{ir}"
    );
}

/// WASI libc supplies `void perror(const char*)`, so a wasm32 program may
/// import it and the emitted module must carry exactly one declaration and one
/// call. [WASI-LIBC-ABI]
#[test]
fn wasm_accepts_wasi_libc_perror() -> std::io::Result<()> {
    let source = "extern fn perror(message: string) -> Unit\nperror(\"wasm libc\")\n";
    assert_wasi_perror_call(&accepts(source, "wasm32")?);
    Ok(())
}

/// Process-terminating WASI libc symbols (`abort`, `exit`, `_exit`) are
/// rejected on wasm32 before emission. [WASI-LIBC-ABI] [FAILURE-EXPLICIT]
#[test]
fn wasm_rejects_wasi_libc_abort_and_exit_imports() -> std::io::Result<()> {
    for source in [
        "extern fn abort() -> Unit\nabort()\n",
        "extern fn abort() -> int\nprint(abort())\n",
        "extern fn abort(code: int) -> Unit\nprint(41)\n",
        "extern fn exit(code: int) -> Unit\nexit(1)\n",
        "extern fn _exit(code: int) -> Unit\n_exit(1)\n",
    ] {
        rejects(source, "wasm32", "foreign C import")?;
    }
    Ok(())
}

/// The wasm runtime carries the shared frame writers (`native_scene.c`), so a
/// wasm32 build of any `@osprey/native` application calls them: the VS Code
/// host compiles the package editor and the Workbench this way. They are typed
/// builtins with the C signatures fixed by the compiler, never raw externs, so
/// the registry publishes `@osprey/native` [PACKAGE-CAPABILITY-CONFINEMENT].
/// Each writer is declared once and called. [NATIVE-SHM-VIEW] [NATIVE-SHM-SCENE] [NATIVE-SHM-ASK]
#[test]
fn wasm_accepts_the_shared_frame_writers_its_runtime_carries() -> std::io::Result<()> {
    let source = "fn main() = print(toString(nativeSceneShape(0, 0, 1.0, 2.0, 3.0, 4.0, 0.0, 255, 0, \"t\")) + toString(nativeViewExtend(nativeViewRow(2, -1, -1, \"hi\", 255, 0, 12.0, 0.0, 0.0, 0.0, 400), 10.0, 0.0, 0.0, 0, 0, \"\")) + toString(nativeAsk(1, 2, \"ask\")))\n";
    let ir = accepts(source, "wasm32")?;
    for writer in [
        "osp_native_scene_shape",
        "osp_native_view_row",
        "osp_native_view_extend",
        "osp_native_ask",
    ] {
        assert_eq!(
            ir.lines().filter(|line| line.starts_with("declare ") && line.contains(&format!("@{writer}("))).count(),
            1,
            "{writer} must be declared once:\n{ir}"
        );
        assert!(
            ir.contains(&format!("@{writer}(")),
            "{writer} is never called"
        );
    }
    Ok(())
}

/// A first-class import goes through the named function's environment-dropping
/// forwarder: the wrapper returns the `i64` Unit zero, only the wrapped C callee
/// is `void`, and the forwarder body makes the single call. [WASI-LIBC-ABI]
#[test]
fn wasm_wraps_wasi_libc_imports_as_first_class_values() -> std::io::Result<()> {
    let source = "extern fn perror(message: string) -> Unit\n\
                  fn main() = print(toString(listLength([perror])))\n";
    let ir = accepts(source, "wasm32")?;
    assert_wasi_perror_closure(&ir);
    assert_wasi_perror_call(&ir);
    Ok(())
}

/// The WASI libc ABI is a fixed C signature per symbol, so a same-named import
/// with a different arity or type is refused before any IR exists rather than
/// called through a mismatched prototype. [WASI-LIBC-ABI]
#[test]
fn wasm_rejects_wrong_wasi_libc_signatures() -> std::io::Result<()> {
    for source in [
        "extern fn perror(value: int) -> Unit\nprint(41)\n",
        "extern fn perror(message: string) -> int\nprint(perror(\"x\"))\n",
    ] {
        rejects(source, "wasm32", "WASI libc ABI")?;
    }
    Ok(())
}

#[test]
fn wasm_preserves_browser_imports_and_substituting_effects() -> std::io::Result<()> {
    let source = "extern fn osprey_web_render(html: string) -> int\n\
                  extern fn osprey_web_command(payload: string) -> int\n\
                  effect Supply { ask: fn() -> int }\n\
                  let answer = {\n\
                      handle Supply {\n\
                          ask => 41\n\
                      }\n\
                      perform Supply.ask()\n\
                  }\n\
                  print(answer)\n";
    assert!(accepts(source, "wasm32")?.contains("define i32 @main"));
    Ok(())
}

#[test]
fn builtin_spellings_in_local_bindings_are_not_platform_capabilities() -> std::io::Result<()> {
    for source in [
        "let sleep = 41\nprint(sleep)\n",
        "fn identity(sleep) = sleep\nprint(identity(41))\n",
        "let identity = fn(httpGet) => httpGet\nprint(identity(41))\n",
        "let value = match 41 { sleep => sleep }\nprint(value)\n",
        // A dotted call inference left open (the receiver was a type variable)
        // reads a declared record field, not the builtin of the same name.
        "type Reply = { send: fn(string) -> string }\nfn respond(handler) = handler(Reply { send: fn(text) => \"sent \" + text })\nprint(respond(fn(res) => res.send(\"hello\")))\n",
        "type Clock = { sleep: fn(string) -> string, httpGet: fn(string) -> string }\nfn tick(step) = step(Clock { sleep: fn(ms) => ms + \"ms\", httpGet: fn(url) => \"GET \" + url })\nprint(tick(fn(clock) => clock.sleep(\"40\") + clock.httpGet(\"/\")))\n",
    ] {
        drop(accepts(source, "wasm32")?);
    }
    Ok(())
}

#[test]
fn namespaced_functions_and_scalar_ios_host_imports_are_preserved() -> std::io::Result<()> {
    for (source, target) in [
        (
            "namespace App { fn httpGet(x) = x }\nprint(App::httpGet(41))\n",
            "wasm32",
        ),
        (
            "extern fn httpGet(value: int) -> int\nprint(httpGet(41))\n",
            "ios-sim",
        ),
    ] {
        drop(accepts(source, target)?);
    }
    Ok(())
}

/// An archive carries no library, so an app-library target refuses a link
/// directive instead of dropping it; a directive scoped to a native operating
/// system does not apply there. [FFI-LINK-DIRECTIVES] [IOS-TARGET-CAPABILITIES]
#[test]
fn app_library_targets_refuse_unscoped_link_directives() -> std::io::Result<()> {
    let linked = "// @link: sqlite3\nextern fn sqlite3_libversion_number() -> int\nprint(sqlite3_libversion_number())\n";
    let scoped = "// @link(windows): ospgfx\nextern fn host_ready() -> int\nprint(host_ready())\n";
    for target in ["ios", "ios-sim", "macos", "android-arm64", "android-x64"] {
        drop(refused(
            &compile(linked, target)?,
            &format!("target `{target}` does not support link directive `// @link: sqlite3`"),
        ));
        drop(accepts(scoped, target)?);
    }
    Ok(())
}

/// The Python host exchanges int, float, bool and string; a handle it cannot
/// represent fails at compile time instead of in `python -m osprey`.
#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn python_rejects_pointer_exports() -> std::io::Result<()> {
    drop(refused(
        &compile("fn keep(window: Ptr) = window\n", "python")?,
        "Python export `keep` passes a Ptr",
    ));
    Ok(())
}

#[test]
fn wasm_browser_boundary_rejects_wrong_or_unresolved_signatures() -> std::io::Result<()> {
    for source in [
        "extern fn osprey_web_render(value: int) -> float\n",
        "extern fn osprey_web_command(value: string, extra: int) -> int\n",
        "fn osprey_web_dispatch(value) = value\n",
        "fn osprey_web_dispatch(value: string) = true\n",
        "namespace App { fn osprey_web_dispatch(value: int) = value }\n",
    ] {
        rejects(source, "wasm32", "browser ABI")?;
    }
    Ok(())
}

#[test]
fn browser_dispatcher_requires_its_own_effect_handlers() -> std::io::Result<()> {
    let source = "effect Supply { ask: fn() -> int }\n\
                  fn osprey_web_dispatch(message: string) = perform Supply.ask()\n\
                  fn main() = {\n\
                  let result = {\n\
                      handle Supply {\n\
                          ask => 41\n\
                      }\n\
                      osprey_web_dispatch(\"boot\")\n\
                  }\n\
                  print(result)\n\
                  }\n";
    rejects(source, "wasm32", "Supply.ask")
}

#[test]
fn android_library_abi_rejects_unhandled_exports_and_aggregate_imports() -> std::io::Result<()> {
    for target in ["android-arm64", "android-x64"] {
        for (source, feature) in [
            (
                "effect Supply { ask: fn() -> int }\nfn answer() = perform Supply.ask()\nfn main() = print(0)\n",
                "Supply.ask",
            ),
            (
                "extern fn host(values: List<int>) -> int\n",
                "unsupported C ABI signature",
            ),
        ] {
            drop(refused(&compile(source, target)?, feature));
        }
    }
    Ok(())
}
