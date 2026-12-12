//! Preserve active ARC slots when a control operation abandons its stack.
//! Implements [GC-ARC-PERCEUS] and [MULTI-COST-ABORT].
use crate::builder::Codegen;

const FRAME: &str = "{ i8*, i8***, i64 }";
const PUSH: &str = "declare void @__osprey_owner_frame_push(i8*, i8***, i64)";
const POP: &str = "declare void @__osprey_owner_frame_pop(i8*)";

pub(crate) fn instrument(cg: &mut Codegen, count: usize, lines: Vec<String>) -> Vec<String> {
    if count > 0
        && !super::is_gc_mode()
        && program_has_control(cg)
        && function_may_unwind(cg, &lines)
    {
        cg.add_extern(PUSH);
        cg.add_extern(POP);
        attach(lines, &prologue(count))
    } else {
        lines
    }
}

/// Static program-wide check over checked effect declarations and function rows
/// (never reading mutable emission state) so function emission order cannot
/// affect owner-frame instrumentation ([MULTI-COST-ABORT]).
fn program_has_control(cg: &Codegen) -> bool {
    let has_user_control = cg.prog.effects.iter().any(|(effect, ops)| {
        effect != osprey_ast::ARITH_EFFECT
            && ops
                .values()
                .any(|op| op.mode == osprey_ast::OperationMode::Control)
    });
    let has_control_handler = cg.prog.handler_ops.values().any(|site| {
        site.ops
            .values()
            .any(|op| op.mode == osprey_ast::OperationMode::Control)
    });
    has_user_control
        || has_control_handler
        || cg.prog.function_effects.values().any(|req| {
            req.unresolved_callbacks
                || req.unresolved_instances
                || req.operations.iter().any(|op| is_control_op(cg, op))
        })
}

/// Whether `op` (`Effect.operation`) is a control operation (including sealed
/// `Arith` while cross-call faults still unwind via coroutine/stack frames).
fn is_control_op(cg: &Codegen, op: &str) -> bool {
    if op.starts_with(osprey_ast::ARITH_EFFECT) {
        return true;
    }
    let Some((effect, member)) = op.split_once('.') else {
        return false;
    };
    let base = osprey_ast::effect_name::base(effect);
    cg.prog
        .effects
        .get(base)
        .and_then(|ops| ops.get(member))
        .is_some_and(|sig| sig.mode == osprey_ast::OperationMode::Control)
}

/// Whether any call emitted in `lines` can trigger a nonlocal coroutine unwind
/// across this frame's live ARC slots ([MULTI-COST-ABORT]).
fn function_may_unwind(cg: &Codegen, lines: &[String]) -> bool {
    lines.iter().any(|line| call_line_may_unwind(cg, line))
}

fn call_line_may_unwind(cg: &Codegen, line: &str) -> bool {
    let Some(callee) = extract_callee(line) else {
        return false;
    };
    // Indirect calls (closures, callbacks, handler arms) can reach any control
    // effect present in the program.
    let Some(symbol) = callee.strip_prefix('@') else {
        return true;
    };
    !is_non_unwinding_symbol(cg, symbol)
}

/// Extract the `@symbol` or `%reg` callee token from an LLVM `call` instruction.
fn extract_callee(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let after_eq = trimmed.split_once(" = ").map_or(trimmed, |(_, rhs)| rhs);
    let rest = after_eq
        .strip_prefix("musttail call ")
        .or_else(|| after_eq.strip_prefix("notail call "))
        .or_else(|| after_eq.strip_prefix("tail call "))
        .or_else(|| after_eq.strip_prefix("call "))?;
    for token in rest.split_whitespace() {
        if let Some((head, _)) = token.split_once('(')
            && (head.starts_with('@') || head.starts_with('%'))
        {
            return Some(head);
        }
    }
    Some("%indirect")
}

/// Direct symbols proven incapable of abandoning the caller's stack frame.
fn is_non_unwinding_symbol(cg: &Codegen, symbol: &str) -> bool {
    is_non_unwinding_runtime(symbol)
        || cg.prog.function_effects.get(symbol).is_some_and(|req| {
            !req.unresolved_callbacks
                && !req.unresolved_instances
                && !req.operations.iter().any(|op| is_control_op(cg, op))
        })
}

