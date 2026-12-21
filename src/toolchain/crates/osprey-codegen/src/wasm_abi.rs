//! The typed browser guest and WASI libc boundaries [WASM-WEB-ABI].

use osprey_ast::{Position, Program, Stmt};

/// The stable public name of the optional guest event handler.
pub const DISPATCH: &str = "osprey_web_dispatch";

/// Whether the portable runtime supplies this browser notification.
#[must_use]
pub fn is_web_import(name: &str) -> bool {
    matches!(name, "osprey_web_render" | "osprey_web_command")
}

/// Whether the target permits this libc function with its declared WASI signature.
#[must_use]
pub fn is_wasi_libc_import(name: &str) -> bool {
    name == "perror"
}

fn is_dispatcher(name: &str) -> bool {
    name == DISPATCH
        || osprey_ast::symbol::demangle(name)
            .is_some_and(|source| source.rsplit("::").next() == Some(DISPATCH))
}

/// The symbol of the event handler, including any project namespace mangling.
#[must_use]
pub fn dispatcher(program: &Program) -> Option<&str> {
    program
        .statements
        .iter()
        .find_map(|statement| match statement {
            Stmt::Function { name, .. } if is_dispatcher(name) => Some(name.as_str()),
            _ => None,
        })
}

/// Validate Wasm host signatures and make sure the dispatcher can handle its own effects.
///
/// # Errors
/// Returns a diagnostic when a host function has the wrong signature or unhandled effects.
pub fn validate(program: &Program) -> Result<(), String> {
    let boundaries: Vec<_> = program
        .statements
        .iter()
        .filter_map(wasm_boundary)
        .collect();
    if boundaries.is_empty() {
        return Ok(());
    }
    let checked = crate::retained_check(program)
        .map_err(|errors| unresolved_browser_effects(program, &errors))?;
    let verdict = boundaries
        .into_iter()
        .try_for_each(|(name, position)| validate_wasm_signature(checked.types(), name, position))
        .and_then(|()| validate_dispatcher_effects(program, checked.library_exports()));
    crate::set_reused_check(Some(checked));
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
        _ => (&["string"], "int", "browser", "(string) -> int"),
    }
}

fn wasm_boundary(statement: &Stmt) -> Option<(&str, Option<Position>)> {
    match statement {
        Stmt::Extern { name, position, .. } if is_wasi_libc_import(name) => Some((name, *position)),
        _ => browser_boundary(statement),
    }
}

fn browser_boundary(statement: &Stmt) -> Option<(&str, Option<Position>)> {
    match statement {
        Stmt::Extern { name, position, .. } if is_web_import(name) => Some((name, *position)),
        Stmt::Function { name, position, .. } => is_dispatcher(name).then_some((name, *position)),
        _ => None,
    }
}
