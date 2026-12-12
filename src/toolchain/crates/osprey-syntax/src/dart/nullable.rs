//! Dart's nullable values over Osprey's `Result<T, Unit>` ([FLAVOR-DART-NULLABLE]):
//! `null` is the error case, a present value is `Success`, so a plain `T`
//! already satisfies `T?` at every value site.
use super::ast::{DartExpr, DartType};
use super::library::DartLibrary;
use super::lower::Lowerer;
use crate::Parsed;
use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, InterpolatedPart, MatchArm, Parameter, Pattern, Position,
    Stage, Stmt, TypeExpr,
};

/// `null`: the absent case of `Result<T, Unit>`.
pub(super) fn null_expr() -> Expr {
    Expr::TypeConstructor {
        name: "Failure".to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: "error".to_owned(),
            value: Expr::Block {
                statements: Vec::new(),
                value: None,
                position: None,
            },
        }],
    }
}

/// The operand compared with a literal `null` in `a == null`, `null != a` and
/// the like, with whether the comparison asks for presence (`!=`).
pub(super) fn null_test<'e>(
    op: &str,
    left: &'e DartExpr,
    right: &'e DartExpr,
) -> Option<(&'e DartExpr, bool)> {
    let present = match op {
        "==" => false,
        "!=" => true,
        _ => return None,
    };
    match (left, right) {
        (operand, DartExpr::Null) | (DartExpr::Null, operand) => Some((operand, present)),
        _ => None,
    }
}

/// `true` when `value` holds a value and `present`, or is absent and not `present`.
pub(super) fn presence(value: Expr, present: bool) -> Expr {
    let success = MatchArm {
        pattern: Pattern::Constructor {
            name: "Success".to_owned(),
            fields: Vec::new(),
            sub_patterns: Vec::new(),
        },
        body: Expr::Bool(present),
    };
    let failure = MatchArm {
        pattern: Pattern::Constructor {
            name: "Failure".to_owned(),
            fields: vec!["error".to_owned()],
            sub_patterns: vec![Pattern::Wildcard],
        },
        body: Expr::Bool(!present),
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![success, failure],
    }
}

/// The per-file helper that lifts a branch into `T?`: a plain `T` coerces to
/// `Success` at its parameter, an existing `T?` passes through unchanged.
const LIFT_FN: &str = "__dartNullable";

/// `value` lifted into `T?` through [`LIFT_FN`].
pub(super) fn lift(value: Expr) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier(LIFT_FN.to_owned())),
        arguments: vec![value],
        named_arguments: Vec::new(),
    }
}

/// The declaration of [`LIFT_FN`], emitted once into each file that uses it.
pub(super) fn lift_declaration() -> Vec<Stmt> {
    let source = format!("fn {LIFT_FN}<T>(value: Result<T, Unit>) -> Result<T, Unit> = value\n");
    crate::parse_program_with_flavor(&source, crate::Flavor::Default)
        .program
        .statements
}

/// `target?.rest`: `rest` with `binder` bound to the present value, else `null`.
pub(super) fn null_aware(target: Expr, binder: &str, rest: Expr) -> Expr {
    Expr::Match {
        value: Box::new(target),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec![binder.to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: lift(rest),
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Failure".to_owned(),
                    fields: vec!["error".to_owned()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: null_expr(),
            },
        ],
    }
}

/// A `T?` as Dart shows it in a string: the present value, else `null`.
pub(super) fn display(value: Expr) -> Expr {
    const SHOWN: &str = "__dart#shown";
    let shown = Expr::InterpolatedStr(vec![InterpolatedPart::Expr(Expr::Identifier(
        SHOWN.to_owned(),
    ))]);
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec![SHOWN.to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: shown,
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Failure".to_owned(),
                    fields: vec!["error".to_owned()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: Expr::Str("null".to_owned()),
            },
        ],
    }
}

