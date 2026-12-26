//! The errors and exceptions `dart:core` and Flutter declare
//! ([FLAVOR-DART-THROW]). Each is a record of its message, of the text Dart's
//! `toString` gives it, and of the class tag a runtime test reads
//! ([FLAVOR-DART-RUNTIME-TAG]), as a class the program declares carries one.
use super::ast::{DartArg, DartDecl, DartExpr, DartType};
use super::hierarchy::ProjectIndex;
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use super::lower_forms::{let_stmt, positional_call};
use super::lower_runtime_type::{runtime_type_field, TYPE_NAME};
use super::nullable;
use osprey_ast::{Expr, Position, Stmt};
use std::fmt::Write as _;

/// The tag field as the core library's source writes it: its real name is not
/// one a program can write.
const WRITTEN_TAG: &str = "dartTypeName";

/// The field holding what `toString` answers.
pub(super) const SHOWN_AS: &str = "shownAs";

/// The class above every `dart:core` error.
const ERROR: &str = "Error";

/// The message a constructor was given, bound to be read twice.
const MESSAGE: &str = "__dart#message";

/// An error class: its name, the classes above it a program can name, and how
/// its text starts.
struct CoreError {
    name: &'static str,
    supertypes: &'static [&'static str],
    title: &'static str,
}

const fn core_error(
    name: &'static str,
    supertypes: &'static [&'static str],
    title: &'static str,
) -> CoreError {
    CoreError {
        name,
        supertypes,
        title,
    }
}

const CORE_ERRORS: [CoreError; 11] = [
    core_error("StateError", &[ERROR], "Bad state"),
    core_error("ArgumentError", &[ERROR], "Invalid argument(s)"),
    core_error("RangeError", &["ArgumentError", ERROR], "RangeError"),
    core_error(
        "UnimplementedError",
        &["UnsupportedError", ERROR],
        "UnimplementedError",
    ),
    core_error("UnsupportedError", &[ERROR], "Unsupported operation"),
    core_error("FormatException", &["Exception"], "FormatException"),
    core_error("Exception", &[], "Exception"),
    core_error("TypeError", &[ERROR], "Instance of 'TypeError'"),
    core_error("LateError", &[ERROR], "LateInitializationError"),
    core_error("AssertionError", &[ERROR], "Assertion failed"),
    core_error("FlutterError", &["AssertionError", ERROR], "FlutterError"),
];

/// Whether `dart:core` or Flutter declares the error class `name`.
pub(super) fn is_core_error(name: &str) -> bool {
    CORE_ERRORS.iter().any(|error| error.name == name)
}

/// Whether `name(…)` or `name.member(…)` builds a core error.
pub(super) fn builds_core_error(name: &str, member: Option<&str>) -> bool {
    is_core_error(name)
        && member.is_none_or(|member| ["value", "notNull", "range", "index"].contains(&member))
}

/// The fields a runtime test reads back from an erased core error, besides its
/// tag. An `AssertionError`'s message may be `null`.
pub(super) fn scalar_fields(name: &str) -> Option<Vec<(String, &'static str)>> {
    (is_core_error(name) && name != "AssertionError")
        .then(|| ["message", SHOWN_AS].map(|field| (field.to_owned(), "string")))
        .map(Vec::from)
}

/// The type of what `error.message` answers: text, or for an `AssertionError`
/// text or `null`.
pub(super) fn message_type(class: &str, field: &str) -> Option<DartType> {
    let text = super::lower_context::named_dart_type("String", Position::default());
    match class {
        _ if field != "message" || !is_core_error(class) => None,
        "AssertionError" => Some(DartType::Nullable(Box::new(text))),
        _ => Some(text),
    }
}

/// How `name`'s text follows from its `message`, as Osprey source.
fn text_source(error: &CoreError) -> String {
    match error.name {
        "FormatException" => format!(
            "match message == \"\" {{ true => {0}_bare() false => \"{1}: \" + message }}",
            error.name, error.title
        ),
        "AssertionError" => format!("\"{}: \\\"\" + message + \"\\\"\"", error.title),
        "FlutterError" => "listGet(dartSplit(message, \"\\n\"), 0) ?: \"\"".to_owned(),
        _ => format!("\"{}: \" + message", error.title),
    }
}

