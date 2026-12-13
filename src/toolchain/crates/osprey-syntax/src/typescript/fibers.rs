//! `spawn`, `awaitFiber`, `yieldFiber`, `send` and `recv` are the existing
//! fiber expressions, not promises, and `unwrapOr(result, fallback)` is
//! Default `result ?: fallback`. Implements [FLAVOR-TS-INTEROP].
use super::context::{Lowerer, Result};
use osprey_ast::Expr;
use oxc_ast::ast::{ArrowFunctionBody, CallExpression, Expression, ObjectPropertyKind};

const SPAWN: &str =
    "`spawn` takes a function of no parameters and an optional `{ deadline }` or `{ daemon }`";
const HTTP_LISTEN: &str =
    "`httpListen` takes `(server, handler)` and an optional `{ deadline }` option object";
const UNWRAP_OR: &str = "`unwrapOr(result, fallback)` takes a result and its fallback";

impl Lowerer<'_> {
    /// A fiber intrinsic, or `None` for an ordinary call. A local of the same
    /// name is an ordinary value.
    pub(super) fn fiber_intrinsic(&mut self, call: &CallExpression<'_>) -> Result<Option<Expr>> {
        let Expression::Identifier(callee) = &call.callee else {
            return Ok(None);
        };
        let name = callee.name.as_str();
        if self.bound_in_function(name) {
            return Ok(None);
        }
        let lowered = match name {
            "spawn" => self.spawn(call)?,
            "httpListen" if call.arguments.len() == 3 => self.timed_http_listen(call)?,
            "unwrapOr" => match self.arguments(&call.arguments)?.as_slice() {
                [result, fallback] => {
                    crate::desugar::result_default(result.clone(), fallback.clone())
                }
                _ => return Err(self.error(call.span, UNWRAP_OR)),
            },
            "awaitFiber" | "yieldFiber" | "send" | "recv" => {
                let arguments = self.arguments(&call.arguments)?;
                match (name, arguments.as_slice()) {
                    ("awaitFiber", [fiber]) => Expr::Await(Box::new(fiber.clone())),
                    ("yieldFiber", []) => Expr::Yield(None),
                    ("yieldFiber", [value]) => Expr::Yield(Some(Box::new(value.clone()))),
                    ("recv", [channel]) => Expr::Recv(Box::new(channel.clone())),
                    ("send", [channel, value]) => Expr::Send {
                        channel: Box::new(channel.clone()),
                        value: Box::new(value.clone()),
                    },
                    _ => {
                        return Err(self.error(
                            call.span,
                            format!("`{name}` was given the wrong arguments. Pass the arguments its fiber expression takes."),
                        ));
                    }
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(lowered))
    }

    /// `spawn(() => work(x))` spawns `work(x)`; `spawn(work)` spawns `work()`;
    /// `{ deadline: ms }` budgets it and `{ daemon: token }` starts a daemon worker.
    fn spawn(&mut self, call: &CallExpression<'_>) -> Result<Expr> {
        let [argument, options @ ..] = call.arguments.as_slice() else {
            return Err(self.error(call.span, SPAWN));
        };
        let work = self.spawn_work(argument.as_expression(), call)?;
        match options {
            [] => Ok(Expr::Spawn {
                body: Box::new(work),
                deadline: None,
            }),
            [options] => self.spawn_option(options.as_expression(), work, call),
            _ => Err(self.error(call.span, SPAWN)),
        }
    }

    fn spawn_work(
        &mut self,
        argument: Option<&Expression<'_>>,
        call: &CallExpression<'_>,
    ) -> Result<Expr> {
        let Some(Expression::ArrowFunctionExpression(arrow)) = argument else {
            return match argument {
                Some(work) => Ok(apply_lambda(self.expr(work)?)),
                None => Err(self.error(call.span, SPAWN)),
            };
        };
        let body = match &arrow.body {
            ArrowFunctionBody::FunctionBody(_) => None,
            other => other.as_expression(),
        };
        match (arrow.params.items.is_empty() && !arrow.r#async, body) {
            (true, Some(body)) => self.expr(body),
            (true, None) => Ok(apply_lambda(self.arrow(arrow)?)),
            (false, _) => Err(self.error(call.span, SPAWN)),
        }
    }

    /// `httpListen(server, handle, { deadline: ms })` lowers to the canonical
    /// `httpListen(server, handle, deadline: ms)` call ([ERR-FIBER-SERVER-DEADLINE]).
    fn timed_http_listen(&mut self, call: &CallExpression<'_>) -> Result<Expr> {
        let [server, handler, options] = call.arguments.as_slice() else {
            return Err(self.error(call.span, HTTP_LISTEN));
        };
        let (Some(server_e), Some(handler_e)) = (server.as_expression(), handler.as_expression())
        else {
            return Err(self.error(call.span, HTTP_LISTEN));
        };
        let server_v = self.expr(server_e)?;
        let handler_v = self.expr(handler_e)?;
        if let Some(Expression::ObjectExpression(object)) = options.as_expression()
            && let [ObjectPropertyKind::ObjectProperty(property)] = object.properties.as_slice()
            && self.property_name(property)? == "deadline"
        {
            let value = self.expr(&property.value)?;
            return Ok(Expr::Call {
                function: Box::new(Expr::Identifier(String::from("httpListen"))),
                arguments: vec![server_v, handler_v],
                named_arguments: vec![osprey_ast::NamedArgument {
                    name: String::from("deadline"),
                    value,
                }],
            });
        }
        Err(self.error(call.span, HTTP_LISTEN))
    }

    fn spawn_option(
        &mut self,
        options: Option<&Expression<'_>>,
        work: Expr,
        call: &CallExpression<'_>,
    ) -> Result<Expr> {
        if let Some(Expression::ObjectExpression(object)) = options
            && let [ObjectPropertyKind::ObjectProperty(property)] = object.properties.as_slice()
        {
            let value = self.expr(&property.value)?;
            match self.property_name(property)?.as_str() {
                "deadline" => {
                    return Ok(Expr::Spawn {
                        body: Box::new(work),
                        deadline: Some(Box::new(value)),
                    })
                }
                "daemon" => return Ok(crate::desugar::spawn_daemon(value, work, None)),
                _ => {}
            }
        }
        Err(self.error(call.span, SPAWN))
    }
}

fn apply_lambda(work: Expr) -> Expr {
    Expr::Call {
        function: Box::new(work),
        arguments: Vec::new(),
        named_arguments: Vec::new(),
    }
}
