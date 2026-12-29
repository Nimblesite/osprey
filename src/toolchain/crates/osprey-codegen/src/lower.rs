//! Program/function/statement orchestration — the top-level walk over the
//! module: emit each user function (parameter and return types taken from
//! inference), then synthesize `main` from either a user `main` or the trailing
//! top-level statements.

use crate::builder::{Codegen, CodegenOptions, Linkage, ParamSig};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position, Program, Stmt};

mod entrypoints;
#[cfg(test)]
mod reuse_tests;
pub use entrypoints::{
    compile_browser_wasm, compile_direct_wasm, compile_host_program, compile_library,
    compile_program, compile_program_arith_trace, compile_program_coverage, compile_program_debug,
    compile_program_symbolic, compile_wasm_library, compile_wasm_program,
    compile_wasm_program_arith_trace,
};

/// `options` with the GPU kernel lowering resolved from the environment. The
/// lowering is an environment switch so the corpus harness can compile the same
/// programs both ways and require identical output [GPU-KERNEL-EXTRACT]; an
/// unrecognised value is an error, never a silent fallback.
fn with_kernel_mode(options: CodegenOptions) -> Result<CodegenOptions> {
    Ok(CodegenOptions {
        gpu_kernels: crate::gpu_kernel::mode_from_env()?,
        ..options
    })
}

/// An executable exports only its entry point [CODEGEN-LINKAGE].
pub(crate) fn compile_program_with_options(
    program: &Program,
    options: CodegenOptions,
) -> Result<String> {
    let options = CodegenOptions {
        linkage: Linkage::Executable,
        ..options
    };
    compile_module(program, options, false)
}

/// An opaque alias is the checker's concept. The backend lowers the copy of an
/// assembled project in which every alias is expanded; lowering one as written
/// would take the `int` behind a name for a heap handle, so that mistake is
/// refused instead of miscompiled ([MODULES-OPAQUE-TYPES]).
fn reject_opaque_aliases(program: &Program) -> Result<()> {
    let unexpanded = program
        .statements
        .iter()
        .find_map(|statement| match statement {
            Stmt::Type {
                name,
                opaque: true,
                alias: Some(_),
                ..
            } => Some(name),
            _ => None,
        });
    match unexpanded {
        Some(name) => Err(CodegenError::invalid(format!(
            "opaque alias `{name}` reached code generation unexpanded; lower the project's backend program"
        ))),
        None => Ok(()),
    }
}

fn lower_static_program(program: &Program) -> Result<Program> {
    osprey_types::lower_static_checked(program).map_err(|errors| {
        CodegenError::invalid(
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
                .join("; "),
        )
    })
}

// The gate's retained solve, offered by the CLI right before codegen and
// taken by the next `compile_module` so one checked program is lowered and
// published once across the build. A thread-local rather than a parameter
// because the native path reaches these entry points through
// `native::compile_ir`, whose signature is owned elsewhere.
thread_local! {
    static REUSED_CHECK: std::cell::Cell<Option<osprey_types::CheckedProgram>> =
        const { std::cell::Cell::new(None) };
}

/// Offer (or clear) the gate's retained solve for the next codegen entry point.
pub fn set_reused_check(checked: Option<osprey_types::CheckedProgram>) {
    REUSED_CHECK.with(|slot| slot.set(checked));
}

/// The gate's solve when it was of exactly `program`, else one fresh solve.
/// Hand it back with [`set_reused_check`] so codegen spends no other.
/// [TYPE-EFFECT-PROOF-COUNT]
///
/// # Errors
/// Returns the program's type and effect errors from a fresh solve.
pub fn retained_check(
    program: &Program,
) -> std::result::Result<osprey_types::CheckedProgram, Vec<osprey_types::TypeError>> {
    match REUSED_CHECK
        .with(std::cell::Cell::take)
        .filter(|checked| checked.matches_source(program))
    {
        Some(checked) => Ok(checked),
        None => osprey_types::check_and_publish(program),
    }
}

