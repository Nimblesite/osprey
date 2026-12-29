#[test]
fn unit_builtins_discard_native_status_values() {
    // The C function reports a status, but its language contract is Unit:
    // [CONCURRENCY-SLEEP]. `termRawMode` can fail, so its status is a `Result` (#991).
    let parsed = osprey_syntax::parse_program(
        "fn rest() -> Unit = sleep(1)\n\
         fn nap() -> Unit = sleep(0)\n\
         let rested = rest()\n\
         let slept = nap()\n",
    );
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let ir = crate::compile_program(&parsed.program).expect("sleep codegen");
    for (function, callee) in [("rest", "fiber_sleep"), ("nap", "fiber_sleep")] {
        let marker = format!("define internal i64 @{function}(");
        let start = ir
            .find(&marker)
            .unwrap_or_else(|| panic!("missing {function}"));
        let rest = ir.get(start..).expect("char boundary");
        let end = rest.find("\n}").map_or(ir.len(), |n| start + n);
        let body = ir.get(start..end).expect("char boundary");
        assert!(body.contains(&format!("call i64 @{callee}")), "{body}");
        crate::testkit::shows(body, &["ret i64 0"]);
    }
}

/// The IR of `source`, which must parse and compile.
fn ir_of(source: &str) -> String {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    crate::compile_program(&parsed.program).expect("codegen")
}

/// The register that holds what `callee` answered.
fn answer_of<'a>(ir: &'a str, callee: &str) -> &'a str {
    let answers = |line: &&str| line.contains(&format!("@{callee}(")) && line.contains(" = ");
    let line = ir.lines().find(answers).expect("the call");
    line.trim().split(" = ").next().expect("its register")
}

#[test]
fn only_the_no_status_word_fails_a_wait() {
    // [BUILTIN-PROCESS-STATUS] Death by signal `N` is `Success(-N)`, so a
    // negative status is no failure; `OSP_NO_STATUS` in `io_error.h` is.
    let ir =
        ir_of("let ended = awaitProcess(1)\nlet raw = termRawMode(0)\nlet wide = termCols()\n");
    for (callee, compared, with) in [
        ("fiber_await_process", "eq", "-9223372036854775808"),
        ("term_raw_mode", "slt", "0"),
        ("term_cols", "slt", "0"),
    ] {
        let status = answer_of(&ir, callee);
        crate::testkit::shows(&ir, &[&format!("icmp {compared} i64 {status}, {with}")]);
    }
}

#[test]
fn a_fallible_builtin_carries_the_runtime_failure_reason() {
    // [BUILTIN-FILE-ERRMSG] The reason must be CLEARED before the call and
    // TAKEN after it. Without the clear, a reason left by an earlier failed
    // op is reported as this call's cause; without the take, the Error holds
    // a borrowed pointer into a thread-local the next I/O call overwrites.
    let parsed = osprey_syntax::parse_program(
        "let written = writeFile(\"out.txt\", \"body\")\n\
         let loaded = readFile(\"out.txt\")\n",
    );
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let ir = crate::compile_program(&parsed.program).expect("file builtin codegen");
    crate::testkit::shows(
        &ir,
        &[
            "declare void @osp_io_error_clear()",
            "declare i8* @osp_io_error_take()",
        ],
    );
    for (callee, ret) in [("write_file", "i64"), ("read_file", "i8*")] {
        let call = format!("call {ret} @{callee}(");
        let at = ir.find(&call).unwrap_or_else(|| panic!("missing {callee}"));
        let (before, after) = ir.split_at(at);
        assert!(
            before.rfind("call void @osp_io_error_clear()")
                > before.rfind("call i8* @osp_io_error_take()"),
            "{callee}: the clear must be the last channel op before the call"
        );
        crate::testkit::shows(after, &["call i8* @osp_io_error_take()"]);
    }
    // The reason outranks the static fallback, so a producer that recorded
    // one is never reported as the placeholder.
    crate::testkit::shows(&ir, &["File read error", "icmp ne i8* "]);
}

