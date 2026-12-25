//! `while`, `do`-`while` and C-style `for` ([FLAVOR-DART-IMPERATIVE]). A loop
//! becomes a file-level tail-recursive function whose parameters are the
//! locals the loop reads or assigns; each iteration runs the body as a joined
//! region, then the updates, then calls itself with the locals' new values.
//! The call evaluates to the loop's outcome record: the assigned locals and,
//! when the body can `return`, what it returned.
use super::ast::{DartArg, DartExpr, DartForIn, DartLoop, DartStmt, DartType, DartVar};
use super::imperative::{assigned_name, field, let_stmt, Flow, Shape};
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use osprey_ast::{Expr, MatchArm, Parameter, Pattern, Position, Stmt};
use std::collections::BTreeSet;

const STEP: &str = "$step";

/// The list a `for`-`in` walks and its index; `#` keeps them out of Dart's
/// namespace.
const EACH_LIST: &str = "__dart#each_list";
const EACH_INDEX: &str = "__dart#each_index";
/// Generated sites per loop.
const EACH_SLOTS: u32 = 8;

impl Lowerer<'_> {
    /// `lp` as a call to its hoisted function, with the loop's outcome shape.
    /// Its initializers bind in a block around the call, so they neither
    /// outlive the loop nor shadow an enclosing loop's locals of the same
    /// name, as Dart scopes them.
    pub(super) fn lower_loop(&mut self, lp: &DartLoop) -> (Shape, Expr) {
        let saved = self.bindings.clone();
        let mut init = Vec::new();
        for stmt in &lp.init {
            if self.lower_one_stmt(stmt, false, &[], &mut init).is_some() {
                drop(self.unlowered("a `for` initializer that ends its block", lp.pos));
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
            carried_nullable: body.carried_nullable.clone(),
            flow: body.ret,
            ret: body.ret,
            ..Shape::default()
        };
        let name = self.next_hoisted_name("dartLoop");
        self.loops = self.loops.saturating_add(1);
        let mut function = self.loop_function_body(lp, &body, &result, &name);
        self.loops = self.loops.saturating_sub(1);
        let params = self.hoisted_params(&function, &result, &name);
        fill_recursion(&mut function, &name, &params);
        self.hoist(&name, &params, function, lp.pos);
        self.bindings = saved;
        let outer = Shape {
            carried: result
                .carried
                .iter()
                .filter(|local| !declares(&lp.init, local))
                .cloned()
                .collect(),
            ..result
        };
        let call = finish_block(init, Some(recursion(&name, &params)), lp.pos);
        (outer, call)
    }

    /// `for (T x in items) body` as the C-style loop that walks `items` by
    /// index: `items` evaluates once, and `x` binds each element in turn.
    /// Each generated node has its own source site, since inference keys
    /// binding types by position.
    pub(super) fn lower_for_each(&mut self, each: &DartForIn) -> (Shape, Expr) {
        let site = |slot| each_site(each.pos, slot);
        let element_ty = each
            .variable
            .ty
            .clone()
            .or_else(|| self.element_type(&each.iterable));
        let list_ty = element_ty.clone().map(|element| DartType::Named {
            name: "List".to_owned(),
            args: vec![element],
            pos: site(0),
        });
        let element = DartExpr::Index {
            target: Box::new(ident(EACH_LIST)),
            index: Box::new(ident(EACH_INDEX)),
            pos: site(1),
        };
        let mut body = vec![local(&each.variable.name, element_ty, element, site(2))];
        if let Some(index) = &each.index {
            body.push(local(
                &index.name,
                index.ty.clone(),
                ident(EACH_INDEX),
                site(7),
            ));
        }
        body.extend(each.body.iter().cloned());
        let mut iter_expr = each.iterable.clone();
        if let Some(iter_ty) = self.expression_type_hint(&each.iterable)
            && matches!(
                DartType::non_nullable(&iter_ty),
                DartType::Named { name, args, .. }
                    if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
            )
        {
            iter_expr = DartExpr::Cast {
                expr: Box::new(each.iterable.clone()),
                ty: DartType::Named {
                    name: "List".to_owned(),
                    args: vec![DartType::Named {
                        name: "Object".to_owned(),
                        args: Vec::new(),
                        pos: site(0),
                    }],
                    pos: site(0),
                },
                pos: site(0),
            };
        }
        let walk = DartLoop {
            init: vec![
                local(EACH_LIST, list_ty, iter_expr, site(3)),
                local(EACH_INDEX, None, DartExpr::Int(0), site(4)),
            ],
            condition: Some(index_in_range(site(5))),
            updates: vec![step_index(site(6))],
            body,
            test_after: false,
            pos: each.pos,
        };
        self.lower_loop(&walk)
    }

    /// `T` when `items` is statically a `List<T>`, `Iterable<T>` or `Set<T>`.
    fn element_type(&self, items: &DartExpr) -> Option<DartType> {
        match self.expression_type_hint(items)? {
            DartType::Named { name, mut args, .. }
                if args.len() == 1 && matches!(name.as_str(), "List" | "Iterable" | "Set") =>
            {
                args.pop()
            }
            _ => None,
        }
    }

    /// `region`, whose outcome has `shape`, as a call to a function of its own.
    /// What the region holds until it ends then ends there: held to the end of
    /// a loop's function, it would keep the next iteration from being a jump.
    pub(super) fn region_apart(&mut self, region: Expr, shape: &Shape, pos: Position) -> Expr {
        let name = self.next_hoisted_name("dartTry");
        let params = self.hoisted_params(&region, shape, &name);
        self.hoist(&name, &params, region, pos);
        recursion(&name, &params)
    }

    fn next_hoisted_name(&mut self, kind: &str) -> String {
        self.synth_seq = self.synth_seq.saturating_add(1);
        format!(
            "_{}",
            osprey_ast::generated_name(kind, usize::try_from(self.synth_seq).unwrap_or_default())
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
        let region = if !lp.test_after
            && let Some(DartExpr::Is {
                expr,
                ty,
                negated: false,
                ..
            }) = lp.condition.as_ref()
            && let DartExpr::Ident(var) = expr.as_ref()
            && self.narrows_within_family(expr, ty)
        {
            self.with_promoted(var, ty, |this| this.lower_region(&lp.body, body, lp.pos))
        } else if !lp.test_after
            && let Some(DartExpr::Binary {
                op, left, right, ..
            }) = lp.condition.as_ref()
            && op == "!="
            && let Some(var) = match (left.as_ref(), right.as_ref()) {
                (DartExpr::Ident(n), DartExpr::Null) | (DartExpr::Null, DartExpr::Ident(n)) => {
                    Some(n.as_str())
                }
                _ => None,
            }
            && let Some(Some(DartType::Nullable(inner))) = self.bindings.get(var).cloned()
        {
            let binder = "__dart#loopnn";
            let inner_region = self.with_promoted(var, &inner, |this| {
                this.lower_region(&lp.body, body, lp.pos)
            });
            super::nullable::match_some(
                Expr::Identifier(var.to_owned()),
                binder,
                Expr::Block {
                    statements: vec![let_stmt(var, Expr::Identifier(binder.to_owned()))],
                    value: Some(Box::new(inner_region)),
                    position: Some(lp.pos),
                },
                self.outcome(body, Flow::Break.code(), None),
            )
        } else {
            self.lower_region(&lp.body, body, lp.pos)
        };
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
                drop(self.unlowered("a `for` update that ends its block", lp.pos));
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

    /// The parameters of a hoisted loop or region: its carried locals, then
    /// every other in-scope local (or `this`) it reads.
    fn hoisted_params(&self, function: &Expr, result: &Shape, name: &str) -> Vec<String> {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(function, &mut free);
        let mut params = result.carried.clone();
        params.extend(free.into_iter().filter(|ident| {
            ident != name
                && !result.carried.contains(ident)
                && (self.bindings.contains_key(ident)
                    || self.catching.contains(ident)
                    || ident == "this")
        }));
        params
    }

    fn hoist(&mut self, name: &str, params: &[String], body: Expr, pos: Position) {
        let mut seen = BTreeSet::new();
        let type_params: Vec<String> = self
            .type_scope
            .iter()
            .filter(|t| seen.insert((*t).clone()))
            .cloned()
            .collect();
        self.hoisted.push(Stmt::Function {
            name: name.to_owned(),
            type_params: super::lower::lower_type_params(&type_params),
            parameters: params
                .iter()
                .map(|param| Parameter {
                    name: param.clone(),
                    ty: self
                        .bindings
                        .get(param)
                        .and_then(Option::as_ref)
                        .map(|ty| super::synthetic_type(self.lower_type(ty))),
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

/// Generated `for`-`in` sites, above the `try` handler band.
const EACH_COLUMN: u32 = 400_000;

fn each_site(pos: Position, slot: u32) -> Position {
    Position {
        line: pos.line,
        column: EACH_COLUMN
            .saturating_add(pos.column.saturating_mul(EACH_SLOTS))
            .saturating_add(slot),
    }
}

fn ident(name: &str) -> DartExpr {
    DartExpr::Ident(name.to_owned())
}

fn local(name: &str, ty: Option<DartType>, init: DartExpr, pos: Position) -> DartStmt {
    DartStmt::Vars(vec![DartVar {
        name: name.to_owned(),
        ty,
        init: Some(init),
        pos,
        start: 0,
    }])
}

/// `index < listLength(list)`.
fn index_in_range(pos: Position) -> DartExpr {
    let length = DartExpr::Call {
        callee: Box::new(ident("listLength")),
        type_args: Vec::new(),
        args: vec![DartArg {
            name: None,
            value: ident(EACH_LIST),
        }],
        pos,
    };
    DartExpr::Binary {
        op: "<".to_owned(),
        left: Box::new(ident(EACH_INDEX)),
        right: Box::new(length),
        pos,
    }
}

/// `index += 1`.
fn step_index(pos: Position) -> DartExpr {
    DartExpr::Assign {
        target: Box::new(ident(EACH_INDEX)),
        op: Some("+".to_owned()),
        value: Box::new(DartExpr::Int(1)),
        postfix: false,
        pos,
    }
}

/// Whether `stmts` declare the local `name`.
fn declares(stmts: &[DartStmt], name: &str) -> bool {
    stmts
        .iter()
        .any(|stmt| matches!(stmt, DartStmt::Vars(vars) if vars.iter().any(|var| var.name == name)))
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
        && matches!(function.as_ref(), Expr::Identifier(f) if f == name)
        && arguments.is_empty()
    {
        *arguments = params.iter().map(|p| Expr::Identifier(p.clone())).collect();
        return;
    }
    osprey_ast::mutate::children_mut(expr, &mut |child| fill_recursion(child, name, params));
}