/// The lowered program and published types for `program`: the gate's retained
/// solve when one was supplied, otherwise a fresh lower-and-infer.
fn solve(
    program: &Program,
    options: &CodegenOptions,
    reused: Option<osprey_types::CheckedProgram>,
) -> Result<(Program, osprey_types::ProgramTypes)> {
    let solved = match reused.filter(|checked| !options.coverage && checked.matches_source(program))
    {
        Some(checked) => checked.into_parts(),
        None => solve_fresh(program, options)?,
    };
    Ok(split_loop_records(solved, options))
}

/// [OPT-LOOP-RECORD-SPLIT] Loops over a record of numbers, split into loops over
/// its fields and inferred again. Coverage counts the program as written.
fn split_loop_records(
    solved: (Program, osprey_types::ProgramTypes),
    options: &CodegenOptions,
) -> (Program, osprey_types::ProgramTypes) {
    if options.coverage || options.skip_loop_record_split {
        return solved;
    }
    // The rewrite must check exactly as the program it replaces did: anything
    // else keeps the program as written.
    match osprey_ast::loop_records::split(&solved.0)
        .and_then(|split| osprey_types::check_and_publish(&split).ok())
    {
        Some(checked) => checked.into_parts(),
        None => solved,
    }
}

fn solve_fresh(
    program: &Program,
    options: &CodegenOptions,
) -> Result<(Program, osprey_types::ProgramTypes)> {
    // Reuse the single proved solve from `check_and_publish` (which elaborates
    // the lowered residual without re-running effect-row inference over
    // CPS-lowered `Many__Jump` trampolines). Fall back only when coverage
    // instruments the lowered AST or a legacy test compiles an unchecked source.
    if !options.coverage
        && let Ok(checked) = osprey_types::check_and_publish(program)
    {
        return Ok(checked.into_parts());
    }
    let mut lowered = lower_static_program(program)?;
    if options.coverage {
        // Source counters must not hide pure closure selection from staging.
        crate::coverage::instrument_expressions(&mut lowered);
    }
    let prog = osprey_types::infer_program(&lowered);
    Ok((lowered, prog))
}

type ModuleEntry<'a> = (
    Vec<&'a Stmt>,
    Option<(&'a Expr, Option<Position>)>,
    &'a [Parameter],
);

fn collect_module_entry(program: &Program) -> ModuleEntry<'_> {
    let mut top_level: Vec<&Stmt> = Vec::new();
    let mut user_main: Option<(&Expr, Option<Position>)> = None;
    let mut main_parameters: &[Parameter] = &[];
    for stmt in &program.statements {
        match stmt {
            Stmt::Function {
                name,
                parameters,
                body,
                position,
                ..
            } if name == "main" => {
                user_main = Some((body, *position));
                main_parameters = parameters;
            }
            Stmt::Let { .. } | Stmt::Assignment { .. } | Stmt::Expr { .. } => {
                top_level.push(stmt);
            }
            _ => {}
        }
    }
    (top_level, user_main, main_parameters)
}

fn emit_module_functions(cg: &mut Codegen, program: &Program) -> Result<()> {
    for stmt in &program.statements {
        if let Stmt::Function {
            name,
            parameters,
            body,
            position,
            ..
        } = stmt
            && name != "main"
            && !cg.fn_defs.contains_key(name)
        {
            gen_function(cg, name, parameters, body, *position)?;
            crate::closure::drain_deferred(cg)?;
        }
    }
    Ok(())
}

/// The module's IR. Whether a failure read as an `any` can be one that needs
/// converting is known only once every function is lowered, so a module where it
/// can is lowered a second time ([`crate::anybox::misses_conversion`]).
fn compile_module(program: &Program, options: CodegenOptions, library: bool) -> Result<String> {
    if let Some(ir) = lower_module(program, options.clone(), library, false)? {
        return Ok(ir);
    }
    lower_module(program, options, library, true)?
        .ok_or_else(|| CodegenError::invalid("a failure read as an `any` was not converted"))
}

