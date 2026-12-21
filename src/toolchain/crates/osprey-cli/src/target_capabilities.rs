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
    };
    walk_program(program, &mut visitor);
    visitor.error.map_or(Ok(()), Err)?;
    if target.is_wasm_module() {
        osprey_codegen::wasm_abi::validate(program)?;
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
            && !osprey_codegen::wasm_abi::is_web_import(name)
            && !(self.target.has(capability::FERROUI_IMPORTS)
                && osprey_wasm::is_ferroui_extern(name))
            && !osprey_codegen::wasm_abi::is_wasi_libc_import(name)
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
                        && self.operations.multiplicity_of(base, &arm.operation)
                            != osprey_ast::Multiplicity::Abort
                        && !self.target.has(capability::ONE_SHOT_CONTINUATIONS);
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
            Expr::Spawn { .. }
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
