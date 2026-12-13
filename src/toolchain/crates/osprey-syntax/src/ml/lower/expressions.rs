//! ML expressions lowering.
use super::lower_pattern;
use super::{
    curry_position, flat_params, in_scope, is_bound, lower_interpolation, lower_items,
    lower_lambda, params_scope, positional_construction, render_type, scope_of, type_expr, unquote,
    Expr, FieldAssignment, HandlerArm, MapEntry, MatchArm, MlArm, MlClauses, MlExpr, MlField,
    MlHandleArm, MlItem, MlParam, MlPattern, MlType, Position, SymbolPath, TypeExpr,
};
use crate::ml::cst::{MlBinder, MlSelectArm, MlSelectOperation};
use osprey_ast::SelectOperation;

/// Lower one CST expression to a canonical [`Expr`].
pub(in crate::ml) fn lower_expr(expr: MlExpr) -> Expr {
    osprey_ast::with_stack(|| match expr {
        MlExpr::Int(n) => Expr::Integer(n),
        MlExpr::Float(f) => Expr::Float(f),
        MlExpr::Bool(b) => Expr::Bool(b),
        MlExpr::Str { raw, pos } => lower_string(&raw, Some(pos)),
        MlExpr::Ident(name) => Expr::Identifier(name),
        MlExpr::Path(path) => Expr::Path(SymbolPath {
            segments: path.segments,
        }),
        MlExpr::Paren(inner) => lower_expr(*inner),
        MlExpr::TypeApply { func, args, pos } => Expr::TypeApply {
            function: Box::new(lower_expr(*func)),
            type_args: args.iter().filter_map(type_expr).collect(),
            position: Some(pos),
        },
        // `-literal` folds to the literal so both flavors agree that `-1` is an
        // `int`, not a fallible `Result` ([ARITH-NEG-LITERAL], [FLAVOR-IR-EQUIV]).
        MlExpr::Unary { op, operand } if op == "-" => Expr::negated(lower_expr(*operand)),
        MlExpr::Unary { op, operand } => Expr::Unary {
            op,
            operand: Box::new(lower_expr(*operand)),
        },
        MlExpr::Binary {
            op,
            left,
            right,
            pos,
        } => lower_binary(&op, *left, *right, pos),
        MlExpr::App { func, arg } => lower_application(*func, *arg),
        // `func (a, b, …)` — the uncurried saturated call lowers to one flat
        // multi-argument `Call`, byte-identical to the Default `func(a, b, …)`
        // ([FLAVOR-ML-CALL]).
        MlExpr::AppMulti { func, args } => lower_multi_application(*func, args),
        MlExpr::NamedArg { value, .. } => lower_expr(*value),
        MlExpr::UnitApp { func } => call(lower_expr(*func), Vec::new()),
        MlExpr::List(items, pos) => {
            Expr::List(items.into_iter().map(lower_expr).collect(), Some(pos))
        }
        MlExpr::Map(entries) => Expr::Map(entries.into_iter().map(lower_map_entry).collect()),
        MlExpr::Index { target, index } => Expr::Index {
            target: Box::new(lower_expr(*target)),
            index: Box::new(lower_expr(*index)),
        },
        MlExpr::Field { target, name } => Expr::FieldAccess {
            target: Box::new(lower_expr(*target)),
            field: name,
        },
        // An empty/unit head stays a single zero-parameter lambda.
        // `\(x, y) => body` (uncurried) is one flat multi-parameter lambda;
        // `\x y => body` (curried) nests one-parameter lambdas ([FLAVOR-ML-CURRY]).
        MlExpr::Lambda {
            params,
            uncurried,
            body,
            pos,
        } => lower_lambda_node(params, uncurried, *body, pos),
        MlExpr::If {
            condition,
            then,
            otherwise,
            pos,
        } => lower_if(*condition, *then, *otherwise, pos),
        MlExpr::Match { scrutinee, arms } => Expr::Match {
            value: Box::new(lower_expr(*scrutinee)),
            arms: arms.into_iter().map(lower_arm).collect(),
        },
        MlExpr::Object(fields) => Expr::Object(fields.into_iter().map(lower_field).collect()),
        MlExpr::Record {
            name,
            type_args,
            fields,
        } => lower_record(name, &type_args, fields),
        MlExpr::Block { items, value, pos } => lower_block(items, value, pos),
        MlExpr::Perform {
            effect,
            operation,
            args,
            pos,
        } => lower_perform(effect, operation, args, pos),
        MlExpr::HandlerValue {
            stage,
            effect,
            arms,
            clauses,
            pos,
        } => lower_handler(stage, effect, arms, clauses, None, pos),
        scope @ (MlExpr::Handle { .. }
        | MlExpr::Spawn { .. }
        | MlExpr::Try { .. }
        | MlExpr::Mask { .. }) => lower_scope_form(scope),
        MlExpr::Resume(value) => Expr::Resume(value.map(|e| Box::new(lower_expr(*e)))),
        MlExpr::Await(inner) => Expr::Await(Box::new(lower_expr(*inner))),
        MlExpr::Yield(value) => Expr::Yield(value.map(|e| Box::new(lower_expr(*e)))),
        MlExpr::Send { channel, value } => Expr::Send {
            channel: Box::new(lower_expr(*channel)),
            value: Box::new(lower_expr(*value)),
        },
        MlExpr::Recv(inner) => Expr::Recv(Box::new(lower_expr(*inner))),
        MlExpr::Select(arms) => lower_select(arms),
    })
}

