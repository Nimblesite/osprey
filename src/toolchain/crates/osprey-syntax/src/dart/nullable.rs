//! Dart's nullable values over Osprey's `Option<T>` ([FLAVOR-DART-NULLABLE]):
//! `null` is `None`, a present value is `Some`. Nothing coerces a plain `T`
//! into `T?`: the frontend lifts it into `Some` where the static type says so.
use super::ast::{DartExpr, DartType};
use super::library::DartLibrary;
use super::lower::Lowerer;
use crate::Parsed;
use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, InterpolatedPart, MatchArm, Parameter, Pattern, Position,
    Stage, Stmt, TypeExpr,
};

/// `null`: `Option`'s `None`.
pub(super) fn null_expr() -> Expr {
    Expr::Identifier(NONE.to_owned())
}

const SOME: &str = "Some";
const NONE: &str = "None";

/// A present `value`: `Some { value }`.
pub(super) fn some_expr(value: Expr) -> Expr {
    Expr::TypeConstructor {
        name: SOME.to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: "value".to_owned(),
            value,
        }],
    }
}

/// `Some { value: sub }`.
pub(super) fn some_pat(sub: Pattern) -> Pattern {
    Pattern::Constructor {
        name: SOME.to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: vec![sub],
    }
}

/// `None`.
pub(super) fn none_pat() -> Pattern {
    Pattern::Constructor {
        name: NONE.to_owned(),
        fields: Vec::new(),
        sub_patterns: Vec::new(),
    }
}

/// `Some { value }`, binding `value`.
fn some_value_pat() -> Pattern {
    Pattern::Constructor {
        name: SOME.to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: Vec::new(),
    }
}

/// `matched` when `value` (a `T?` when `nullable`) holds something `sub`
/// matches, else `otherwise`.
pub(super) fn match_maybe_some(
    nullable: bool,
    value: Expr,
    sub: Pattern,
    matched: Expr,
    otherwise: Expr,
) -> Expr {
    if nullable {
        match_present(value, Some(sub), matched, otherwise)
    } else {
        super::lower_forms::match_or_default(value, sub, matched, otherwise)
    }
}

/// The binder a refutable `Some` payload test reads the payload through.
const PAYLOAD_BINDER: &str = "__dart#some";

/// `present` when `value` is `Some` (binding `value`, or matching `sub`),
/// else `absent`.
/// A refutable `sub` tests the bound payload in a match of its own, so a
/// type test reads an erased payload as a whole `any` ([TYPE-ANY-REIFIED]).
pub(super) fn match_present(
    value: Expr,
    sub: Option<Pattern>,
    present: Expr,
    absent: Expr,
) -> Expr {
    let (pattern, present) = match sub {
        None => (some_value_pat(), present),
        Some(sub) if super::lower_forms::pattern_is_irrefutable(&sub) => (some_pat(sub), present),
        Some(sub) => {
            let payload = Expr::Identifier(PAYLOAD_BINDER.to_owned());
            let tested =
                super::lower_forms::match_or_default(payload, sub, present, absent.clone());
            (
                some_pat(Pattern::Binding(PAYLOAD_BINDER.to_owned())),
                tested,
            )
        }
    };
    super::lower_forms::match_or_default(value, pattern, present, absent)
}

/// `match value { Some { value: binder } => present, None => absent }`.
/// A `value` that is itself a `match` takes this match into each of its arms,
/// and a written `Some`/`None` picks its arm directly, so no `Option` is
/// matched without its type (case-of-case).
pub(super) fn match_some(value: Expr, binder: &str, present: Expr, absent: Expr) -> Expr {
    match value {
        Expr::Identifier(name) if name == NONE => absent,
        Expr::TypeConstructor {
            name, mut fields, ..
        } if name == SOME && fields.len() == 1 => {
            let bound = fields.remove(0).value;
            Expr::Block {
                statements: vec![super::lower_forms::let_stmt(binder, bound, None)],
                value: Some(Box::new(present)),
                position: None,
            }
        }
        Expr::Match { value: inner, arms } => Expr::Match {
            value: inner,
            arms: arms
                .into_iter()
                .map(|arm| MatchArm {
                    pattern: arm.pattern,
                    body: match_some(arm.body, binder, present.clone(), absent.clone()),
                })
                .collect(),
        },
        value => Expr::Match {
            value: Box::new(value),
            arms: vec![
                MatchArm {
                    pattern: some_pat(Pattern::Binding(binder.to_owned())),
                    body: present,
                },
                MatchArm {
                    pattern: none_pat(),
                    body: absent,
                },
            ],
        },
    }
}

