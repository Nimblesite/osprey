//! Reject target facilities before code generation or toolchain discovery.
//! Implements [IOS-TARGET-CAPABILITIES], [ANDROID-TARGET-CAPABILITIES] and [WASM-TARGET-CAPABILITIES].
use crate::target::{capability, Target};
use osprey_ast::{
    stmt_meta, walk_program, AstVisitor, Expr, OperationTable, Position, Program, Stmt,
};
use std::collections::BTreeSet;

const FIBER_FNS: &[&str] = &[
    "await",
    "fiberDone",
    "yield",
    "fiber_yield",
    "Channel",
    "send",
    "recv",
    "sleep",
];
const TERMINAL_FNS: &[&str] = &[
    "termRawMode",
    "termCols",
    "termRows",
    "termReadKey",
    "termClear",
    "termMoveCursor",
    "termHideCursor",
    "termShowCursor",
];
const WEB_IMPORTS: &[&str] = &["osprey_web_render", "osprey_web_command"];
const WASI_LIBC_IMPORTS: &[&str] = &["perror", "abort"];

pub(crate) fn validate(program: &Program, target: &Target) -> Result<(), String> {
    if capability::ALL
        .iter()
        .all(|capability| target.has(capability))
    {
        return Ok(());
    }
    let mut visitor = Capabilities {
        target,
        position: None,
        error: None,
        required: required_builtins(program),
        operations: OperationTable::collect(program),
        captured: osprey_types::captured_effects(program),
    };
    walk_program(program, &mut visitor);
    visitor.error.map_or(Ok(()), Err)?;
    if target.is_wasm_module() {
        validate_wasm_abi(program)?;
    }
    Ok(())
}

/// An app-library target cannot honour a link directive: the archive holds no
/// library and the host application links every import. Refuse it before any
/// toolchain work rather than defer its discovery to the host's linker.
pub(crate) fn validate_links(source: &str, target: &Target) -> Result<(), String> {
    if target.has(capability::LINK_DIRECTIVES) {
        return Ok(());
    }
    crate::linking::unscoped_link_directive(source).map_or(Ok(()), |feature| {
        Err(format!(
            "target `{}` does not support {feature}; use a supported target or link the library in the host application",
            target.name
        ))
    })
}

struct Capabilities<'a> {
    target: &'a Target,
    position: Option<Position>,
    error: Option<String>,
    required: BTreeSet<String>,
    operations: OperationTable,
    /// Effects a `many` region runs as closures: they need no continuation
    /// support from the target ([MULTI-WASM]).
    captured: BTreeSet<String>,
}

impl Capabilities<'_> {
    fn reject(&mut self, feature: &str) {
        if self.error.is_some() {
            return;
        }
        let location = self.position.map_or_else(String::new, |position| {
            format!(" near line {}:{}", position.line, position.column + 1)
        });
        self.error = Some(format!(
            "target `{}` does not support {feature}{location}; use a supported target or implement the platform operation in the host application",
            self.target.name
        ));
    }

    fn builtin(&mut self, name: &str) {
        if !self.required.contains(name) {
            return;
        }
        if let Some(feature) = builtin_feature(self.target, name) {
            self.reject(&format!("{feature} builtin `{name}`"));
        }
    }
}

/// The feature a builtin needs when the target's row lacks it [TARGET-CAPS].
fn builtin_feature(target: &Target, name: &str) -> Option<&'static str> {
    // The Cast transport links into every native archive, desktop and mobile; only targets with no
    // C runtime underneath refuse it [FFI-TLS-CLIENT].
    let network = [crate::sandbox::NETWORK_FNS, crate::sandbox::MEDIA_FNS].concat();
    let groups: [(&[&str], &str, &str); 7] = [
        (FIBER_FNS, capability::FIBERS, "fiber concurrency"),
        (
            &network,
            capability::TLS_AND_MEDIA,
            "TLS, file serving and media render",
        ),
        (crate::sandbox::HTTP_FNS, capability::HTTP, "HTTP"),
        (
            crate::sandbox::WEBSOCKET_FNS,
            capability::WEBSOCKET,
            "WebSocket",
        ),
        (
            crate::sandbox::PROCESS_FNS,
            capability::PROCESSES,
            "process spawning",
        ),
        (TERMINAL_FNS, capability::TERMINAL, "terminal control"),
        (DIRECTORY_FNS, capability::DIRECTORIES, "directory access"),
    ];
    groups
        .iter()
        .find(|(names, _, _)| names.contains(&name))
        .and_then(|(_, needed, label)| (!target.has(needed)).then_some(*label))
}