/// Parallel operations and arms, as the shared AST holds them [CONCURRENCY-SELECT].
fn lower_select(arms: Vec<MlSelectArm>) -> Expr {
    let (operations, arms) = arms
        .into_iter()
        .map(|arm| {
            let operation = match arm.operation {
                MlSelectOperation::Recv(channel) => {
                    SelectOperation::Recv(Box::new(lower_expr(channel)))
                }
                MlSelectOperation::Send(channel, value) => SelectOperation::Send {
                    channel: Box::new(lower_expr(channel)),
                    value: Box::new(lower_expr(value)),
                },
                MlSelectOperation::Timeout(milliseconds) => {
                    SelectOperation::Timeout(Box::new(lower_expr(milliseconds)))
                }
                MlSelectOperation::Default => SelectOperation::Default,
            };
            let pos = arm.pos;
            let pattern = arm.binding.map_or(MlPattern::Wildcard, |name| {
                MlPattern::Bind(MlBinder {
                    name,
                    pos: Some(pos),
                })
            });
            let arm = lower_arm(MlArm {
                pattern,
                body: arm.body,
                pos,
            });
            (operation, arm)
        })
        .unzip();
    Expr::Select { operations, arms }
}

/// `mask E` + body and `instance E`. Implements [EFFECTS-MASK] and
/// [EFFECTS-INSTANCE].
fn lower_scope_form(expr: MlExpr) -> Expr {
    match expr {
        MlExpr::Spawn {
            body,
            deadline,
            daemon: Some(token),
        } => {
            debug_assert!(deadline.is_none());
            crate::desugar::spawn_daemon(lower_expr(*token), lower_expr(*body), None)
        }
        MlExpr::Spawn {
            body,
            deadline,
            daemon: None,
        } => Expr::Spawn {
            body: Box::new(lower_expr(*body)),
            deadline: deadline.map(|budget| Box::new(lower_expr(*budget))),
        },
        MlExpr::Try { body, cleanup, pos } => crate::desugar::arithmetic_try(
            lower_expr(*body),
            cleanup.map(|(expr, cleanup_pos)| {
                crate::desugar::positioned(
                    crate::desugar::normalize_block(lower_expr(*expr)),
                    Some(cleanup_pos),
                )
            }),
            pos,
        ),
        MlExpr::Handle {
            stage,
            effect,
            capability,
            arms,
            clauses,
            body,
            pos,
        } => crate::desugar::capability_region(capability, effect, Some(pos), |effect| {
            lower_handler(stage, effect, arms, clauses, Some(*body), pos)
        }),
        MlExpr::Mask { effect, body, pos } => Expr::Mask {
            effect,
            body: Box::new(lower_expr(*body)),
            position: Some(pos),
        },
        other => lower_expr(other),
    }
}

pub(in crate::ml) fn lower_handler(
    stage: osprey_ast::Stage,
    effect: String,
    arms: Vec<MlHandleArm>,
    clauses: MlClauses,
    body: Option<MlExpr>,
    pos: Position,
) -> Expr {
    let arms = arms.into_iter().map(lower_handle_arm).collect();
    let lower_clause = |clause: Box<MlExpr>| Box::new(lower_expr(*clause));
    let clauses = osprey_ast::Clauses {
        return_clause: clauses.return_clause.map(lower_clause),
        finally: clauses.finally.map(|clause| {
            Box::new(crate::desugar::positioned(
                lower_expr(*clause),
                clauses.finally_pos,
            ))
        }),
    };
    match body {
        Some(body) => Expr::Handler {
            stage,
            effect,
            arms,
            return_clause: clauses.return_clause,
            finally: clauses.finally,
            body: Box::new(lower_expr(body)),
            position: Some(pos),
        },
        None => osprey_ast::handler_value(stage, effect, arms, clauses, Some(pos)),
    }
}

pub(in crate::ml) fn lower_multi_application(func: MlExpr, args: Vec<MlExpr>) -> Expr {
    positional_construction(&func, &args).unwrap_or_else(|| call_with_named(lower_expr(func), args))
}