/// Ternary branches where one side is a literal `null`: the other side is
/// lifted so both arms are `T?`.
pub(super) fn null_branches(then_expr: &DartExpr, else_expr: &DartExpr) -> (bool, bool) {
    match (then_expr, else_expr) {
        (DartExpr::Null, DartExpr::Null) => (false, false),
        (DartExpr::Null, _) => (false, true),
        (_, DartExpr::Null) => (true, false),
        _ => (false, false),
    }
}

/// Dart's one exception channel ([FLAVOR-DART-THROW]): every library throws
/// through this shared non-resuming effect, so a `catch` anywhere sees what
/// any library threw. The payload is erased because Dart throws any object.
pub(super) const THROW_EFFECT: &str = "dart_core::Errors::DartThrow";

/// The function a `throw` calls: it performs [`THROW_EFFECT`], which no
/// handler resumes, so no path through it returns and it stands in for any type.
const RAISE_PATH: [&str; 3] = ["dart_core", "Errors", "raise"];

/// The namespace declaring [`THROW_EFFECT`], emitted once per program.
const CORE_SOURCE: &str = "namespace dart_core;\n\nmodule Errors {\n    \
    export effect DartThrow {\n        control raise: fn(any) -> Unit\n    }\n    \
    export fn raise<T>(value: any) -> T !DartThrow = {\n        \
    perform DartThrow.raise(value)\n        raise(value)\n    }\n    \
    export fn unfilled<T>() -> T !DartThrow = raise(\"Dart flavor: an unfilled member slot was read\")\n}\n";

/// The function a read of a member slot its static type guarantees is
/// filled calls on the unreachable null arm ([FLAVOR-DART-MEMBER-SLOTS]).
pub(super) const UNFILLED_PATH: [&str; 3] = ["dart_core", "Errors", "unfilled"];

/// The name Dart's own `main` takes when the generated `main` wraps it.
const DART_MAIN: &str = "__dartMain";

/// Dart's message for `e!` on `null`.
const NULL_CHECK_MESSAGE: &str = "Null check operator used on a null value";

/// Synthetic handler sites, above the range used by Dart state effects.
const ERROR_HANDLER_COLUMN: u32 = 200_000;

/// Throw the string `message`.
pub(super) fn raise_error(message: &str) -> Expr {
    raise_string(Expr::Str(message.to_owned()))
}

/// `throw value`, for a value of any type.
pub(super) fn raise_string(message: Expr) -> Expr {
    raise_typed_string(message, None)
}

fn raise_typed_string(message: Expr, ty: Option<(TypeExpr, Position)>) -> Expr {
    let function = Expr::Path(osprey_ast::SymbolPath::new(RAISE_PATH));
    let function = if let Some((ty, pos)) = ty {
        Expr::TypeApply {
            function: Box::new(function),
            type_args: vec![ty],
            position: Some(pos),
        }
    } else {
        function
    };
    Expr::Call {
        function: Box::new(function),
        arguments: vec![message],
        named_arguments: Vec::new(),
    }
}