/// Lexical free-variable analysis distinguishes platform builtins from local
/// values, parameters, pattern binders and explicitly declared host imports.
fn required_builtins(program: &Program) -> BTreeSet<String> {
    let mut normalized = program.clone();
    let fields = record_fields(program);
    for statement in &mut normalized.statements {
        osprey_ast::mutate::statement_children_mut(statement, &mut |expression| {
            normalize_methods(expression, &fields);
        });
    }
    let mut collector = FunctionUses {
        bound: global_bindings(&normalized.statements),
        required: statement_uses(&normalized.statements),
    };
    walk_program(&normalized, &mut collector);
    collector.required
}

fn statement_uses(statements: &[Stmt]) -> BTreeSet<String> {
    let mut required = BTreeSet::new();
    osprey_ast::freevars::free_idents_of_stmts(statements, None, &mut required);
    for statement in statements {
        if let Stmt::Function { name, .. } | Stmt::Extern { name, .. } = statement {
            let _ = required.remove(name);
        }
    }
    required
}

fn global_bindings(statements: &[Stmt]) -> BTreeSet<String> {
    statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Let { name, .. } | Stmt::Function { name, .. } | Stmt::Extern { name, .. } => {
                Some(name.clone())
            }
            _ => None,
        })
        .collect()
}

struct FunctionUses {
    bound: BTreeSet<String>,
    required: BTreeSet<String>,
}

impl AstVisitor for FunctionUses {
    fn statement(&mut self, statement: &Stmt) {
        if let Stmt::Function {
            parameters, body, ..
        } = statement
        {
            let mut names = BTreeSet::new();
            osprey_ast::freevars::free_idents(body, &mut names);
            names.retain(|name| {
                !self.bound.contains(name)
                    && !parameters.iter().any(|parameter| &parameter.name == name)
            });
            self.required.extend(names);
        }
    }
}

/// Every field a record type declares.
fn record_fields(program: &Program) -> BTreeSet<String> {
    let mut fields = BTreeSet::new();
    for statement in &program.statements {
        if let Stmt::Type { variants, .. } = statement {
            fields.extend(
                variants
                    .iter()
                    .flat_map(|v| v.fields.iter().map(|f| f.name.clone())),
            );
        }
    }
    fields
}

/// `x.m(args)` is UFCS `m(x, args)` unless a record declares a field `m`:
/// inference leaves a call open while its receiver is a type variable, and
/// `res.send(text)` on such a record reads the field, never the `send` builtin.
/// A real channel `send` written that way still fails at the wasm link.
/// [WASM-TARGET-CAPABILITIES]
fn normalize_methods(expression: &mut Expr, fields: &BTreeSet<String>) {
    osprey_ast::mutate::children_mut(expression, &mut |child| normalize_methods(child, fields));
    if let Expr::MethodCall {
        target,
        method,
        arguments,
        named_arguments,
    } = expression
    {
        if fields.contains(method.as_str()) {
            return;
        }
        *expression = Expr::Call {
            function: Box::new(Expr::Identifier(method.clone())),
            arguments: std::iter::once((**target).clone())
                .chain(arguments.iter().cloned())
                .collect(),
            named_arguments: named_arguments.clone(),
        };
    }
}

fn validate_wasm_abi(program: &Program) -> Result<(), String> {
    let boundaries: Vec<_> = program
        .statements
        .iter()
        .filter_map(wasm_boundary)
        .collect();
    if boundaries.is_empty() {
        return Ok(());
    }
    let checked = osprey_codegen::retained_check(program)
        .map_err(|errors| unresolved_browser_effects(program, &errors))?;
    let verdict = boundaries
        .into_iter()
        .try_for_each(|(name, position)| validate_wasm_signature(checked.types(), name, position))
        .and_then(|()| validate_dispatcher_effects(program, checked.library_exports()));
    osprey_codegen::set_reused_check(Some(checked));
    verdict
}

fn validate_dispatcher_effects(
    program: &Program,
    proof: &osprey_types::LibraryExports,
) -> Result<(), String> {
    let names: Vec<_> = browser_functions(program)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let errors = proof.errors(&names);
    if errors.is_empty() {
        return Ok(());
    }
    Err(unresolved_browser_effects(program, &errors))
}

