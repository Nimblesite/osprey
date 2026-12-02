//! `while`, `do`-`while` and C-style `for` ([FLAVOR-DART-IMPERATIVE]). A loop
//! becomes a file-level tail-recursive function whose parameters are the
//! locals the loop reads or assigns; each iteration runs the body as a joined
//! region, then the updates, then calls itself with the locals' new values.
//! The call evaluates to the loop's outcome record: the assigned locals and,
//! when the body can `return`, what it returned.
use super::ast::{DartExpr, DartLoop, DartStmt};
use super::imperative::{assigned_name, field, let_stmt, Flow, Shape};
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use osprey_ast::{Expr, MatchArm, Parameter, Pattern, Position, Stmt};
use std::collections::BTreeSet;

const STEP: &str = "$step";

impl Lowerer<'_> {
    /// `lp` as a call to its hoisted function, with the loop's outcome shape.
    pub(super) fn lower_loop(&mut self, lp: &DartLoop, prefix: &mut Vec<Stmt>) -> (Shape, Expr) {
        for init in &lp.init {
            if self.lower_one_stmt(init, false, &[], prefix).is_some() {
                let _ = self.unlowered("a `for` initializer that ends its block", lp.pos);
            }
        }
        let mut body = self.branch_shape(&[&lp.body]);
        let updated = lp.updates.iter().filter_map(assigned_name);
        for name in updated.filter(|name| self.bindings.contains_key(name)) {
            if !body.carried.contains(&name) {
                body.carried.push(name);
            }
        }
        let result = Shape {
            carried: body.carried.clone(),
            flow: body.ret,
            ret: body.ret,
        };
        let name = self.next_loop_name();
        let mut function = self.loop_function_body(lp, &body, &result, &name);
        let params = self.loop_params(&function, &result, &name);
        fill_recursion(&mut function, &name, &params);
        self.hoist_loop(&name, &params, function, lp.pos);
        (result, recursion(&name, &params))
    }

    fn next_loop_name(&mut self) -> String {
        self.synth_seq = self.synth_seq.saturating_add(1);
        format!(
            "_{}",
            osprey_ast::generated_name(
                "dartLoop",
                usize::try_from(self.synth_seq).unwrap_or_default()
            )
        )
    }

    /// One iteration: test, body, updates, the recursive call.
    fn loop_function_body(
        &mut self,
        lp: &DartLoop,
        body: &Shape,
        result: &Shape,
        name: &str,
    ) -> Expr {
        let finished = self.outcome(result, Flow::Normal.code(), None);
        let condition = lp.condition.as_ref().map(|c| self.lower_expr(c));
        let next = self.loop_next(lp, condition.clone(), finished.clone(), name);
        let step = self.loop_step(lp, body, result, next);
        match (condition, lp.test_after) {
            (Some(condition), false) => crate::desugar::bool_match(condition, step, finished),
            _ => step,
        }
    }

    /// The body as a region, then what its exit asks for.
    fn loop_step(&mut self, lp: &DartLoop, body: &Shape, result: &Shape, next: Expr) -> Expr {
        let region = self.lower_region(&lp.body, body, lp.pos);
        let mut statements = vec![let_stmt(STEP, region)];
        statements.extend(body.carried.iter().map(|n| let_stmt(n, field(STEP, n))));
        let value = if body.flow {
            let returned = result.ret.then(|| field(STEP, "$ret"));
            let left = self.outcome(result, Flow::Return.code(), returned);
            let broken = self.outcome(result, Flow::Normal.code(), None);
            flow_match(field(STEP, "$flow"), broken, left, next)
        } else {
            next
        };
        finish_block(statements, Some(value), lp.pos)
    }

    /// The updates, then the next iteration (tested first for `do`-`while`).
    fn loop_next(
        &mut self,
        lp: &DartLoop,
        condition: Option<Expr>,
        finished: Expr,
        name: &str,
    ) -> Expr {
        let saved = self.bindings.clone();
        let mut statements = Vec::new();
        for update in &lp.updates {
            let stmt = update_stmt(update, lp.pos);
            if self
                .lower_one_stmt(&stmt, false, &[], &mut statements)
                .is_some()
            {
                let _ = self.unlowered("a `for` update that ends its block", lp.pos);
            }
        }
        self.bindings = saved;
        let again = Expr::Call {
            function: Box::new(Expr::Identifier(name.to_owned())),
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        };
        let value = match (condition, lp.test_after) {
            (Some(condition), true) => crate::desugar::bool_match(condition, again, finished),
            _ => again,
        };
        finish_block(statements, Some(value), lp.pos)
    }

    /// The loop's parameters: its carried locals, then every other in-scope
    /// local (or `this`) the iteration reads.
    fn loop_params(&self, function: &Expr, result: &Shape, name: &str) -> Vec<String> {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(function, &mut free);
        let mut params = result.carried.clone();
        params.extend(free.into_iter().filter(|ident| {
            ident != name
                && !result.carried.contains(ident)
                && (self.bindings.contains_key(ident) || ident == "this")
        }));
        params
    }

    fn hoist_loop(&mut self, name: &str, params: &[String], body: Expr, pos: Position) {
        self.hoisted.push(Stmt::Function {
            name: name.to_owned(),
            type_params: Vec::new(),
            parameters: params
                .iter()
                .map(|param| Parameter {
                    name: param.clone(),
                    ty: None,
                    inline_constraint: false,
                })
                .collect(),
            return_type: None,
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(pos),
        });
    }
}

/// `i++` or `i += 2` as the statement that assigns `i`; any other update as
/// an expression statement.
fn update_stmt(update: &DartExpr, pos: Position) -> DartStmt {
    match update {
        DartExpr::Assign {
            target, op, value, ..
        } if matches!(target.as_ref(), DartExpr::Ident(_)) => DartStmt::Assign {
            name: assigned_name(update).unwrap_or_default(),
            op: op.clone(),
            value: value.as_ref().clone(),
            pos,
        },
        other => DartStmt::Expr(other.clone(), pos),
    }
}

/// `break` leaves with `broken`, `return` with `left`; anything else iterates.
fn flow_match(flow: Expr, broken: Expr, left: Expr, next: Expr) -> Expr {
    let arm = |code: Flow, body: Expr| MatchArm {
        pattern: Pattern::Literal(Box::new(code.code())),
        body,
    };
    Expr::Match {
        value: Box::new(flow),
        arms: vec![
            arm(Flow::Break, broken),
            arm(Flow::Return, left),
            MatchArm {
                pattern: Pattern::Wildcard,
                body: next,
            },
        ],
    }
}

fn recursion(name: &str, params: &[String]) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier(name.to_owned())),
        arguments: params.iter().map(|p| Expr::Identifier(p.clone())).collect(),
        named_arguments: Vec::new(),
    }
}

/// Gives each argument-less recursive call to `name` the loop's parameters.
fn fill_recursion(expr: &mut Expr, name: &str, params: &[String]) {
    if let Expr::Call {
        function,
        arguments,
        ..
    } = expr
    {
        if matches!(function.as_ref(), Expr::Identifier(f) if f == name) && arguments.is_empty() {
            *arguments = params.iter().map(|p| Expr::Identifier(p.clone())).collect();
            return;
        }
    }
    osprey_ast::mutate::children_mut(expr, &mut |child| fill_recursion(child, name, params));
}