impl Lowerer<'_> {
    /// `value!`: the present value, else Dart's uncaught null-check error.
    /// An interpolated expression: a nullable one shows its value or `null`,
    /// as Dart's `toString` does, never the `Result` that carries it.
    pub(super) fn lower_shown(&mut self, expr: &DartExpr) -> Expr {
        let hint = self.expression_type_hint(expr);
        let nullable = matches!(hint, Some(DartType::Nullable(_)));
        let is_uri = matches!(
            hint.as_ref().map(DartType::non_nullable),
            Some(DartType::Named { name, .. }) if name == "Uri"
        );
        let needs_show = self.project.is_some()
            && !nullable
            && !is_uri
            && matches!(
                hint.as_ref().map(DartType::non_nullable),
                Some(DartType::Named { name, .. })
                    if !matches!(name.as_str(), "String" | "string" | "int" | "double" | "num" | "float" | "bool" | "Object" | "dynamic")
            );
        let lowered = self.lower_expr(expr);
        if is_uri && !nullable && self.project.is_some() {
            return Expr::Call {
                function: Box::new(Expr::Identifier("Uri_toString".to_owned())),
                arguments: vec![lowered],
                named_arguments: Vec::new(),
            };
        }
        if needs_show {
            return Expr::Call {
                function: Box::new(Expr::Identifier("dartShow".to_owned())),
                arguments: vec![lowered],
                named_arguments: Vec::new(),
            };
        }
        if nullable {
            return display(lowered);
        }
        lowered
    }

    pub(super) fn lower_null_check(&mut self, inner: &DartExpr, pos: Position) -> Expr {
        let hint = self.expression_type_hint(inner);
        if let Some(ref ty) = hint
            && !matches!(ty, DartType::Nullable(_))
            && !matches!(ty, DartType::Named { name, args, .. } if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic"))
        {
            return self.lower_expr(inner);
        }
        self.raises_null_check = true;
        let ty = match hint {
            Some(DartType::Nullable(ty)) => Some((self.lower_type(&ty), pos)),
            _ => None,
        };
        checked_value(self.lower_expr(inner), NULL_CHECK_MESSAGE, ty)
    }
}

pub(super) fn checked_value(value: Expr, message: &str, ty: Option<(TypeExpr, Position)>) -> Expr {
    let binder = "__dart#checked";
    let payload = Expr::Identifier(binder.to_owned());
    let payload = match &ty {
        Some((ty, pos)) => fit_payload(payload, ty, *pos),
        None => payload,
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec![binder.to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: payload,
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Failure".to_owned(),
                    fields: vec!["error".to_owned()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: raise_typed_string(Expr::Str(message.to_owned()), ty),
            },
        ],
    }
}

/// Keep the element's declared representation across the native list's word ABI.
pub(super) fn fit_payload(value: Expr, ty: &TypeExpr, pos: Position) -> Expr {
    let name = "__dart#payload".to_owned();
    let function = Expr::Lambda {
        parameters: vec![Parameter {
            name: name.clone(),
            ty: Some(ty.clone()),
            inline_constraint: false,
        }],
        return_type: Some(ty.clone()),
        body: Box::new(Expr::Identifier(name)),
        position: Some(pos),
    };
    Expr::Call {
        function: Box::new(function),
        arguments: vec![value],
        named_arguments: Vec::new(),
    }
}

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
    let core = crate::parse_program_with_flavor(CORE_SOURCE, crate::Flavor::Default);
    output.program.statements.extend(core.program.statements);
}

fn install_uncaught_handler(statements: &mut [Stmt], library: Option<DartLibrary<'_>>) {
    if let Some(body) = entry_main_body(statements, library) {
        *body = uncaught_handler(std::mem::replace(body, Expr::Integer(0)));
    }
}

/// The body of the Dart entry's `main`, inside its namespace when it has one.
fn entry_main_body<'a>(
    statements: &'a mut [Stmt],
    library: Option<DartLibrary<'_>>,
) -> Option<&'a mut Expr> {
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
        Stmt::Function { name, body, .. } if name == "main" => Some(body),
        _ => None,
    })
}

fn uncaught_handler(body: Expr) -> Expr {
    let parameter = "message".to_owned();
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: THROW_EFFECT.to_owned(),
        arms: vec![HandlerArm {
            operation: "raise".to_owned(),
            params: vec![parameter.clone()],
            body: Expr::Call {
                function: Box::new(Expr::Identifier("print".to_owned())),
                arguments: vec![Expr::InterpolatedStr(vec![
                    InterpolatedPart::Text("Unhandled exception:\n".to_owned()),
                    InterpolatedPart::Expr(Expr::Identifier(parameter)),
                ])],
                named_arguments: Vec::new(),
            },
            position: None,
        }],
        return_clause: None,
        finally: None,
        body: Box::new(body),
        position: Some(Position {
            line: 1,
            column: ERROR_HANDLER_COLUMN,
        }),
    }
}
