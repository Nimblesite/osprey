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
        name: "Error".to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: "message".to_owned(),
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
    let arm = |name: &str, answer: bool| MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields: Vec::new(),
            sub_patterns: Vec::new(),
        },
        body: Expr::Bool(answer),
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![arm("Success", present), arm("Error", !present)],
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
    let arm = |name: &str, fields: Vec<String>, body: Expr| MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields,
            sub_patterns: Vec::new(),
        },
        body,
    };
    Expr::Match {
        value: Box::new(target),
        arms: vec![
            arm("Success", vec![binder.to_owned()], lift(rest)),
            arm("Error", Vec::new(), null_expr()),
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

/// The generated function an `e!` on `null` calls: it raises Dart's uncaught
/// error through a `control` operation no handler resumes, so no path through
/// it returns and it stands in for any type.
const NULL_CHECK_FN: &str = "__dartNullCheckFailed";

/// The name Dart's own `main` takes when the generated `main` wraps it.
const DART_MAIN: &str = "__dartMain";

/// Dart's message for `e!` on `null`.
const NULL_CHECK_MESSAGE: &str = "Null check operator used on a null value";

/// Synthetic handler sites, above the range used by Dart state effects.
const ERROR_HANDLER_COLUMN: u32 = 200_000;

/// Raise a `DartError` with `message` via [`NULL_CHECK_FN`].
pub(super) fn raise_error(message: &str) -> Expr {
    raise_string(Expr::Str(message.to_owned()))
}

/// Raise a Dart string exception using the same non-resuming effect as a failed null check.
pub(super) fn raise_string(message: Expr) -> Expr {
    raise_typed_string(message, None)
}

fn raise_typed_string(message: Expr, ty: Option<(TypeExpr, Position)>) -> Expr {
    let function = Expr::Identifier(NULL_CHECK_FN.to_owned());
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
    pub(super) fn lower_null_check(&mut self, inner: &DartExpr, pos: Position) -> Expr {
        self.raises_null_check = true;
        let ty = match self.expression_type_hint(inner) {
            Some(DartType::Nullable(ty)) => Some((self.lower_type(&ty), pos)),
            _ => None,
        };
        checked_value(self.lower_expr(inner), NULL_CHECK_MESSAGE, ty)
    }
}

pub(super) fn checked_value(value: Expr, message: &str, ty: Option<(TypeExpr, Position)>) -> Expr {
    let binder = "__dart#checked";
    let arm = |name: &str, fields: Vec<String>, body: Expr| MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields,
            sub_patterns: Vec::new(),
        },
        body,
    };
    let payload = Expr::Identifier(binder.to_owned());
    let payload = match &ty {
        Some((ty, pos)) => fit_payload(payload, ty, *pos),
        None => payload,
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            arm("Success", vec![binder.to_owned()], payload),
            arm(
                "Error",
                Vec::new(),
                raise_typed_string(Expr::Str(message.to_owned()), ty),
            ),
        ],
    }
}

/// Keep the element's declared representation across the native list's word ABI.
fn fit_payload(value: Expr, ty: &TypeExpr, pos: Position) -> Expr {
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

/// Declares the uncaught-error effect and [`NULL_CHECK_FN`], and wraps Dart's
/// `main` so an uncaught error prints Dart's report and ends the program.
pub(super) fn install_null_check(statements: &mut Vec<Stmt>, library: Option<DartLibrary<'_>>) {
    let effect_name = library_error_name(library);
    let mut has_main = false;
    for stmt in statements.iter_mut() {
        if let Stmt::Function { name, .. } = stmt {
            if name == "main" {
                DART_MAIN.clone_into(name);
                has_main = true;
            }
        }
    }
    let main = if has_main {
        format!("fn main() = {DART_MAIN}()\n")
    } else {
        String::new()
    };
    let source = format!(
        "effect {effect_name} {{\n    control raise: fn(string) -> Unit\n}}\n\
         fn {NULL_CHECK_FN}<T>(message: string) -> T !{effect_name} = {{\n    \
         perform {effect_name}.raise(message)\n    {NULL_CHECK_FN}(message)\n}}\n{main}"
    );
    let mut declarations = crate::parse_program_with_flavor(&source, crate::Flavor::Default);
    install_entry_handlers(
        &mut declarations.program.statements,
        [effect_name],
        ERROR_HANDLER_COLUMN,
    );
    let _ = statements.splice(0..0, declarations.program.statements);
}

fn library_error_name(library: Option<DartLibrary<'_>>) -> String {
    let Some(lib) = library else {
        return "DartError".to_owned();
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in lib.namespace().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("DartError_{hash:016x}")
}

/// Catch effects of separately lowered Dart libraries at the configured Dart entry.
pub(super) fn install_library_error_handlers(
    outputs: &mut [Parsed],
    sources: &[(&str, Option<DartLibrary<'_>>)],
) {
    let Some(entry) = super::mutable_store::find_entry_index(outputs, sources) else {
        return;
    };
    let effects: Vec<_> = outputs
        .iter()
        .zip(sources)
        .enumerate()
        .filter(|(index, _)| *index != entry)
        .filter_map(|(_, (output, (_, library)))| library_error(output, (*library)?))
        .collect();
    if effects.is_empty() {
        return;
    }
    let entry_library = sources.get(entry).and_then(|(_, lib)| *lib);
    if let Some(output) = outputs.get_mut(entry) {
        if let Some(library) = entry_library {
            let namespace = library.namespace();
            for stmt in &mut output.program.statements {
                if let Stmt::Namespace { name, body, .. } = stmt {
                    if name.label() == namespace {
                        install_entry_handlers(body, effects, ERROR_HANDLER_COLUMN + 1);
                        return;
                    }
                }
            }
        } else {
            install_entry_handlers(
                &mut output.program.statements,
                effects,
                ERROR_HANDLER_COLUMN + 1,
            );
        }
    }
}

fn library_error(output: &Parsed, library: DartLibrary<'_>) -> Option<String> {
    let namespace = library.namespace();
    let effect_name = library_error_name(Some(library));
    for stmt in &output.program.statements {
        if let Stmt::Namespace { name, body, .. } = stmt {
            if name.label() == namespace
                && body.iter().any(|s| has_library_error(s, &effect_name))
            {
                return Some(format!("{namespace}::Library::{effect_name}"));
            }
        }
    }
    None
}

fn has_library_error(stmt: &Stmt, effect_name: &str) -> bool {
    let Stmt::Module { path, body, .. } = stmt else {
        return false;
    };
    path.segments == ["Library"]
        && body.iter().any(|item| {
            matches!(item.declaration.as_ref(), Stmt::Effect { name, .. } if name == effect_name)
        })
}

fn install_entry_handlers(
    statements: &mut [Stmt],
    effects: impl IntoIterator<Item = String>,
    first_column: u32,
) {
    for stmt in statements {
        if let Stmt::Function { name, body, .. } = stmt {
            if name == "main" {
                *body = effects
                    .into_iter()
                    .zip(first_column..)
                    .fold(body.clone(), |inner, (effect, column)| {
                        uncaught_handler(inner, effect, column)
                    });
                return;
            }
        }
    }
}

fn uncaught_handler(body: Expr, effect: String, column: u32) -> Expr {
    let parameter = "message".to_owned();
    Expr::Handler {
        stage: Stage::Dynamic,
        effect,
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
        position: Some(Position { line: 1, column }),
    }
}