/// The module's IR, or `None` where it has to be lowered with failures converted.
fn lower_module(
    program: &Program,
    options: CodegenOptions,
    library: bool,
    converts_failures: bool,
) -> Result<Option<String>> {
    let reused = REUSED_CHECK.with(std::cell::Cell::take);
    reject_opaque_aliases(program)?;
    let options = with_kernel_mode(options)?;
    let instrumented = options
        .coverage
        .then(|| crate::coverage::instrumented(program));
    let original = instrumented.as_ref().unwrap_or(program);
    let (lowered, mut prog) = solve(original, &options, reused)?;
    let program = &lowered;
    reject_stack_bound_many(program)?;
    let elaborated = prog.elaborate_calls(program);
    let program = &elaborated;
    let mut cg = Codegen::with_options(prog, options);
    cg.operations = osprey_ast::OperationTable::collect(program);
    // Seed the coverage denominator from the source, not from what lowering
    // happens to reach [TESTING-COVERAGE-CODEGEN].
    cg.cov_seed(original);
    cg.cov_seed(program);
    // Seed the erased-`any` candidate row table from the declared records,
    // BEFORE any match or erasure site is emitted ([`crate::anybox`]).
    crate::anybox::seed_rows(&mut cg, converts_failures);

    record_declarations(&mut cg, program);
    crate::arc::infer_owned_parameters(&mut cg, program);
    crate::genfn::record_loop_readers(&mut cg, program);
    crate::arc::infer_non_escaping_params(&mut cg, program);
    crate::arc::infer_pure_cell_fns(&mut cg, program);
    crate::gpu_device::record(&mut cg, program);
    crate::effects::record_mutual_recursion(&mut cg, program);
    crate::effects::record_deadlines(&mut cg, program);

    let (top_level, user_main, main_parameters) = collect_module_entry(program);
    // File-scope bindings the functions read need module storage, declared
    // before the first function is emitted so a forward call that inlines a
    // generic body still finds the slot [MODULES-FILE-SCOPE-BINDING].
    let read_by_functions = crate::globals::read_by_functions(&cg, program);
    let top_level_cells = crate::globals::cell_names(&top_level, &read_by_functions);
    crate::globals::seed(&mut cg, program, &top_level_cells, &read_by_functions)?;
    // A binding with no runtime value resolves by name instead, so its tables
    // must be populated before the readers are emitted too ([`crate::stmt`]).
    crate::stmt::seed_name_bindings(&mut cg, program, &read_by_functions)?;
    emit_module_functions(&mut cg, program)?;
    crate::arithmetic::include_wide_product(&mut cg);

    let main_position = user_main.and_then(|(_, position)| position).or_else(|| {
        top_level
            .iter()
            .find_map(|stmt| crate::stmt::stmt_position(stmt))
    });
    cg.begin_function("main", main_position);
    emit_main_boot(&mut cg);
    // The file-scope statements run first either way: they are the entry when
    // there is no user `main`, and its initializers when there is. The checker
    // rejects executable statements beside a `main`, so nothing but bindings
    // reaches this loop in that case [MODULES-ENTRYPOINT].
    cg.cell_vars = top_level_cells;
    for (i, stmt) in top_level.iter().enumerate() {
        let rest = top_level.get(i + 1..).unwrap_or(&[]);
        // A declared `main` runs after them all, so it is still to read them.
        lower_file_statement(&mut cg, stmt, rest, user_main.map(|(body, _)| body))?;
    }
    let mut exit_status = None;
    if let Some((body, position)) = user_main {
        cg.cov_hit(position);
        cg.cell_vars = crate::effects::captured_mut_vars(body);
        // The checker admits only `main(daemon: DaemonToken)`: the token is an
        // identity word no program can forge ([ERR-MODEL-GAPS-DAEMON]).
        for parameter in main_parameters {
            cg.bind(
                parameter.name.clone(),
                Value::new("0".to_owned(), LType::I64),
            );
        }
        let result = cg.within_source_function("main", |cg| crate::expr::gen_body(cg, body))?;
        exit_status = (!library && result.ty == LType::I64 && result.osp_ty.is_none())
            .then(|| cg.emit_reg(format!("trunc i64 {} to i32", result.operand)));
    }
    crate::closure::drain_deferred(&mut cg)?;
    if !library {
        crate::globals::release_all(&mut cg);
    }
    // A program that used the testing built-ins exits with the TAP epilogue's
    // status (plan + summary printed by the runtime) [TESTING-EXIT].
    crate::arc::epilogue(&mut cg, None);
    if (cg.lowered.fibers || cg.lowered.channels) && !library {
        // A completed fiber keeps one runtime owner so every `await` can return
        // its own retained reference, and a channel owns every value sent and
        // never received. Main's language owners are gone now, so drop the
        // holds of the handles they let go of before process-exit leak
        // accounting ([CONCURRENCY-FIBER-LIFETIME],
        // [CONCURRENCY-CHANNEL-LIFETIME]) [GC-ARC-PERCEUS].
        cg.add_extern("declare void @fiber_cleanup_results()");
        cg.emit("call void @fiber_cleanup_results()");
    }
    let status = exit_status.unwrap_or_else(|| "0".to_owned());
    if cg.lowered.testing {
        arm_test_exit(&mut cg)?;
        // A failed test outranks `main`'s own status [ENTRY-EXIT-STATUS].
        let code = cg.call("i32", "osp_test_finalize", "", &[]);
        let failed = cg.emit_reg(format!("icmp ne i32 {code}, 0"));
        let chosen = cg.emit_reg(format!("select i1 {failed}, i32 {code}, i32 {status}"));
        cg.emit(format!("ret i32 {chosen}"));
    } else {
        cg.emit(format!("ret i32 {status}"));
    }
    cg.finish_function(LType::I32.as_str(), "main", &[]);
    if crate::anybox::misses_conversion(&cg) {
        return Ok(None);
    }
    crate::anybox::define_erased(&mut cg)?;
    crate::gpu_device::publish(&mut cg);

    crate::arc::ownership_verdict(&cg, cg.render()).map(Some)
}