/// The declarations the core library holds for every core error: its record,
/// `C_of(message, text)`, `C_text(message)` and `C_bare()`, the text of one
/// built without a message.
pub(super) fn core_errors_source() -> String {
    CORE_ERRORS.iter().fold(String::new(), |mut source, error| {
        let name = error.name;
        let message = if name == "AssertionError" {
            "Option<string>"
        } else {
            "string"
        };
        let _infallible = write!(
            source,
            "    export type {name} = {name} {{ message: {message}, {SHOWN_AS}: string }}\n    \
                 export fn {name}_of(message: {message}, text: string) -> {name} = \
                 {name} {{ message: message, {SHOWN_AS}: text, {WRITTEN_TAG}: {name:?} }}\n    \
                 export fn {name}_text(message: string) -> string = {}\n    \
                 export fn {name}_bare() -> string = {:?}\n",
            text_source(error),
            error.title
        );
        source
    })
}

/// `class C extends Error` as `class C implements Error`: Dart's `Error` has no
/// member a subclass inherits here, and a class above every hierarchy the
/// program declares would only hide where each one starts.
pub(super) fn errors_as_interfaces(files: &mut [SyntaxFile]) {
    let mut classes: Vec<_> = files
        .iter_mut()
        .flatten()
        .flat_map(|(file, _)| &mut file.decls)
        .filter_map(|decl| match decl {
            DartDecl::Class(class) => Some(class),
            _ => None,
        })
        .collect();
    if classes.iter().any(|class| class.name == ERROR) {
        return;
    }
    for class in &mut classes {
        let is_error =
            |parent: &mut DartType| matches!(parent, DartType::Named { name, .. } if name == ERROR);
        class.interfaces.extend(class.superclass.take_if(is_error));
    }
}

/// Gives every core error its class tag, whose name no source can write.
pub(super) fn tag_core_errors(statements: &mut [Stmt]) {
    for statement in statements {
        match statement {
            Stmt::Namespace { body, .. } => tag_core_errors(body),
            Stmt::Module { body, .. } => {
                for item in body {
                    tag_core_errors(std::slice::from_mut(&mut item.declaration));
                }
            }
            Stmt::Type { name, variants, .. } if is_core_error(name) => {
                for variant in variants {
                    variant.fields.push(runtime_type_field());
                }
            }
            Stmt::Function {
                body: Expr::TypeConstructor { name, fields, .. },
                ..
            } if is_core_error(name) => {
                for field in fields.iter_mut().filter(|field| field.name == WRITTEN_TAG) {
                    TYPE_NAME.clone_into(&mut field.name);
                }
            }
            _ => {}
        }
    }
}

impl ProjectIndex {
    /// The core errors that are a `name`, unless the program declares a class
    /// of that name itself.
    pub(super) fn core_error_members(&self, name: &str) -> Vec<String> {
        CORE_ERRORS
            .iter()
            .filter(|error| error.name == name || error.supertypes.contains(&name))
            .filter(|error| !self.classes.contains_key(error.name))
            .map(|error| error.name.to_owned())
            .collect()
    }
}

impl Lowerer<'_> {
    /// Whether `ty` is a core error, not a class the program declares.
    pub(super) fn names_core_error(&self, ty: &DartType) -> bool {
        matches!(ty, DartType::Named { name, args, .. } if args.is_empty()
            && is_core_error(name)
            && self.project.is_some_and(|index| !index.classes.contains_key(name)))
    }

    /// `value`, a core error, as Dart's `toString` shows it.
    pub(super) fn show_core_error(&mut self, value: &DartExpr) -> Expr {
        Expr::FieldAccess {
            target: Box::new(self.lower_expr(value)),
            field: SHOWN_AS.to_owned(),
        }
    }

    /// `C(message)` of the core error `name`.
    pub(super) fn build_core_error(&mut self, name: &str, args: &[DartArg], pos: Position) -> Expr {
        let optional = name == "AssertionError";
        let Some(message) = args.first().map(|arg| self.lower_expr(&arg.value)) else {
            let missing = if optional {
                nullable::null_expr()
            } else {
                Expr::Str(String::new())
            };
            let text = positional_call(&format!("{name}_bare"), Vec::new());
            return positional_call(&format!("{name}_of"), vec![missing, text]);
        };
        let read = || Expr::Identifier(MESSAGE.to_owned());
        let text = positional_call(&format!("{name}_text"), vec![read()]);
        let given = if optional {
            nullable::some_expr(read())
        } else {
            read()
        };
        let built = positional_call(&format!("{name}_of"), vec![given, text]);
        Expr::Block {
            statements: vec![let_stmt(MESSAGE, message, Some(pos))],
            value: Some(Box::new(built)),
            position: Some(pos),
        }
    }
}