/// `value ?? fallback`: the present value, else `fallback`. A `T?`
/// `fallback` keeps the whole expression a `T?`.
pub(super) fn or_default(value: Expr, fallback: Expr, fallback_nullable: bool) -> Expr {
    const PRESENT: &str = "__dart#orValue";
    let present = Expr::Identifier(PRESENT.to_owned());
    let present = if fallback_nullable {
        some_expr(present)
    } else {
        present
    };
    match_some(value, PRESENT, present, fallback)
}

/// `current ??= value`: `current` when present, else `value` lifted into `T?`.
pub(super) fn assign_if_null(current: Expr, value: Expr, hint: Option<&DartType>) -> Expr {
    const PRESENT: &str = "__dart#kept";
    match_some(
        current,
        PRESENT,
        some_expr(Expr::Identifier(PRESENT.to_owned())),
        lift(value, hint),
    )
}

/// An Osprey `Result` read as Dart's `T?`: its failure is `null`.
pub(super) fn result_as_nullable(value: Expr) -> Expr {
    const PRESENT: &str = "__dart#present";
    super::lower_forms::match_result(
        value,
        vec![PRESENT.to_owned()],
        some_expr(Expr::Identifier(PRESENT.to_owned())),
        null_expr(),
    )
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
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern: some_pat(Pattern::Wildcard),
                body: Expr::Bool(present),
            },
            MatchArm {
                pattern: none_pat(),
                body: Expr::Bool(!present),
            },
        ],
    }
}

/// `value` as a `T?` given its static type `hint`: an existing `T?` passes
/// through, anything else is present. A wrong guess for an unknown `hint`
/// is a type error, never a silent `Option<Option<T>>`.
pub(super) fn lift(value: Expr, hint: Option<&DartType>) -> Expr {
    match hint {
        Some(DartType::Nullable(_)) => value,
        _ => some_expr(value),
    }
}

/// `target?.rest`: `rest` with `binder` bound to the present value, else
/// `null`; `rest`'s own `T?` is flattened into one layer.
pub(super) fn null_aware(
    target: Expr,
    binder: &str,
    rest: Expr,
    rest_hint: Option<&DartType>,
) -> Expr {
    match_some(target, binder, lift(rest, rest_hint), null_expr())
}

/// A `T?` as Dart shows it in a string: the present value, else `null`.
pub(super) fn display(value: Expr) -> Expr {
    const SHOWN: &str = "__dart#shown";
    let shown = Expr::InterpolatedStr(vec![InterpolatedPart::Expr(Expr::Identifier(
        SHOWN.to_owned(),
    ))]);
    match_some(value, SHOWN, shown, Expr::Str("null".to_owned()))
}

/// Dart's one exception channel ([FLAVOR-DART-THROW]): every library throws
/// through this shared non-resuming effect, so a `catch` anywhere sees what
/// any library threw. The payload is erased because Dart throws any object.
pub(super) const THROW_EFFECT: &str = "dart_core::Errors::DartThrow";

/// The function a `throw` calls: it performs [`THROW_EFFECT`], which no
/// handler resumes, so no path through it returns and it stands in for any type.
pub(super) const RAISE_PATH: [&str; 3] = ["dart_core", "Errors", "raise"];

/// Whether `expr` calls `raise`: no path through it returns, so a member
/// access on such a receiver never runs and the call stands for the whole
/// expression (#755).
pub(super) fn is_raise(expr: &Expr) -> bool {
    let Expr::Call { function, .. } = expr else {
        return false;
    };
    matches!(function.as_ref(), Expr::Path(path) if path.segments.iter().map(String::as_str).eq(RAISE_PATH))
}