fn call_with_named(function: Expr, args: Vec<MlExpr>) -> Expr {
    let mut arguments = Vec::new();
    let mut named_arguments = Vec::new();
    for arg in args {
        match arg {
            MlExpr::NamedArg { name, value } => named_arguments.push(osprey_ast::NamedArgument {
                name,
                value: lower_expr(*value),
            }),
            other => arguments.push(lower_expr(other)),
        }
    }
    Expr::Call {
        function: Box::new(function),
        arguments,
        named_arguments,
    }
}

/// Uppercase heads construct a type; lowercase heads update a bound record.
/// This mirrors the Default flavor's distinct `TypeConstructor`/`Update` nodes.
pub(in crate::ml) fn lower_record(
    name: String,
    type_args: &[MlType],
    fields: Vec<MlField>,
) -> Expr {
    // Explicit type arguments follow the same path as Default construction
    // ([FLAVOR-ML-GENERICS]).
    osprey_ast::record_expression(
        name,
        type_args.iter().map(written_type).collect(),
        fields.into_iter().map(lower_field).collect(),
    )
}

/// One written type argument, rendered when it has no AST type of its own.
fn written_type(arg: &MlType) -> TypeExpr {
    type_expr(arg).unwrap_or_else(|| TypeExpr::named(render_type(arg)))
}

pub(in crate::ml) fn lower_lambda_node(
    params: Vec<MlParam>,
    uncurried: bool,
    body: MlExpr,
    pos: Position,
) -> Expr {
    let owner = if uncurried || params.iter().all(|p| matches!(p, MlParam::Unit)) {
        pos
    } else {
        curry_position(pos, params.len().saturating_sub(1))
    };
    let body = crate::ml::binding_ranges::with_owner(owner, || {
        in_scope(params_scope(&params), move || lower_function_body(body))
    });
    if !uncurried {
        return lower_lambda(params, body, pos);
    }
    Expr::Lambda {
        parameters: flat_params(params, pos),
        return_type: None,
        body: Box::new(body),
        position: Some(pos),
    }
}

/// Lower one `op param* => body` handle arm to the canonical [`HandlerArm`] —
/// byte-identical to the Default handler arm ([FLAVOR-ML-EFFECT]).
pub(in crate::ml) fn lower_handle_arm(arm: MlHandleArm) -> HandlerArm {
    HandlerArm {
        operation: arm.operation,
        params: arm
            .params
            .into_iter()
            .map(|binder| crate::ml::binding_ranges::handler(binder, arm.pos))
            .collect(),
        body: crate::ml::binding_ranges::with_owner(arm.pos, || lower_expr(arm.body)),
        position: Some(arm.pos),
    }
}