/// Whether the declared return type is one of the function's own declared
/// type parameters, as in `fn fail<T>(code: int) -> T` ([TYPE-GENERICS-FN]).
fn returns_type_param(
    type_params: &[osprey_ast::TypeParam],
    return_type: Option<&osprey_ast::TypeExpr>,
) -> bool {
    return_type.is_some_and(|ret| {
        ret.generic_params.is_empty() && type_params.iter().any(|param| param.name == ret.name)
    })
}

/// Pre-pass: record parameter names so named-argument calls can be ordered,
/// parse `effect` operation signatures for `handle`/`perform`, and note the
/// generic bodies that are specialised by inlining rather than emitted.
fn record_declarations(cg: &mut Codegen, program: &Program) {
    for stmt in &program.statements {
        match stmt {
            Stmt::Function {
                name,
                type_params,
                parameters,
                return_type,
                body,
                position,
                ..
            } => {
                if returns_type_param(type_params, return_type.as_ref()) {
                    _ = cg.param_returns.insert(name.clone());
                }
                drop(cg.fn_params.insert(
                    name.clone(),
                    parameters.iter().map(|p| p.name.clone()).collect(),
                ));
                // A polymorphic function is specialised by inlining at each call
                // site, so keep its body reachable — and its definition line
                // coverable through the inline path [TESTING-COVERAGE-CODEGEN].
                if cg.is_generic_fn(name) {
                    drop(cg.fn_defs.insert(
                        name.clone(),
                        (parameters.clone(), body.clone().into(), *position),
                    ));
                    cg.cov_note_inline_fn(name, *position);
                } else {
                    crate::genfn::validation::record(cg, name, parameters, body);
                    crate::tco::record_arith_summary(cg, name, parameters, body);
                }
            }
            // A union an extern claims to return loses its MASK_DIRECT proof
            // (builder.rs `field_meta`); record those before any layout lands.
            Stmt::Extern {
                name,
                parameters,
                return_type,
                ..
            } => {
                // Implements [CALL-ARGUMENTS] without changing foreign ABI identity.
                drop(cg.extern_params.insert(
                    name.clone(),
                    parameters.iter().map(|p| p.name.clone()).collect(),
                ));
                if let Some(t) = return_type {
                    cg.poison_extern_ret(t);
                }
            }
            _ => {}
        }
    }
}

/// The first anchor every `main` starts with.
const FIRST_BOOT: &str = "call void @osp_prof_boot()";