/// The namespace declaring [`THROW_EFFECT`], emitted once per program.
const CORE_SOURCE: &str = "namespace dart_core;\n\nmodule Errors {\n    \
    export effect DartThrow {\n        control abort raise: fn(any) -> never\n    }\n    \
    export fn raise<T>(value: any) -> T !DartThrow = perform DartThrow.raise(value)\n    \
    export fn unfilled<T>() -> T !DartThrow = raise(\"Dart flavor: an unfilled member slot was read\")\n";

/// The fixed messages of the faults the lowering inserts. Each is written
/// once, in `dart_core::Errors` as `message<i>()`, so the user's file never
/// carries the compiler's own literal (#744).
const FAULTS: [&str; 12] = [
    "unreachable: every path returned",
    "Failed assertion",
    "Negative shift count",
    NULL_CHECK_MESSAGE,
    "type cast failed",
    "Invalid mutable object handle",
    "Bad state: No element",
    "RangeError: index out of range",
    "RangeError: list is empty",
    "List index out of range",
    "FormatException: Invalid radix-10 number",
    super::numbers::NOT_FINITE,
];

/// [`CORE_SOURCE`] with one `message<i>()` function per [`FAULTS`] message.
fn errors_module_source() -> String {
    let faults: Vec<String> = FAULTS
        .iter()
        .enumerate()
        .map(|(index, message)| format!("    export fn message{index}() -> string = {message:?}\n"))
        .collect();
    format!("{CORE_SOURCE}{}}}\n", faults.concat())
}

/// `Some(value)` for an `Object?` slot: `dartSomeAny` erases the payload to
/// `any` at its parameter, so it arrives reified ([TYPE-ANY-REIFIED]).
pub(super) fn erased_some(value: Expr) -> Expr {
    super::lower_forms::positional_call("dartSomeAny", vec![value])
}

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
    raise_string(message_expr(message))
}

/// A fault message: a call to its `dart_core::Errors::message<i>()` when it
/// is one of [`FAULTS`], else the literal.
fn message_expr(message: &str) -> Expr {
    FAULTS
        .iter()
        .position(|fault| *fault == message)
        .map_or_else(
            || Expr::Str(message.to_owned()),
            |index| Expr::Call {
                function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                    RAISE_PATH[0].to_owned(),
                    RAISE_PATH[1].to_owned(),
                    format!("message{index}"),
                ]))),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            },
        )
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
        let hint = self
            .expression_type_hint(expr)
            .map(|ty| super::lower::awaited(&ty).clone());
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
        if needs_show
            && let Some(ty) = hint.as_ref()
            && let Some(shown) = self.dart_show(expr, ty)
        {
            return shown;
        }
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

/// `value!`: the present value of a `T?`, else a `throw` of `message`.
pub(super) fn checked_value(value: Expr, message: &str, ty: Option<(TypeExpr, Position)>) -> Expr {
    checked(value, message, ty, match_some)
}

/// A builtin `Result` read by Dart as checked: its success value, else a
/// `throw` of `message` (an index or key out of range).
pub(super) fn checked_result(value: Expr, message: &str, ty: Option<(TypeExpr, Position)>) -> Expr {
    checked(value, message, ty, |value, binder, present, absent| {
        super::lower_forms::match_result(value, vec![binder.to_owned()], present, absent)
    })
}

fn checked(
    value: Expr,
    message: &str,
    ty: Option<(TypeExpr, Position)>,
    matcher: fn(Expr, &str, Expr, Expr) -> Expr,
) -> Expr {
    let binder = "__dart#checked";
    let payload = Expr::Identifier(binder.to_owned());
    let payload = match &ty {
        Some((ty, pos)) => fit_payload(payload, ty, *pos),
        None => payload,
    };
    let absent = raise_typed_string(message_expr(message), ty);
    matcher(value, binder, payload, absent)
}

/// Keep the element's declared representation across the native list's word ABI.
pub(super) fn fit_payload(value: Expr, ty: &TypeExpr, pos: Position) -> Expr {
    let name = "__dart#payload".to_owned();
    let synth = super::synthetic_type(ty.clone());
    let function = Expr::Lambda {
        parameters: vec![Parameter {
            name: name.clone(),
            ty: Some(synth.clone()),
            inline_constraint: false,
        }],
        return_type: Some(synth),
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
    let core = crate::parse_program_with_flavor(&errors_module_source(), crate::Flavor::Default);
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