/// `|>` desugars to a call (the pipe is invisible downstream); every other
/// operator is a canonical [`Expr::Binary`].
pub(in crate::ml) fn lower_binary(op: &str, left: MlExpr, right: MlExpr, pos: Position) -> Expr {
    let left = lower_expr(left);
    let right = lower_expr(right);
    if op == "|>" {
        return pipe_into(left, right);
    }
    if op == crate::ml::parser::ELVIS_OP {
        return result_default(left, right);
    }
    Expr::Binary {
        position: Some(pos),
        op: op.to_owned(),
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// A function's return-only layout body retains its own executable source line.
/// Value bindings keep the canonical expression shape. [DEBUGGER-SOURCE-MAP]
pub(in crate::ml) fn lower_function_body(body: MlExpr) -> Expr {
    let position = match &body {
        MlExpr::Block { pos, .. } => *pos,
        _ => None,
    };
    match (lower_expr(body), position) {
        (body @ (Expr::Block { .. } | Expr::Handler { .. }), _) | (body, None) => body,
        (body, position) => Expr::Block {
            statements: Vec::new(),
            value: Some(Box::new(body)),
            position,
        },
    }
}

/// A block lowers to the flavor-neutral block shape ([`crate::desugar::block`]).
pub(in crate::ml) fn lower_block(
    items: Vec<MlItem>,
    value: Option<Box<MlExpr>>,
    position: Option<Position>,
) -> Expr {
    let (statements, value) = in_scope(scope_of(&items), move || {
        (lower_items(items), value.map(|v| Box::new(lower_expr(*v))))
    });
    crate::desugar::block(statements, value, position)
}

/// `e ?: d` — the explicit Result default ([PATTERN-RESULT-DEFAULT]). Both
/// flavors emit the same exhaustive Success/Error match.
pub(in crate::ml) fn result_default(scrutinee: Expr, fallback: Expr) -> Expr {
    crate::desugar::result_default(scrutinee, fallback)
}

fn lower_perform(effect: String, operation: String, args: Vec<MlExpr>, pos: Position) -> Expr {
    Expr::Perform {
        effect,
        operation,
        arguments: args.into_iter().map(lower_expr).collect(),
        named_arguments: Vec::new(),
        position: Some(pos),
    }
}

/// Implements [FLAVOR-ML-IF]: the same Boolean match Default's `if` lowers to.
fn lower_if(condition: MlExpr, then: MlExpr, otherwise: MlExpr, pos: Position) -> Expr {
    crate::desugar::bool_match(
        crate::desugar::positioned(lower_expr(condition), Some(pos)),
        lower_expr(then),
        lower_expr(otherwise),
    )
}

pub(in crate::ml) fn lower_arm(arm: MlArm) -> MatchArm {
    MatchArm {
        pattern: lower_pattern(arm.pattern),
        body: crate::desugar::positioned(lower_expr(arm.body), Some(arm.pos)),
    }
}

pub(in crate::ml) fn lower_field(field: MlField) -> FieldAssignment {
    FieldAssignment {
        name: field.name,
        value: lower_expr(field.value),
    }
}

/// Lower one `key => value` map entry to a canonical [`MapEntry`] — byte-identical
/// to the Default `{ key: value }` entry ([FLAVOR-ML-MAP]).
pub(in crate::ml) fn lower_map_entry((key, value): (MlExpr, MlExpr)) -> MapEntry {
    MapEntry {
        key: lower_expr(key),
        value: lower_expr(value),
    }
}

/// `x |> f a` → `f x a`: prepend the piped value as the first argument of the
/// right-hand call, or wrap a bare callee in a one-argument call.
/// Implements [BUILTIN-ITER-PIPE].
pub(in crate::ml) fn pipe_into(left: Expr, right: Expr) -> Expr {
    match right {
        Expr::Call {
            function,
            mut arguments,
            named_arguments,
        } => {
            arguments.insert(0, left);
            Expr::Call {
                function,
                arguments,
                named_arguments,
            }
        }
        callee => call(callee, vec![left]),
    }
}

/// Build a single positional [`Expr::Call`] node.
pub(in crate::ml) fn call(function: Expr, arguments: Vec<Expr>) -> Expr {
    Expr::call(function, arguments)
}

/// Lower a whitespace-application spine ([FLAVOR-ML-CURRY]). The spine
/// `((head a) b) c` is collected into `(head, [a, b, c])`, then:
/// - if `head` is a user binding (or a non-identifier callee like a closure
///   value), the spine stays CURRIED — nested one-argument calls
///   `Call(Call(Call(head,[a]),[b]),[c])` — so partial application works and the
///   form is byte-identical to the Default explicit-curry `head(a)(b)(c)`;
/// - otherwise `head` is a multi-argument builtin or `extern` that cannot be
///   partially applied, so the SATURATED spine folds to ONE flat call
///   `Call(head, [a, b, c])` — the saturated-call optimisation the spec assigns
///   to the backend, applied here while the surface spine is still visible.
pub(in crate::ml) fn lower_application(func: MlExpr, arg: MlExpr) -> Expr {
    let mut args = vec![arg];
    let mut head = func;
    while let MlExpr::App { func, arg } = head {
        args.push(*arg);
        head = *func;
    }
    args.reverse();
    if let Some(built) = positional_construction(&head, &args) {
        return built;
    }
    let curried = match &head {
        MlExpr::Ident(name) => is_bound(name),
        // Qualified and higher-order callables preserve ML's curry-by-default
        // spine; `(a, b)` explicitly selects a flat interop call.
        _ => true,
    };
    if curried {
        args.into_iter()
            .fold(lower_expr(head), |acc, a| call(acc, vec![lower_expr(a)]))
    } else {
        call_with_named(lower_expr(head), args)
    }
}

/// Lower a raw string token to a plain or interpolated string expression,
/// reusing the Default frontend's escape/`${…}` handling with an ML fragment
/// parser ([FLAVOR-FRONTEND]).
pub(in crate::ml) fn lower_string(raw: &str, pos: Option<Position>) -> Expr {
    crate::ml::binding_ranges::literal(pos);
    if raw.contains("${") {
        Expr::InterpolatedStr(lower_interpolation(
            &format!("\"{raw}\""),
            pos,
            crate::Flavor::Ml,
            parse_fragment,
        ))
    } else {
        Expr::Str(unquote(raw))
    }
}

/// Parse a `${…}` fragment as an ML expression (`${toString id}` is ML
/// application), threading the flavor through interpolation re-entry.
pub(in crate::ml) fn parse_fragment(frag: &str) -> Expr {
    let (items, _) = crate::ml::parser::parse(&format!(
        "{}{frag}\n",
        crate::strings::fragment_binding(crate::Flavor::Ml)
    ));
    match items.into_iter().next() {
        Some(MlItem::Binding { body, .. }) => {
            crate::ml::binding_ranges::isolated(|| lower_expr(body))
        }
        _ => Expr::Identifier(frag.trim().to_owned()),
    }
}