/// Fail a test program that exits before its plan [TESTING-EXIT]. Whether the
/// program tests anything is known only once `main` is lowered, so the call
/// goes back in at the top. Exit handlers run last-armed first: ahead of every
/// other boot call, this one ends the process after the leak report and the
/// coverage dump are out.
fn arm_test_exit(cg: &mut Codegen) -> Result<()> {
    cg.add_extern("declare void @osp_test_arm()");
    cg.emit_before(FIRST_BOOT, "call void @osp_test_arm()")
}

/// Lower the file-scope statement `stmt`, followed by `rest` and a declared
/// main's body `entry`. Publishing and releasing a file binding belong to that
/// statement, not to main's first source line [DEBUGGER-BINDING-LIFETIME].
fn lower_file_statement(
    cg: &mut Codegen,
    stmt: &Stmt,
    rest: &[&Stmt],
    entry: Option<&Expr>,
) -> Result<()> {
    let _ = cg.set_debug_position(crate::stmt::stmt_position(stmt));
    crate::arc::begin_file_statement(cg, stmt, rest, entry);
    let lowered = crate::stmt::gen_local_stmt(cg, stmt);
    crate::arc::end_moves(cg);
    lowered?;
    crate::stmt::publish_binding(cg, stmt)?;
    crate::arc::release_dead_after(cg, rest, entry);
    Ok(())
}

/// The runtime anchors `main` starts with, before any user code runs.
fn emit_main_boot(cg: &mut Codegen) {
    // Anchor the profiler into the link and give it a deterministic activation
    // point: static archives only extract referenced objects, so without this
    // call a fiber-less program would link no profiler at all. A no-op unless
    // OSPREY_PROFILE is set [PROF-ACTIVATE-ENV], docs/specs/tooling/0028-Profiler.md.
    cg.add_extern("declare void @osp_prof_boot()");
    cg.emit(FIRST_BOOT);
    // Anchor the MEMORY backend the same way: an allocation-free program
    // would otherwise extract no backend object from the archive, and the ARC
    // leak sentinel (armed by OSPREY_ARC_DEBUG) must print even for a program
    // that never allocates — the differential harness requires the sentinel
    // for every passing arc run, so its absence must mean "broken", never
    // "small program" [MEM-BACKENDS].
    cg.add_extern("declare void @osp_mem_boot()");
    cg.emit("call void @osp_mem_boot()");
    // Register every coverable line's counter before user code runs; the
    // init body is rendered after all lowering [TESTING-COVERAGE-CODEGEN].
    cg.cov_emit_boot();
}

fn gen_function(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
) -> Result<()> {
    let param_sig = cg.fn_param_sig(name).unwrap_or_else(|| {
        vec![
            (
                ParamSig {
                    ty: LType::I64,
                    result_inner: None,
                    fiber: None,
                    inferred_type: None,
                },
                None,
            );
            parameters.len()
        ]
    });

    cg.begin_function(name, position);
    // The function's own name scopes every position-keyed type lookup inside
    // it, and only inside it: file-scope statements lowered afterwards look
    // their types up at file scope again.
    cg.within_source_function(name, |cg| {
        emit_function_body(cg, name, parameters, body, position, &param_sig)
    })
}

