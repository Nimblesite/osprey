//! Flavor-neutral desugarings — the canonical AST shapes that more than one
//! surface form lowers to.
//!
//! A surface form that exists in both flavors must produce the *same* node from
//! both, or the twin pair stops emitting identical LLVM IR ([FLAVOR-IR-EQUIV]).
//! Stating the shape once here is what makes that true by construction rather
//! than by review.

use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, MatchArm, Parameter, Pattern, Position, Stage, Stmt,
    TypeExpr,
};

/// The built-in `Result` constructors. Their payload binds by ROLE — `value`
/// carries the success payload, `error` the failure payload — rather than by
/// column, so they are the one constructor pattern whose binders stay in
/// `fields` in both flavors.
const RESULT_OK: &str = "Success";
const RESULT_ERR: &str = "Error";

pub(crate) fn is_result_ctor(name: &str) -> bool {
    name == RESULT_OK || name == RESULT_ERR
}

/// The canonical constructor pattern for a list of binders written *positionally*.
///
/// Default spells its two destructures apart: `Ctor { a, b }` binds each binder
/// to the field of the same name, while `Ctor(a, b)` binds by column. ML has
/// only the positional `Ctor a b`, so its binders must land in `sub_patterns`
/// too — lowering them into `fields` made a well-typed ML arm read the slot
/// that happened to share the binder's spelling, and read nothing at all when
/// no field did ([TYPE-UNION-POSITIONAL], [FLAVOR-LOWER-CONTRACT]).
pub(crate) fn ctor_pattern(name: String, binders: Vec<String>) -> Pattern {
    if is_result_ctor(&name) {
        if binders.as_slice() == ["_"] {
            let field = if name == RESULT_OK {
                "value"
            } else {
                "message"
            };
            return Pattern::Constructor {
                name,
                fields: vec![field.to_string()],
                sub_patterns: vec![Pattern::Wildcard],
            };
        }
        // `Error Low` names a case of the payload, so it tests the payload and
        // binds nothing ([PATTERN-NESTED]). Read as a binder it took every case.
        if let [case] = binders.as_slice()
            && osprey_ast::is_constructor_name(case)
        {
            return Pattern::Constructor {
                name,
                fields: Vec::new(),
                sub_patterns: vec![Pattern::Binding(case.clone())],
            };
        }
        return Pattern::Constructor {
            name,
            fields: binders,
            sub_patterns: Vec::new(),
        };
    }
    // A `_` payload binds nothing, exactly as the Default flavor's
    // `Ctor(_)` lowers ([FLAVOR-IR-EQUIV]).
    let sub_pattern = |binder: String| match binder.as_str() {
        "_" => Pattern::Wildcard,
        _ => Pattern::Binding(binder),
    };
    Pattern::Constructor {
        name,
        fields: Vec::new(),
        sub_patterns: binders.into_iter().map(sub_pattern).collect(),
    }
}

/// `Ctor(p, …)` in either flavor. A lone binder under a `Result`
/// constructor binds the payload by role, exactly as `Success found` does
/// ([PATTERN-RESULT-BINDERS]); anything else takes its column
/// ([PATTERN-NESTED]).
pub(crate) fn positional_ctor_pattern(name: String, slots: Vec<Pattern>) -> Pattern {
    if let [Pattern::Binding(binder)] = slots.as_slice()
        && is_result_ctor(&name)
    {
        return ctor_pattern(name, vec![binder.clone()]);
    }
    Pattern::Constructor {
        name,
        fields: Vec::new(),
        sub_patterns: slots,
    }
}

/// `Ctor { a, b: p }` / ML `Ctor(a = p)`: bare fields bind by name; once any
/// slot is a pattern the arm carries every slot as a labelled alias
/// ([PATTERN-NESTED]).
pub(crate) fn labelled_ctor_pattern(name: String, slots: Vec<(String, Pattern)>) -> Pattern {
    if slots
        .iter()
        .all(|(field, slot)| slot.slot_binder() == field)
    {
        return Pattern::Constructor {
            name,
            fields: slots.into_iter().map(|(field, _)| field).collect(),
            sub_patterns: Vec::new(),
        };
    }
    let (fields, sub_patterns) = slots.into_iter().unzip();
    Pattern::Constructor {
        name,
        fields,
        sub_patterns,
    }
}