fn is_non_unwinding_runtime(symbol: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "llvm.",
        "osp.any.str.",
        "osp_alloc",
        "osp_retain",
        "osp_release",
        "osp_ownership_",
        "osp_string_",
        "osp_format_",
        "osp_float",
        "osp_f16_",
        "osprey_list_",
        "osprey_map_",
        "__osprey_owner_frame_",
        "__osprey_finalizer_",
    ];
    const EXACT: &[&str] = &[
        "osp_strlen",
        "osp_mem_boot",
        "osp_prof_boot",
        "puts",
        "printf",
        "sprintf",
        "snprintf",
        "malloc",
        "free",
        "memcpy",
        "memset",
        "memmove",
        "memcmp",
        "exit",
        "abort",
        "__osprey_instance_new",
        "__osprey_handler_depth",
        "__osprey_handler_push",
        "__osprey_handler_push_scoped",
        "__osprey_handler_pop",
        "__osprey_handler_snapshot",
        "__osprey_handler_mask",
        "__osprey_coro_new",
        "__osprey_coro_region_guard",
        "__osprey_coro_done",
        "__osprey_coro_result",
        "__osprey_coro_take_args",
        "__osprey_coro_mail_op",
        "__osprey_coro_mail_arg",
        "__osprey_coro_mail_free",
        "__osprey_coro_abort",
    ];
    PREFIXES.iter().any(|p| symbol.starts_with(p)) || EXACT.contains(&symbol)
}

/// The `, !dbg !N` a line ends with. LLVM refuses a call without one to a
/// function it can inline, inside a function that has debug info, and the
/// symbolic engine links the runtime with its definitions ([SYMEX-CORPUS]).
fn location(line: &str) -> &str {
    line.rfind(", !dbg !")
        .map_or("", |at| line.get(at..).unwrap_or_default())
}

fn attach(lines: Vec<String>, prologue: &[String]) -> Vec<String> {
    let first = lines
        .iter()
        .map(|line| location(line))
        .find(|at| !at.is_empty())
        .unwrap_or("")
        .to_owned();
    let mut result = Vec::new();
    let mut registered = false;
    for line in lines {
        if needs_pop(&line, &result) {
            let at = location(&line);
            result.push(format!(
                "  call void @__osprey_owner_frame_pop(i8* %arc.unwind.raw){}",
                if at.is_empty() { &first } else { at }
            ));
        }
        let initialize = !registered && line == "  store i8* null, i8** %arc.s0";
        result.push(line);
        if initialize {
            result.extend(prologue.iter().map(|line| located(line, &first)));
            registered = true;
        }
    }
    result
}

/// `line`, with the location `at` when it is a call.
fn located(line: &str, at: &str) -> String {
    if line.trim_start().starts_with("call ") {
        format!("{line}{at}")
    } else {
        line.to_owned()
    }
}

fn needs_pop(line: &str, previous: &[String]) -> bool {
    line.contains("musttail call ")
        || (line.trim_start().starts_with("ret ")
            && !previous
                .last()
                .is_some_and(|line| line.contains("musttail call ")))
}

