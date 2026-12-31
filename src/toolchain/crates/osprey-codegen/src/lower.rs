//! Program/function/statement orchestration — the top-level walk over the
//! module: emit each user function (parameter and return types taken from
//! inference), then synthesize `main` from either a user `main` or the trailing
//! top-level statements.

use crate::builder::{Codegen, CodegenOptions, Linkage};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position, Program, Stmt};

mod entrypoints;
mod functions;
mod main_entry;
#[cfg(test)]
mod reuse_tests;
pub use entrypoints::{
    compile_browser_wasm, compile_direct_wasm, compile_host_program, compile_library,
    compile_program, compile_program_arith_trace, compile_program_coverage, compile_program_debug,
    compile_program_symbolic, compile_wasm_library, compile_wasm_program,
    compile_wasm_program_arith_trace,
};
use functions::gen_function;
use main_entry::{arm_test_exit, emit_main_boot, lower_file_statement};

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
    crate::genfn::record_lambda_callers(&mut cg, program);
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