fn unresolved_browser_effects(program: &Program, errors: &[osprey_types::TypeError]) -> String {
    let messages = errors
        .iter()
        .map(|error| error.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let position = browser_functions(program)
        .first()
        .and_then(|(_, position)| *position);
    format!(
        "target `wasm32` does not support browser ABI with unresolved effects{}: {messages}",
        location(position)
    )
}

fn browser_functions(program: &Program) -> Vec<(&str, Option<Position>)> {
    program
        .statements
        .iter()
        .filter(|statement| matches!(statement, Stmt::Function { .. }))
        .filter_map(browser_boundary)
        .collect()
}

fn location(position: Option<Position>) -> String {
    position.map_or_else(String::new, |p| {
        format!(" near line {}:{}", p.line, p.column + 1)
    })
}

fn validate_wasm_signature(
    types: &osprey_types::ProgramTypes,
    name: &str,
    position: Option<Position>,
) -> Result<(), String> {
    let (params, result, abi, signature) = wasm_signature(name);
    let expected = (
        params.iter().map(|name| wasm_scalar(name)).collect(),
        wasm_scalar(result),
    );
    if types.functions.get(name) == Some(&expected) {
        return Ok(());
    }
    Err(format!(
        "target `wasm32` does not support {abi} ABI for `{name}`{}: expected {signature}",
        location(position)
    ))
}

// Implements [WASI-LIBC-ABI]: these libc calls need no additional host imports,
// and their exact signatures prevent a source declaration from changing C ABI.
fn wasm_scalar(name: &str) -> osprey_types::Type {
    osprey_types::Type::Con {
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn wasm_signature(
    name: &str,
) -> (
    &'static [&'static str],
    &'static str,
    &'static str,
    &'static str,
) {
    match name {
        "perror" => (&["string"], "Unit", "WASI libc", "(string) -> Unit"),
        "abort" => (&[], "Unit", "WASI libc", "() -> Unit"),
        _ => (&["string"], "int", "browser", "(string) -> int"),
    }
}

fn wasm_boundary(statement: &Stmt) -> Option<(&str, Option<Position>)> {
    match statement {
        Stmt::Extern { name, position, .. } if WASI_LIBC_IMPORTS.contains(&name.as_str()) => {
            Some((name, *position))
        }
        _ => browser_boundary(statement),
    }
}

fn browser_boundary(statement: &Stmt) -> Option<(&str, Option<Position>)> {
    match statement {
        Stmt::Extern { name, position, .. } if WEB_IMPORTS.contains(&name.as_str()) => {
            Some((name, *position))
        }
        Stmt::Function { name, position, .. } => {
            let source = osprey_ast::symbol::demangle(name).unwrap_or_else(|| name.clone());
            (source.rsplit("::").next() == Some("osprey_web_dispatch")).then_some((name, *position))
        }
        _ => None,
    }
}

/// Why THIS target cannot suspend a request. The two targets are blocked for
/// unrelated reasons, and a diagnostic that cites the other one sends the
/// reader to a roadmap that will never move their build.
/// [WASM-TARGET-CAPABILITIES] [IOS-TARGET-CAPABILITIES]
fn continuation_limit(target: &Target) -> &'static str {
    if target.is_wasm_module() {
        "wasm32 acquires one-shot continuations when the stack-switching proposal lands"
    } else {
        "a suspended continuation cannot cross or outlive a synchronous host call"
    }
}

/// Directory builtins have no implementation in this WASI profile
/// [BUILTIN-FILE-LISTDIR].
const DIRECTORY_FNS: &[&str] = &[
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

impl AstVisitor for Capabilities<'_> {
    fn statement(&mut self, statement: &Stmt) {
        self.position = stmt_meta::statement_position(statement);
        if let Stmt::Extern { name, .. } = statement
            && !self.target.has(capability::FOREIGN_CALLS)
            && !WEB_IMPORTS.contains(&name.as_str())
            && !WASI_LIBC_IMPORTS.contains(&name.as_str())
            && !crate::wasm::HOST_IMPORTS.contains(&name.as_str())
        {
            self.reject(&format!("foreign C import `{name}`"));
        }
    }

    fn expression(&mut self, expression: &Expr) {
        match expression {
            // Declared control operations need continuation support even when
            // an arm abandons without resuming. Implements [MULTI-WASM].
            Expr::Handler { effect, arms, .. } => {
                let base = osprey_ast::effect_name::base(effect);
                for arm in arms {
                    let suspends = self.operations.mode_of(base, &arm.operation).is_control()
                        && !self.target.has(capability::ONE_SHOT_CONTINUATIONS)
                        && !self.captured.contains(base);
                    if !suspends {
                        continue;
                    }
                    // A module-scoped effect reaches here under its encoded
                    // symbol; the author wrote `Clocks::Clock`, so that is what
                    // the diagnostic must say.
                    let effect = osprey_ast::symbol::demangle_message(effect);
                    let why = continuation_limit(self.target);
                    self.reject(&format!(
                        "a continuation for `{effect}.{}` ({why})",
                        arm.operation
                    ));
                }
            }
            Expr::Spawn(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::Send { .. }
            | Expr::Recv(_)
            | Expr::Select { .. }
                if !self.target.has(capability::FIBERS) =>
            {
                self.reject("fiber concurrency");
            }
            Expr::Identifier(name) => self.builtin(name),
            Expr::MethodCall { method, .. } => self.builtin(method),
            _ => {}
        }
    }
}