fn prologue(count: usize) -> Vec<String> {
    let array = format!("[{count} x i8**]");
    let mut result = vec![
        format!("  %arc.unwind.frame = alloca {FRAME}"),
        format!("  %arc.unwind.raw = bitcast {FRAME}* %arc.unwind.frame to i8*"),
        format!("  %arc.unwind.slots = alloca {array}"),
        format!(
            "  %arc.unwind.first = getelementptr {array}, {array}* %arc.unwind.slots, i64 0, i64 0"
        ),
    ];
    for index in 0..count {
        result.push(format!("  %arc.unwind.slot{index} = getelementptr {array}, {array}* %arc.unwind.slots, i64 0, i64 {index}"));
        result.push(format!(
            "  store i8** %arc.s{index}, i8*** %arc.unwind.slot{index}"
        ));
    }
    result.push(format!("  call void @__osprey_owner_frame_push(i8* %arc.unwind.raw, i8*** %arc.unwind.first, i64 {count})"));
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn owner_frame_pop_preserves_llvm_musttail_return_adjacency() {
        let call = "  %answer = musttail call i64 @drive(i8* %env, i8* %coro)";
        let lines = vec![
            "  store i8* null, i8** %arc.s0".into(),
            call.into(),
            "  ret i64 %answer".into(),
        ];
        let actual = super::attach(lines, &["  register".into()]);
        assert_eq!(
            actual,
            [
                "  store i8* null, i8** %arc.s0",
                "  register",
                "  call void @__osprey_owner_frame_pop(i8* %arc.unwind.raw)",
                call,
                "  ret i64 %answer"
            ]
        );
    }

    #[test]
    fn inserted_calls_carry_a_debug_location() {
        // The pop takes the location of the line it precedes, and the push the
        // function's first: without one LLVM refuses a module whose runtime it
        // can inline, which stopped every hunt of a resumable handler.
        let lines = vec![
            "  store i8* null, i8** %arc.s0".into(),
            "  %x = add i64 1, 2, !dbg !7".into(),
            "  ret i64 %x, !dbg !9".into(),
        ];
        let actual = super::attach(
            lines,
            &["  %slot = alloca i8*".into(), "  call void @push()".into()],
        );
        assert_eq!(
            actual,
            [
                "  store i8* null, i8** %arc.s0",
                "  %slot = alloca i8*",
                "  call void @push(), !dbg !7",
                "  %x = add i64 1, 2, !dbg !7",
                "  call void @__osprey_owner_frame_pop(i8* %arc.unwind.raw), !dbg !9",
                "  ret i64 %x, !dbg !9"
            ]
        );
    }

    fn compile(src: &str) -> String {
        let parsed = osprey_syntax::parse_program_with_flavor(src, osprey_syntax::Flavor::Default);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        crate::compile_program(&parsed.program).expect("codegen should succeed")
    }

    fn fn_body<'a>(ir: &'a str, name: &str) -> &'a str {
        let (_, rest) = ir
            .split_once(&format!("@{name}("))
            .unwrap_or_else(|| panic!("missing function {name} in IR"));
        rest.split("\n}").next().unwrap_or(rest)
    }

    #[test]
    fn gc_mode_omits_all_owner_frames() {
        let src = "fn risky(a: int, b: int) -> string !Arith {\n\
                       let s = \"${a}\"\n\
                       let _ = a + b\n\
                       s\n\
                   }\n\
                   fn main() = print(\"${try risky(1, 2)}\")\n";
        let ir = crate::arc::with_thread_gc_mode(|| compile(src));
        assert!(
            !ir.contains("__osprey_owner_frame_push"),
            "GC mode must emit zero owner frames:\n{ir}"
        );
    }

    #[test]
    fn total_and_local_try_functions_omit_owner_frames_regardless_of_declaration_order() {
        let pure = "fn pureFmt(x: int) -> string = \"v=${x}\"\n";
        let local = "fn localDiv(a: int, b: int) -> Result<int, ArithFault> = try intDiv(a, b)\n";
        let risky = "fn risky(a: int, b: int) -> string !Arith {\n\
                         let s = \"${a}\"\n\
                         let _ = a + b\n\
                         s\n\
                     }\n";
        let indirect = "fn callIndirect(f: fn(int) -> int, x: int) -> string {\n\
                            let s = \"${x}\"\n\
                            let _ = f(x)\n\
                            s\n\
                        }\n";
        let main = "fn main() = print(\"${pureFmt(1)} ${localDiv(4, 2)} ${try risky(1, 2)} ${callIndirect(fn(n) => n, 3)}\")\n";

        let fwd = compile(&format!("{pure}{local}{risky}{indirect}{main}"));
        let rev = compile(&format!("{risky}{indirect}{local}{pure}{main}"));
        for ir in [&fwd, &rev] {
            assert!(
                !fn_body(ir, "pureFmt").contains("__osprey_owner_frame_push"),
                "pure function must omit owner frames:\n{}",
                fn_body(ir, "pureFmt")
            );
            assert!(
                !fn_body(ir, "localDiv").contains("__osprey_owner_frame_push"),
                "local_try function must omit owner frames:\n{}",
                fn_body(ir, "localDiv")
            );
            assert!(
                fn_body(ir, "risky").contains("__osprey_owner_frame_push"),
                "aborting function with live owned slot must keep owner frames:\n{}",
                fn_body(ir, "risky")
            );
            assert!(
                fn_body(ir, "callIndirect").contains("__osprey_owner_frame_push"),
                "indirect call with live owned slot must keep owner frames:\n{}",
                fn_body(ir, "callIndirect")
            );
        }
    }
}