/// The two-arm boolean match that conditional forms in both flavors desugar
/// to: Default `if`/`else` and the Default ternary `{ c } ? a : b`.
pub(crate) fn bool_match(condition: Expr, then: Expr, otherwise: Expr) -> Expr {
    Expr::Match {
        value: Box::new(condition),
        arms: vec![bool_arm(true, then), bool_arm(false, otherwise)],
    }
}

/// `result ?: fallback` as an explicit exhaustive Result match. Keeping this
/// distinct from [`bool_match`] prevents an ordinary `if result` or ternary
/// condition from acquiring implicit Result-unwrapping semantics.
pub(crate) fn result_default(scrutinee: Expr, fallback: Expr) -> Expr {
    let payload = osprey_ast::RESULT_DEFAULT_PAYLOAD;
    Expr::Match {
        value: Box::new(scrutinee),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: RESULT_OK.to_string(),
                    fields: vec![payload.to_string()],
                    sub_patterns: Vec::new(),
                },
                body: Expr::Identifier(payload.to_string()),
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: RESULT_ERR.to_string(),
                    fields: vec!["message".to_string()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: fallback,
            },
        ],
    }
}

fn bool_arm(matches: bool, body: Expr) -> MatchArm {
    MatchArm {
        pattern: Pattern::Literal(Box::new(Expr::Bool(matches))),
        body,
    }
}

/// [ARITH-CHECKED] One sealed handler for every surface of checked arithmetic.
pub(crate) fn arithmetic_try(body: Expr, cleanup: Option<Expr>, position: Position) -> Expr {
    let arms = osprey_ast::ARITH_FAULT_OPERATIONS
        .into_iter()
        .map(try_arm)
        .collect();
    let value = osprey_ast::TRY_VALUE_BINDER;
    let complete = Expr::Lambda {
        parameters: vec![Parameter {
            name: value.to_owned(),
            ty: None,
            inline_constraint: false,
        }],
        return_type: None,
        body: Box::new(result_variant(RESULT_OK, "value", value)),
        position: None,
    };
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: osprey_ast::ARITH_EFFECT.to_owned(),
        arms,
        return_clause: Some(Box::new(complete)),
        finally: cleanup.map(Box::new),
        body: Box::new(normalize_block(body)),
        position: Some(position),
    }
}

/// Uniform issue+remedy diagnostic when `attempt(...)` receives the wrong
/// arguments in Python, TypeScript or Dart flavors ([ARITH-CHECKED]).
pub(crate) const ATTEMPT_ARITY_MESSAGE: &str =
    "`attempt` expects one zero-argument function. Pass a single thunk to `attempt`.";

/// `attempt(work)` runs the thunk under the same sealed handler as `try`.
pub(crate) fn arithmetic_attempt(work: Expr, position: Position) -> Expr {
    let body = match work {
        Expr::Lambda {
            parameters,
            return_type: None,
            body,
            ..
        } if parameters.is_empty() => *body,
        work => Expr::call(work, Vec::new()),
    };
    arithmetic_try(body, None, position)
}

fn try_arm(operation: &str) -> HandlerArm {
    let fault = osprey_ast::TRY_FAULT_BINDER;
    HandlerArm {
        operation: operation.to_owned(),
        params: vec![fault.to_owned()],
        body: result_variant(RESULT_ERR, "message", fault),
        position: None,
    }
}

fn result_variant(variant: &str, field: &str, binder: &str) -> Expr {
    Expr::TypeConstructor {
        name: variant.to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: field.to_owned(),
            value: Expr::Identifier(binder.to_owned()),
        }],
    }
}

pub(crate) fn normalize_block(expr: Expr) -> Expr {
    match expr {
        Expr::Block {
            statements,
            value,
            position,
        } => block(statements, value, position),
        expr => expr,
    }
}

/// A layout block: its statements and trailing value. A block with no
/// statements IS its value — an ML layout body and a Default `handle` region
/// lower to one node ([FLAVOR-IR-EQUIV]). Braces the user wrote are not layout
/// and keep their [`Expr::Block`] (see the Default block lowering).
pub(crate) fn block(
    statements: Vec<Stmt>,
    value: Option<Box<Expr>>,
    position: Option<Position>,
) -> Expr {
    match (statements.is_empty(), value) {
        (true, Some(value)) => *value,
        (_, value) => Expr::Block {
            statements,
            value,
            position,
        },
    }
}

