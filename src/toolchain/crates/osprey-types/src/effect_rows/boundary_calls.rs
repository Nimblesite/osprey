//! Call and argument identity shared by the boundary passes.
use crate::effect_rows::{CallableEnv, Expr, ExprArgs, NamedArgument, Position};

pub(super) struct CallSite<'a> {
    pub(super) callee: &'a Expr,
    pub(super) arguments: ExprArgs<'a>,
    pub(super) named: &'a [NamedArgument],
    pub(super) position: Option<Position>,
    pub(super) scope: &'a [String],
    pub(super) env: &'a CallableEnv,
}

/// `expression` read as a call.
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
    match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => Some((
            function.as_ref(),
            ExprArgs::new(arguments),
            named_arguments.as_slice(),
        )),
        _ => None,
    }
}