fn emit_function_body(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
    param_sig: &[(ParamSig, Option<String>)],
) -> Result<()> {
    let abort_abi = crate::effects::user_fn_abort_abi(cg, name);
    let decl_ret = crate::effects::declared_user_ret_spelling(cg, name);
    cg.abort.set_abi(abort_abi, Some(decl_ret));
    let emit_name = crate::effects::callee_symbol(cg, name);
    // Record any function-typed parameters so a call through one lowers to an
    // indirect call (the higher-order `f(x)` in `fn apply(f, x) = f(x)`).
    let fn_ptr_params: Vec<(String, osprey_types::Type)> =
        cg.prog.param_types(name).map_or_default(|ptys| {
            parameters
                .iter()
                .zip(ptys)
                .filter(|(_, t)| matches!(t, osprey_types::Type::Fun { .. }))
                .map(|(p, t)| (p.name.clone(), t.clone()))
                .collect()
        });
    for (n, t) in fn_ptr_params {
        cg.bind_fn_local(&n, t);
    }
    let mut params = Vec::new();
    for (i, (p, (pty, owner))) in parameters.iter().zip(param_sig.iter()).enumerate() {
        let reg = crate::llty::param_register(i);
        let mut v = crate::cast::incoming_param(cg, format!("%{reg}"), pty.clone(), owner.clone());
        v.inferred_type = cg
            .prog
            .param_types(name)
            .and_then(|types| types.get(i))
            .cloned();
        cg.emit_debug_param(&p.name, &v, i);
        crate::arc::own_parameter(cg, name, i, &p.name, &v);
        cg.bind(p.name.clone(), v);
        params.push((pty.ty, reg));
    }
    // A `-> Unit` function discards its body's value, so a body that is a
    // `match` over side-effecting arms needs no common arm type
    // ([`crate::pattern::finish_phi`]).
    cg.value_discarded = cg.fn_ret_is_unit(name);
    cg.cell_vars = crate::effects::captured_mut_vars(body);
    // The definition line counts as covered when the body executes
    // [TESTING-COVERAGE-CODEGEN].
    cg.cov_hit(position);
    if crate::tco::try_emit_checked_add_tco(cg, name, parameters, body, param_sig, &params)? {
        return Ok(());
    }
    let pure_cell = cg.ownership.pure_cell_fns.contains(name);
    let tco_in = crate::tco::SelfTcoInput {
        name,
        parameters,
        body,
        param_sig,
        llvm_params: &params,
    };
    match crate::tco::try_lower_self_tco(
        cg,
        &tco_in,
        |cg, expr| {
            crate::arc::with_elided_cell_pin(cg, pure_cell, |cg| gen_fn_body(cg, name, expr))
        },
        |cg, val| finish_return_value(cg, name, val),
    )? {
        crate::tco::SelfTcoOutcome::FastSpan(ret_ty) => {
            let ret_ty = ret_ty.unwrap_or_else(|| fallback_ret_ty(cg, name));
            cg.finish_function(&ret_ty, &emit_name, &params);
            if emit_name != name {
                crate::effects::emit_library_wrapper(cg, &ret_ty, name, &params);
            }
            return Ok(());
        }
        crate::tco::SelfTcoOutcome::NotTco if crate::effects::fn_needs_deadline_poll(cg, name) => {
            crate::effects::emit_deadline_poll(cg);
        }
        _ => {}
    }
    cg.tail.position = true;
    let body_val =
        crate::arc::with_elided_cell_pin(cg, pure_cell, |cg| gen_fn_body(cg, name, body))?;
    let jumped_all = cg.tail.jumped;
    if !jumped_all && !body_val.is_never() {
        crate::tco::accumulator::flush_self_tco_deferred(cg);
    }
    cg.tail = crate::tco::TailState::default();
    if jumped_all || body_val.is_never() {
        cg.emit("unreachable");
        let ret_ty = fallback_ret_ty(cg, name);
        cg.finish_function(&ret_ty, &emit_name, &params);
        if emit_name != name {
            crate::effects::emit_library_wrapper(cg, &ret_ty, name, &params);
        }
        return Ok(());
    }
    let ret_ty = finish_return_value(cg, name, body_val)?;
    cg.finish_function(&ret_ty, &emit_name, &params);
    if emit_name != name {
        crate::effects::emit_library_wrapper(cg, &ret_ty, name, &params);
    }
    Ok(())
}

fn finish_return_value(cg: &mut Codegen, name: &str, body_val: Value) -> Result<String> {
    crate::iter::reject_escape(cg, &body_val)?;
    let ret = coerce_return(cg, name, body_val)?;
    // Returns transfer +1; everything else the function owned drops here
    // [GC-ARC-PERCEUS].
    crate::arc::epilogue(cg, Some(&ret));
    let ret_ty = ret.llvm_ty();
    crate::effects::emit_fn_return(cg, &ret_ty, &ret.operand);
    Ok(ret_ty)
}