/// `spawnDaemon(token) body` is an untimed `spawn` whose body first presents
/// the token ([ERR-MODEL-GAPS-DAEMON]); no AST node of its own.
pub(crate) fn spawn_daemon(token: Expr, body: Expr, position: Option<Position>) -> Expr {
    let grant = Expr::Call {
        function: Box::new(Expr::Identifier(osprey_ast::DAEMON_GRANT.to_owned())),
        arguments: vec![token],
        named_arguments: Vec::new(),
    };
    Expr::Spawn {
        body: Box::new(Expr::Block {
            statements: vec![Stmt::Expr {
                value: grant,
                doc: None,
                position,
            }],
            value: Some(Box::new(body)),
            position,
        }),
        deadline: None,
    }
}

/// Preserve an executable expression's source anchor without adding work.
/// Implements [TESTING-COVERAGE-CODEGEN]; position-blind rendering erases this scope.
pub(crate) fn positioned(value: Expr, position: Option<Position>) -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: Some(Box::new(value)),
        position,
    }
}

/// A conditional form's condition, anchored where it is written so a type error
/// names it ([TYPE-ERROR-LOCATED]). An operator is left bare: a binary one carries
/// its own position, and the termination, staging and tail-call passes read the
/// comparison in place.
pub(crate) fn condition(value: Expr, position: Position) -> Expr {
    match value {
        Expr::Binary { .. } | Expr::Unary { .. } | Expr::Bool(_) | Expr::Block { .. } => value,
        unlocated => positioned(unlocated, Some(position)),
    }
}

/// A record field's type in the canonical spelling [`osprey_ast::TypeField`]
/// stores, shared by every frontend that lowers typed annotations.
pub(crate) fn field_type(ty: &TypeExpr) -> String {
    if ty.is_function {
        let result = ty
            .return_type
            .as_deref()
            .map_or_else(|| "Unit".into(), field_type);
        return format!(
            "({}) -> {result}",
            ty.parameter_types
                .iter()
                .map(field_type)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    osprey_ast::effect_name::instantiated(&ty.name, &ty.generic_params)
}

/// Whether `value` belongs to a generic family at run time: `List`, `Map` or
/// `Function` ([TYPE-ANY-FAMILY]). The value is erased first, so one whose type
/// is already known answers too.
pub(crate) fn family_test(value: Expr, family: &str, position: Position) -> Expr {
    let held = osprey_ast::generated_name("held", 0);
    let erased = Stmt::Let {
        name: held.clone(),
        mutable: false,
        ty: Some(TypeExpr::named("any")),
        value,
        doc: None,
        position: Some(position),
    };
    let arm = |pattern, answer| MatchArm {
        pattern,
        body: Expr::Bool(answer),
    };
    let selected = Pattern::TypeAnnotated {
        name: osprey_ast::generated_name("tested", 0),
        ty: TypeExpr::named(family),
    };
    let test = Expr::Match {
        value: Box::new(Expr::Identifier(held)),
        arms: vec![arm(selected, true), arm(Pattern::Wildcard, false)],
    };
    block(vec![erased], Some(Box::new(test)), Some(position))
}

/// `handle E as cap { … }` over its region: `cap` names a fresh instance of
/// `E` for that region only, and the handler answers that instance. The
/// instance is internal: source has no free-standing `instance` expression
/// ([EFFECTS-INSTANCE]). Without `as`, the handler answers `E` itself.
/// `instance E`, the type of a capability parameter: `Capability<E>`, whose
/// identity the checker leaves open so any `handle E as cap` may pass one.
pub(crate) fn capability_type(effect: TypeExpr) -> TypeExpr {
    let mut capability = TypeExpr::named("Capability");
    capability.generic_params = vec![effect];
    capability
}

pub(crate) fn capability_region(
    capability: Option<String>,
    effect: String,
    position: Option<Position>,
    handler: impl FnOnce(String) -> Expr,
) -> Expr {
    let Some(capability) = capability else {
        return handler(effect);
    };
    Expr::Block {
        statements: vec![Stmt::Let {
            name: capability.clone(),
            mutable: false,
            ty: None,
            value: Expr::Instance { effect, position },
            doc: None,
            position,
        }],
        value: Some(Box::new(handler(capability))),
        position,
    }
}