#[test]
fn load_tensor_reads_a_host_list_without_the_gpu_surface() {
    // [BUILTIN-FILE-TENSOR] One call into the backend-neutral safetensors
    // reader, wrapped like readFile: no GpuBuffer is built and copied out.
    let parsed = osprey_syntax::parse_program(
        "let w = loadTensor(\"m.safetensors\", \"w\")\n\
         let first = match w { Success { value } => listGet(value, 0) ?: 0.0  Error { message: message } => 0.0 }\n",
    );
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let ir = crate::compile_program(&parsed.program).expect("loadTensor codegen");
    let call = ir.find("call i8* @osprey_load_tensor(");
    assert!(call.is_some(), "{ir}");
    let (before, after) = ir.split_at(call.unwrap_or(0));
    assert!(
        before.rfind("call void @osp_io_error_clear()").is_some(),
        "{ir}"
    );
    crate::testkit::shows(after, &["call i8* @osp_io_error_take()"]);
    crate::testkit::contents(&ir, &[], &["osprey_gpu_"]);
}

#[test]
fn websocket_builtins_lower_to_the_c_runtime_abi() {
    // [BUILTIN-WEBSOCKET] Camel-case language names must not escape into
    // LLVM: the archive exports snake-case C symbols.
    let parsed = osprey_syntax::parse_program(
        "let s = websocketCreateServer(8080, \"127.0.0.1\", \"/chat\") ?: -1\n\
         let listening = websocketServerListen(s)\n\
         let sent = websocketServerBroadcast(s, \"hello\")\n\
         let c = websocketConnect(\"ws://127.0.0.1:8080/chat\") ?: -1\n\
         let wrote = websocketSend(c, \"hello\")\n\
         let closed = websocketClose(c)\n\
         websocketKeepAlive()\n",
    );
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let ir = crate::compile_program(&parsed.program).expect("WebSocket codegen");
    for symbol in [
        "websocket_create_server",
        "websocket_server_listen",
        "websocket_server_broadcast",
        "websocket_connect",
        "websocket_send",
        "websocket_close",
        "websocket_keep_alive",
    ] {
        assert!(ir.contains(&format!("@{symbol}")), "missing {symbol}: {ir}");
    }
    crate::testkit::contents(&ir, &[], &["@websocketCreateServer"]);
}

#[test]
fn write_file_bytes_converts_flat_list_literals_to_runtime_lists() {
    // [BUILTIN-FILE-WRITE-BYTES] A direct list literal `[137, 80, 78, 71]`
    // starts as a flat `{ i64, i8* }*` struct; passing it straight to
    // `osprey_write_file_bytes` as an `OspreyList*` segfaults.
    let parsed = osprey_syntax::parse_program(
        "let direct = writeFileBytes(\"logo.png\", [137, 80, 78, 71])\n\
         let local = [0, 255, 128]\n\
         let bound = writeFileBytes(\"raw.bin\", local)\n",
    );
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let ir = crate::compile_program(&parsed.program).expect("writeFileBytes codegen");
    let seals = ir.matches("call i8* @osprey_list_builder_seal(").count();
    assert_eq!(
        seals, 2,
        "both flat literals must rebuild via osprey_list_builder_seal before @osprey_write_file_bytes:\n{ir}"
    );
    for (idx, line) in ir.lines().enumerate() {
        if line.contains("call i64 @osprey_write_file_bytes(") {
            let arg = line.rsplit(", i8* ").next().unwrap_or("");
            let reg = arg.trim_end_matches(')');
            let def = ir
                .lines()
                .take(idx)
                .find(|l| l.trim_start().starts_with(&format!("{reg} = ")))
                .unwrap_or("");
            assert!(
                def.contains("@osprey_list_builder_seal("),
                "writeFileBytes must receive a sealed OspreyList*, not {def:?} (line {line})"
            );
        }
    }
}