fn fallback_ret_ty(cg: &Codegen, name: &str) -> String {
    cg.prog.return_type(name).map_or_else(
        || {
            cg.fn_ret_ltype(name)
                .unwrap_or(LType::I64)
                .as_str()
                .to_owned()
        },
        |ty| {
            let sig = ParamSig::of(&cg.prog, ty);
            match sig.result_inner {
                Some(inner) => Value::result(String::new(), inner).llvm_ty(),
                None => sig.ty.as_str().to_owned(),
            }
        },
    )
}

/// Lower a function body. A body that IS a lambda (`fn makeAdder(n) = fn(x) =>
/// x + n`) becomes a closure cell typed by the function's declared/inferred
/// return type — the same signature its callers will use — so maker and caller
/// agree on the ABI.
fn gen_fn_body(cg: &mut Codegen, name: &str, body: &Expr) -> Result<Value> {
    if let Expr::Lambda {
        parameters,
        body: lbody,
        position,
        ..
    } = body
        && let Some(sig) = cg
            .prog
            .return_type(name)
            .and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
    {
        // The closure is the body's tail: nothing is read after it, so
        // an owned parameter it captures moves into its cell.
        crate::arc::scope_parameters(cg);
        crate::arc::begin_moves(cg, body, &std::collections::BTreeSet::new());
        let cell = crate::closure::emit_closure(cg, parameters, lbody, &sig, *position);
        crate::arc::end_moves(cg);
        return Ok(cell);
    }
    crate::expr::gen_body(cg, body)
}

/// Coerce a function body value to its declared return type. A `Result<T, E>`
/// return wraps a bare body into a Success block (or passes an existing Result
/// through); everything else coerces to the inferred scalar return type.
fn coerce_return(cg: &mut Codegen, name: &str, body: Value) -> Result<Value> {
    // A returned list literal leaves the only scope that knows it is the flat
    // layout — callers see `List<T>` [`crate::listlit::escaping`].
    let body = crate::listlit::escaping(cg, body);
    if let Some(ty) = cg.prog.return_type(name).cloned() {
        let signature = ParamSig::of(&cg.prog, &ty);
        return crate::cast::coerce_semantic_param(cg, body, &signature);
    }
    let ret_ty = cg.fn_ret_ltype(name).unwrap_or(LType::I64);
    // This cast never RECOVERS anything: a body of type `any` returned through
    // a concrete annotation is rejected by inference before emission
    // ([TYPE-ANY], `unify_assignable`), so the surviving `i64 -> i8*` direction
    // is only the uniform collection/fiber element ABI, whose element type the
    // owner tag still names — and no ownership crosses it. An `any` return is
    // the OTHER direction: `coerce_to` boxes it with its shape descriptor
    // ([`crate::anybox`]), which is where the erasing transfer happens (#208).
    crate::cast::coerce_to(cg, body, ret_ty)
}

/// A `many` arm must reach the backend as closures ([MULTI-HANDLE-MANY]). A
/// handler that still names a `many` operation here would be emitted on the
/// one-shot suspended stack and answer a second resumption with a
/// continuation that no longer exists, so the build stops instead.
fn reject_stack_bound_many(program: &Program) -> Result<()> {
    struct StackBound {
        operations: osprey_ast::OperationTable,
        found: Option<String>,
    }
    impl osprey_ast::AstVisitor for StackBound {
        fn expression(&mut self, expression: &Expr) {
            let Expr::Handler { effect, arms, .. } = expression else {
                return;
            };
            let many = arms.iter().find(|arm| {
                self.operations.multiplicity_of(effect, &arm.operation)
                    == osprey_ast::Multiplicity::Many
            });
            if let (None, Some(arm)) = (&self.found, many) {
                self.found = Some(format!("{effect}.{}", arm.operation));
            }
        }
    }
    let mut visitor = StackBound {
        operations: osprey_ast::OperationTable::collect(program),
        found: None,
    };
    osprey_ast::walk_program(program, &mut visitor);
    visitor.found.map_or(Ok(()), |operation| {
        Err(CodegenError::invalid(format!(
            "`{operation}` is declared `many` and its handler was not rewritten into closures; \
a suspended stack cannot be resumed twice"
        )))
    })
}
