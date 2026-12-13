//! Out-of-band arithmetic raise-site tracing for `--debug` and `--arith-trace`
//! [ARITH-EFFECT-OPS]. Records `<file>:<line>:<col>: <op>` in a `linkonce_odr`
//! slot on cold fault paths without altering `ArithFault = { kind }` or release IR.

use crate::builder::Codegen;

use super::abort_ctx::{is_wasm, MOD_ARITH_TRACE};

const ARITH_TRACE_GLOBAL: &str = "@__osprey_last_arith_site";

/// Record the current source site in `@__osprey_last_arith_site` on the cold
/// fault path when debug or `--arith-trace` is active [ARITH-EFFECT-OPS].
/// Leaves `ArithFault = { kind }` unchanged (`arith_trace_preserves_fault_equality`).
pub(crate) fn record_arith_trace_site(cg: &mut Codegen, operation: &str) {
    let Some(file) = cg.abort_mod.arith_trace_file.clone() else {
        return;
    };
    ensure_arith_trace_slot(cg);
    let label = format_arith_site(&file, cg.abort_mod.trace_pos, operation);
    let site = cg.string_constant(&label);
    cg.emit(format!(
        "store i8* {}, i8** {ARITH_TRACE_GLOBAL}",
        site.operand
    ));
}

fn ensure_arith_trace_slot(cg: &mut Codegen) {
    if !cg.abort_mod.take_once(MOD_ARITH_TRACE) {
        return;
    }
    let linkage = if is_wasm(cg) {
        "linkonce_odr global"
    } else {
        "linkonce_odr thread_local global"
    };
    cg.remove_extern("declare i8* @__osprey_arith_last_site()");
    cg.add_global(format!("{ARITH_TRACE_GLOBAL} = {linkage} i8* null"));
    cg.add_global(
        "@__osprey_arith_empty = private unnamed_addr constant [1 x i8] c\"\\00\"".to_owned(),
    );
    cg.add_global(format!(
        "define linkonce_odr i8* @__osprey_arith_last_site() #0 {{\n\
entry:\n\
  %p = load i8*, i8** {ARITH_TRACE_GLOBAL}\n\
  %z = icmp eq i8* %p, null\n\
  %e = getelementptr [1 x i8], [1 x i8]* @__osprey_arith_empty, i64 0, i64 0\n\
  %out = select i1 %z, i8* %e, i8* %p\n\
  ret i8* %out\n\
}}"
    ));
}

fn format_arith_site(file: &str, pos: Option<osprey_ast::Position>, operation: &str) -> String {
    match (file.is_empty(), pos) {
        (false, Some(p)) => format!("{file}:{}:{}: {operation}", p.line, p.column + 1),
        (true, Some(p)) => format!("{}:{}: {operation}", p.line, p.column + 1),
        (false, None) => format!("{file}: {operation}"),
        (true, None) => operation.to_owned(),
    }
}
