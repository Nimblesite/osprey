//! The Dart entry's handler for an exception nothing caught ([FLAVOR-DART-THROW]):
//! it prints Dart's report and ends the program with a failing exit status.
use super::library::DartLibrary;
use super::nullable::{errors_module_source, THROW_EFFECT};
use crate::Parsed;
use osprey_ast::{Expr, HandlerArm, InterpolatedPart, Parameter, Position, Stage, Stmt, TypeExpr};

/// The name Dart's own `main` takes when the generated `main` wraps it.
const DART_MAIN: &str = "__dartMain";

/// Synthetic handler sites, above the range used by Dart state effects.
const ERROR_HANDLER_COLUMN: u32 = 200_000;

/// The exit status `dart run` gives a program an uncaught exception ends.
const UNCAUGHT_EXIT: i64 = 255;

/// Renames Dart's `main` so a generated `main` can wrap it in the
/// uncaught-exception handler ([`install_throw_effect`]).
pub(super) fn wrap_dart_main(statements: &mut Vec<Stmt>) {
    let mut has_main = false;
    for stmt in statements.iter_mut() {
        if let Stmt::Function { name, .. } = stmt
            && name == "main"
        {
            DART_MAIN.clone_into(name);
            has_main = true;
        }
    }
    if has_main {
        let source = format!("fn main() = {DART_MAIN}()\n");
        let parsed = crate::parse_program_with_flavor(&source, crate::Flavor::Default);
        statements.extend(parsed.program.statements);
    }
}

/// Declares [`THROW_EFFECT`] once for the whole batch and catches what
/// escapes the Dart entry, as Dart's uncaught-exception report.
pub(super) fn install_throw_effect(
    outputs: &mut [Parsed],
    sources: &[(&str, Option<DartLibrary<'_>>)],
) {
    let entry = super::mutable_store::find_entry_index(outputs, sources);
    let entry_library = entry
        .and_then(|index| sources.get(index))
        .and_then(|(_, lib)| *lib);
    let Some(output) = outputs.get_mut(entry.unwrap_or_default()) else {
        return;
    };
    if entry.is_some() {
        install_uncaught_handler(&mut output.program.statements, entry_library);
    }
    for source in [errors_module_source(), super::faults::module_source()] {
        let core = crate::parse_program_with_flavor(&source, crate::Flavor::Default);
        debug_assert!(core.errors.is_empty(), "{:?}", core.errors);
        output.program.statements.extend(core.program.statements);
    }
}

/// Puts the entry's `main` under the handler. A `main` that is not `int`
/// loses its declared type, because it now answers the exit status.
fn install_uncaught_handler(statements: &mut [Stmt], library: Option<DartLibrary<'_>>) {
    let returns_int = dart_main_returns_int(statements);
    if let Some((return_type, body)) = entry_main(statements, library) {
        if !returns_int {
            *return_type = None;
        }
        *body = uncaught_handler(std::mem::replace(body, Expr::Integer(0)), returns_int);
    }
}

/// Whether Dart's own `main`, wrapped or not, is declared `int`: that value
/// is already the exit status. Any other `main` that completes exits 0.
fn dart_main_returns_int(statements: &[Stmt]) -> bool {
    statements.iter().any(|stmt| match stmt {
        Stmt::Namespace { body, .. } => dart_main_returns_int(body),
        Stmt::Function {
            name, return_type, ..
        } => {
            [DART_MAIN, "main"].contains(&name.as_str())
                && return_type
                    .as_ref()
                    .is_some_and(|written| written.name == "int")
        }
        _ => false,
    })
}

/// The declared type and body of the Dart entry's `main`, inside its
/// namespace when it has one.
fn entry_main<'a>(
    statements: &'a mut [Stmt],
    library: Option<DartLibrary<'_>>,
) -> Option<(&'a mut Option<TypeExpr>, &'a mut Expr)> {
    let namespace = library.map(DartLibrary::namespace);
    let scope = match namespace {
        None => statements,
        Some(namespace) => statements.iter_mut().find_map(|stmt| match stmt {
            Stmt::Namespace { name, body, .. } if name.label() == namespace => {
                Some(body.as_mut_slice())
            }
            _ => None,
        })?,
    };
    scope.iter_mut().find_map(|stmt| match stmt {
        Stmt::Function {
            name,
            return_type,
            body,
            ..
        } if name == "main" => Some((return_type, body)),
        _ => None,
    })
}

/// `body` under the handler that reports an uncaught exception and ends the
/// program with [`UNCAUGHT_EXIT`], as `dart run` does ([FLAVOR-DART-THROW]).
fn uncaught_handler(body: Expr, returns_int: bool) -> Expr {
    let parameter = "message".to_owned();
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: THROW_EFFECT.to_owned(),
        arms: vec![HandlerArm {
            operation: "raise".to_owned(),
            params: vec![parameter.clone()],
            body: uncaught_report(parameter),
            position: None,
        }],
        return_clause: (!returns_int).then(|| Box::new(completed_with_success())),
        finally: None,
        body: Box::new(body),
        position: Some(Position {
            line: 1,
            column: ERROR_HANDLER_COLUMN,
        }),
    }
}

fn uncaught_report(message: String) -> Expr {
    let report = Expr::Call {
        function: Box::new(Expr::Identifier("print".to_owned())),
        arguments: vec![Expr::InterpolatedStr(vec![
            InterpolatedPart::Text("Unhandled exception:\n".to_owned()),
            InterpolatedPart::Expr(super::thrown::shown(Expr::Identifier(message))),
        ])],
        named_arguments: Vec::new(),
    };
    Expr::Block {
        statements: vec![Stmt::Expr {
            value: report,
            doc: None,
            position: None,
        }],
        value: Some(Box::new(Expr::Integer(UNCAUGHT_EXIT))),
        position: None,
    }
}

/// `_completed => 0`: whatever a `main` that is not `int` ends with.
fn completed_with_success() -> Expr {
    Expr::Lambda {
        parameters: vec![Parameter {
            name: "_completed".to_owned(),
            ty: None,
            inline_constraint: false,
        }],
        return_type: None,
        body: Box::new(Expr::Integer(0)),
        position: None,
    }
}
