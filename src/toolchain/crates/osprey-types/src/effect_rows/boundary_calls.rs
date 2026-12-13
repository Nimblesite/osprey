//! Call and argument identity shared by the boundary passes.
use crate::effect_rows::{
    walk_children, Analyzer, CallableEnv, Expr, ExprArgs, NamedArgument, Position,
};

pub(super) struct CallSite<'a> {
    pub(super) callee: &'a Expr,
    pub(super) arguments: ExprArgs<'a>,
    pub(super) named: &'a [NamedArgument],
    pub(super) position: Option<Position>,
    pub(super) scope: &'a [String],
    pub(super) env: &'a CallableEnv,
}

/// `expression` read as a call, a pipe being one.
pub(super) fn call_site<'a>(
    expression: &'a Expr,
    scope: &'a [String],
    env: &'a CallableEnv,
) -> Option<CallSite<'a>> {
    let (callee, arguments, named) = call_parts(expression)?;
    let position = crate::capability_escape::first_position(expression);
    Some(CallSite {
        callee,
        arguments,
        named,
        position,
        scope,
        env,
    })
}

pub(super) fn call_parts(expression: &Expr) -> Option<(&Expr, ExprArgs<'_>, &[NamedArgument])> {
    Some(match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => (
            function.as_ref(),
            ExprArgs::new(arguments),
            named_arguments.as_slice(),
        ),
        Expr::Pipe { left, right } => Analyzer::piped(left, right, |callee, arguments, named| {
            (callee, arguments, named)
        }),
        _ => return None,
    })
}

/// The right-hand call of a pipe is syntax for the same invocation, never
/// a second call with the receiver missing.
pub(in crate::effect_rows) fn walk_boundary_children(
    expression: &Expr,
    mut visit: impl FnMut(&Expr),
) {
    if let Expr::Pipe { left, right } = expression {
        visit(left);
        Analyzer::piped(left, right, |callee, arguments, named| {
            visit(callee);
            for argument in arguments.iter().skip(1) {
                visit(argument);
            }
            for argument in named {
                visit(&argument.value);
            }
        });
    } else {
        walk_children(expression, visit);
    }
}

#[cfg(test)]
#[test]
fn pipe_keeps_the_original_receiver_and_visits_one_invocation() -> Result<(), &'static str> {
    let expression = Expr::Pipe {
        left: Box::new(Expr::Integer(1)),
        right: Box::new(Expr::Call {
            function: Box::new(Expr::Identifier("helper".to_owned())),
            arguments: vec![Expr::Integer(2)],
            named_arguments: vec![NamedArgument {
                name: "third".to_owned(),
                value: Expr::Integer(3),
            }],
        }),
    };
    let Expr::Pipe { left, right } = &expression else {
        return Err("fixture must be a pipe");
    };
    let (callee, arguments, named) = call_parts(&expression).ok_or("a pipe is a call")?;
    assert!(std::ptr::eq(
        arguments.first().ok_or("receiver")?,
        left.as_ref()
    ));
    assert_eq!(arguments.get(1), Some(&Expr::Integer(2)));
    assert_eq!(
        named.first().map(|argument| &argument.value),
        Some(&Expr::Integer(3))
    );
    let mut sites = Vec::new();
    walk_boundary_children(&expression, |expression| {
        sites.push(std::ptr::from_ref(expression));
    });
    assert_eq!(sites.len(), 4);
    assert_eq!(
        sites.first().copied(),
        Some(std::ptr::from_ref(left.as_ref()))
    );
    assert_eq!(sites.get(1).copied(), Some(std::ptr::from_ref(callee)));
    assert!(!sites.contains(&std::ptr::from_ref(right.as_ref())));
    Ok(())
}
