//! Statement, expression, and pattern lowering for the Dart flavor frontend.
use super::ast::{DartArg, DartExpr, DartPattern, DartStmt, DartSwitchCase};
use super::lower::{enum_variant_name, Lowerer};
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, MatchArm, NamedArgument, Pattern, Position, Stmt};

/// The matcher `expect` wraps a non-`Matcher` expected value in; lowering
/// calls it though the source never names it.
pub(super) const MATCHER_WRAPPER: &str = "equals";

impl Lowerer<'_> {
    pub(super) fn lower_block(&mut self, stmts: &[DartStmt], pos: Position) -> Expr {
        self.lower_stmts_tail(stmts, pos)
    }

    pub(super) fn lower_stmts_tail(&mut self, stmts: &[DartStmt], pos: Position) -> Expr {
        self.lower_stmts_into(stmts, Vec::new(), pos)
    }

    /// `stmts` lowered after the already-lowered `out_stmts`.
    pub(super) fn lower_stmts_into(
        &mut self,
        stmts: &[DartStmt],
        out_stmts: Vec<Stmt>,
        pos: Position,
    ) -> Expr {
        let previous = self.bindings.clone();
        let value = self.lower_scoped_stmts(stmts, out_stmts, pos);
        self.bindings = previous;
        value
    }

    fn lower_scoped_stmts(
        &mut self,
        stmts: &[DartStmt],
        mut out_stmts: Vec<Stmt>,
        pos: Position,
    ) -> Expr {
        for (i, stmt) in stmts.iter().enumerate() {
            let is_last = i + 1 == stmts.len();
            let rest = stmts.get(i + 1..).unwrap_or(&[]);
            let start = out_stmts.len();
            let prev_pending = self.pending_stmts.replace(Vec::new());
            let result = self.lower_one_stmt(stmt, is_last, rest, &mut out_stmts);
            let pending =
                std::mem::replace(&mut self.pending_stmts, prev_pending).unwrap_or_default();
            if let Some(mut done) = result {
                if !pending.is_empty() {
                    if let Expr::Block { statements, .. } = &mut done {
                        let insert_at = start.min(statements.len());
                        drop(statements.splice(insert_at..insert_at, pending));
                    } else {
                        done = Expr::Block {
                            statements: pending,
                            value: Some(Box::new(done)),
                            position: Some(pos),
                        };
                    }
                }
                return done;
            }
            if !pending.is_empty() {
                drop(out_stmts.splice(start..start, pending));
            }
        }
        finish_block(out_stmts, Some(unit_expr()), pos)
    }

    /// A `switch` statement: a match whose value ends the block when last.
    fn lower_switch_stmt(
        &mut self,
        scrutinee: &DartExpr,
        cases: &[DartSwitchCase],
        spos: Position,
        is_last: bool,
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        let value = self.lower_expr(scrutinee);
        let arms = cases
            .iter()
            .map(|c| MatchArm {
                pattern: self.lower_value_pattern(&c.pattern, scrutinee),
                body: self.with_pattern_bindings(&c.pattern, |lowerer| {
                    lowerer.lower_stmts_tail(&c.body, spos)
                }),
            })
            .collect();
        let matched = Expr::Match {
            value: Box::new(value),
            arms,
        };
        expression_statement(matched, spos, is_last, out_stmts)
    }

    pub(super) fn lower_one_stmt(
        &mut self,
        stmt: &DartStmt,
        is_last: bool,
        rest: &[DartStmt],
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        let joinable = match stmt {
            DartStmt::Loop(lp) => Some(lp.pos),
            DartStmt::ForIn(each) => Some(each.pos),
            DartStmt::Try(t) if !(is_last && Self::exits_as_tail(t)) => Some(t.pos),
            DartStmt::If { pos, .. } | DartStmt::Switch { pos, .. } if !is_last => Some(*pos),
            _ => None,
        };
        if let Some(pos) = joinable {
            match self.lower_joined_stmt(stmt, is_last, rest, out_stmts, pos) {
                super::imperative::Joined::Done(value) => return Some(value),
                super::imperative::Joined::Continues => return None,
                super::imperative::Joined::Plain => {}
            }
        }
        match stmt {
            DartStmt::Loop(lp) => Some(self.unlowered("a loop", lp.pos)),
            DartStmt::Try(t) => {
                let value = self.lower_try(t, None);
                Some(finish_block(std::mem::take(out_stmts), Some(value), t.pos))
            }
            DartStmt::Rethrow(pos) => {
                let value = self.lower_rethrow(*pos);
                Some(finish_block(std::mem::take(out_stmts), Some(value), *pos))
            }
            DartStmt::Break(pos) | DartStmt::Continue(pos) => {
                self.unlowered_stmt("`break` or `continue` inside `for`-`in`", *pos)
            }
            DartStmt::ForIn(each) => Some(self.unlowered("a `for`-`in` loop", each.pos)),
            DartStmt::Assert {
                condition,
                message,
                pos,
            } => {
                let checked = self.lower_assert(condition, message.as_ref());
                expression_statement(checked, *pos, false, out_stmts)
            }
            DartStmt::MemberAssign {
                target,
                op,
                value,
                pos,
            } => self.lower_member_assign(target, op.as_deref(), value, *pos, out_stmts),
            DartStmt::Unlowered { construct, pos } => self.unlowered_stmt(construct, *pos),
            DartStmt::Block(inner, bpos) => self.lower_block_stmt(inner, rest, *bpos, out_stmts),
            DartStmt::Vars(variables) => self.lower_vars(variables, rest, out_stmts),
            DartStmt::Assign {
                name,
                op,
                value,
                pos: apos,
            } => self.lower_assign_stmt(name, op.as_deref(), value, *apos, out_stmts),
            DartStmt::Return(expr, rpos) => {
                if self.fn_ret.void
                    && let Some(e) = expr
                {
                    drop(self.lower_one_stmt(
                        &DartStmt::Expr(e.clone(), *rpos),
                        false,
                        &[],
                        out_stmts,
                    ));
                    return Some(finish_block(
                        std::mem::take(out_stmts),
                        Some(unit_expr()),
                        *rpos,
                    ));
                }
                let val = expr
                    .as_ref()
                    .map_or_else(unit_expr, |e| self.lower_returned(e));
                Some(finish_block(std::mem::take(out_stmts), Some(val), *rpos))
            }
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                pos: ipos,
            } => self.lower_if_stmt(
                cond,
                then_branch,
                else_branch.as_deref(),
                *ipos,
                is_last,
                rest,
                out_stmts,
            ),
            DartStmt::Switch {
                scrutinee,
                cases,
                pos: spos,
            } => self.lower_switch_stmt(scrutinee, cases, *spos, is_last, out_stmts),
            DartStmt::Expr(expr, epos) => match self.collection_mutation_as_assign(expr, *epos) {
                Some(assign) => self.lower_one_stmt(&assign, is_last, rest, out_stmts),
                None => self.lower_expr_stmt(expr, *epos, is_last, out_stmts),
            },
        }
    }

    /// Each of `variables` in turn; one a closure in `rest` writes becomes a
    /// cell whose handler ends the block ([FLAVOR-DART-LOCAL-CELLS]), or an
    /// object when the closure outlives it ([FLAVOR-DART-LOCAL-SLOTS]).
    fn lower_vars(
        &mut self,
        variables: &[super::ast::DartVar],
        rest: &[DartStmt],
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        for (i, variable) in variables.iter().enumerate() {
            let later = variables.get(i + 1..).unwrap_or(&[]);
            let mut tail = Vec::with_capacity(rest.len() + 1);
            if !later.is_empty() {
                tail.push(DartStmt::Vars(later.to_vec()));
            }
            tail.extend_from_slice(rest);
            if self.lower_local_slot(variable, &tail, out_stmts) {
                continue;
            }
            if let Some(done) = self.lower_local_cell(variable, &tail, out_stmts) {
                return Some(done);
            }
            self.lower_local(variable, &tail, out_stmts);
        }
        None
    }

    fn lower_expr_stmt(
        &mut self,
        expr: &DartExpr,
        epos: Position,
        is_last: bool,
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        let lowered = self.lower_expr(expr);
        let is_discarded_result = matches!(
            expr,
            DartExpr::Call { callee, .. }
                if matches!(
                    callee.as_ref(),
                    DartExpr::Field { field, .. }
                        if matches!(
                            field.as_str(),
                            "remove" | "invokeMethod" | "invokeListMethod" | "invokeMapMethod"
                        )
                )
        ) && !matches!(
            self.expression_type_hint(expr),
            Some(super::ast::DartType::Nullable(_))
        );
        let val = if is_discarded_result {
            Expr::Match {
                value: Box::new(lowered),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Constructor {
                            name: "Success".to_owned(),
                            fields: vec!["value".to_owned()],
                            sub_patterns: vec![Pattern::Wildcard],
                        },
                        body: unit_expr(),
                    },
                    MatchArm {
                        pattern: super::lower_forms::failure_wildcard(),
                        body: unit_expr(),
                    },
                ],
            }
        } else {
            lowered
        };
        expression_statement(val, epos, is_last && !self.fn_ret.void, out_stmts)
    }

    #[expect(clippy::too_many_arguments)]
    fn lower_if_stmt(
        &mut self,
        cond: &DartExpr,
        then_branch: &[DartStmt],
        else_branch: Option<&[DartStmt]>,
        ipos: Position,
        is_last: bool,
        rest: &[DartStmt],
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        let rest_is_else =
            else_branch.is_none() && !is_last && super::try_lower::always_exits(then_branch);
        let else_stmts = else_branch.unwrap_or(if rest_is_else { rest } else { &[] });
        if let Some(matched) =
            self.lower_promoting_if(cond, then_branch, else_stmts, ipos, |this, stmts| {
                this.lower_stmts_tail(stmts, ipos)
            })
        {
            if rest_is_else || is_last {
                return Some(finish_block(std::mem::take(out_stmts), Some(matched), ipos));
            }
            out_stmts.push(Stmt::Expr {
                value: matched,
                doc: None,
                position: Some(ipos),
            });
            return None;
        }
        let c = self.lower_expr(cond);
        let t = self.lower_stmts_tail(then_branch, ipos);
        let e = if let Some(el) = else_branch {
            self.lower_stmts_tail(el, ipos)
        } else if !is_last && super::try_lower::always_exits(then_branch) {
            let tail = self.lower_stmts_tail(rest, ipos);
            return Some(finish_block(
                std::mem::take(out_stmts),
                Some(crate::desugar::bool_match(c, t, tail)),
                ipos,
            ));
        } else {
            unit_expr()
        };
        let matched = crate::desugar::bool_match(c, t, e);
        if is_last {
            return Some(finish_block(std::mem::take(out_stmts), Some(matched), ipos));
        }
        out_stmts.push(Stmt::Expr {
            value: matched,
            doc: None,
            position: Some(ipos),
        });
        None
    }

    fn lower_assign_expr(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        postfix: bool,
        pos: Position,
    ) -> Expr {
        if let DartExpr::Ident(name) = target {
            if self.bindings.contains_key(name) && self.pending_stmts.is_some() {
                let rhs = self.lower_expr(value);
                let target_hint = self.expression_type_hint(target);
                let value_hint = self.expression_type_hint(value);
                let bound = match op {
                    Some(bin_op) => super::lower_forms::apply_compound_op(
                        bin_op,
                        target_hint.as_ref(),
                        value_hint.as_ref(),
                        self.checked_read(name, Expr::Identifier(name.clone())),
                        rhs,
                        pos,
                    ),
                    None => rhs,
                };
                self.mark_set(name);
                if postfix {
                    self.synth_seq = self.synth_seq.saturating_add(1);
                    let old = format!("__dart#post_{}", self.synth_seq);
                    if let Some(pending) = self.pending_stmts.as_mut() {
                        pending.push(super::lower_forms::let_stmt(
                            &old,
                            Expr::Identifier(name.clone()),
                            Some(pos),
                        ));
                        pending.push(super::lower_forms::let_stmt(name, bound, Some(pos)));
                    }
                    return Expr::Identifier(old);
                }
                if let Some(pending) = self.pending_stmts.as_mut() {
                    pending.push(super::lower_forms::let_stmt(name, bound, Some(pos)));
                }
                return Expr::Identifier(name.clone());
            }
            if let Some(state_stmt) = self.lower_state_assign(name, op, value, pos) {
                if postfix && let Some(read) = self.lower_state_read(name) {
                    self.synth_seq = self.synth_seq.saturating_add(1);
                    let old = format!("__dart#post_{}", self.synth_seq);
                    return Expr::Block {
                        statements: vec![
                            Stmt::Let {
                                name: old.clone(),
                                mutable: false,
                                ty: None,
                                value: read,
                                doc: None,
                                position: Some(pos),
                            },
                            state_stmt,
                        ],
                        value: Some(Box::new(Expr::Identifier(old))),
                        position: Some(pos),
                    };
                }
                if let Some(read) = self.lower_state_read(name) {
                    return Expr::Block {
                        statements: vec![state_stmt],
                        value: Some(Box::new(read)),
                        position: Some(pos),
                    };
                }
            }
        }
        let mode = super::static_cells::AssignMode {
            op,
            postfix,
            as_expr: true,
        };
        if let Some(expr) = self.lower_local_cell_assign(target, mode, value, pos) {
            return expr;
        }
        if let Some(expr) = self.lower_static_cell_assign(target, op, value, postfix, true, pos) {
            return expr;
        }
        if let DartExpr::Ident(name) = target
            && let Some(expr) = self.lower_top_setter_assign(name, op, value, postfix, true, pos)
        {
            return expr;
        }
        let own_setter = match target {
            DartExpr::Ident(name) if self.is_own_setter(name) => Some(this_field(name)),
            _ => None,
        };
        if !postfix
            && let Some(expr) = self.lower_setter_assign(
                own_setter.as_ref().unwrap_or(target),
                op,
                value,
                true,
                pos,
            )
        {
            return expr;
        }
        self.unlowered("assignment expressions", pos)
    }

    /// `f<T>` as a value: a declared top-level generic function is the
    /// function itself, whose type argument inference supplies at its use;
    /// anything else is a type literal ([FLAVOR-DART-INSTANTIATION]).
    fn lower_instantiation(&mut self, target: &DartExpr, pos: Position) -> Expr {
        let function = matches!(target, DartExpr::Ident(name)
            if self.project.is_some_and(|p| p.top_fn_params.contains_key(name)));
        if function {
            return self.lower_expr(target);
        }
        self.unlowered("generic type literals", pos)
    }

    /// A function literal, lowered with its parameters in scope.
    pub(super) fn lower_lambda_expr(
        &mut self,
        params: &[super::ast::DartParam],
        body: &super::ast::DartFnBody,
        returns_nullable: bool,
        pos: Position,
    ) -> Expr {
        self.lower_lambda(params, body, returns_nullable, pos)
    }

    pub(super) fn lower_lambda(
        &mut self,
        params: &[super::ast::DartParam],
        body: &super::ast::DartFnBody,
        returns_nullable: bool,
        pos: Position,
    ) -> Expr {
        let lowered_params = params.iter().map(|p| self.lower_param(p)).collect();
        // `(x) => xs.add(x)` writes `xs` in place, as a statement would.
        let written;
        let body = match body {
            super::ast::DartFnBody::Expr(e) if is_void_collection_write(e) => {
                written = super::ast::DartFnBody::Block(vec![DartStmt::Expr(e.clone(), pos)], pos);
                &written
            }
            // `(k) => m[k] = v` stores `v` at `k`, as the statement does.
            super::ast::DartFnBody::Expr(DartExpr::Assign {
                target,
                op,
                value,
                postfix: false,
                ..
            }) if matches!(target.as_ref(), DartExpr::Index { .. }) => {
                let store = DartStmt::MemberAssign {
                    target: target.as_ref().clone(),
                    op: op.clone(),
                    value: value.as_ref().clone(),
                    pos,
                };
                written = super::ast::DartFnBody::Block(vec![store], pos);
                &written
            }
            other => other,
        };
        let previous = self.install_parameter_types(params);
        let prev_pending = self.pending_stmts.take();
        let prev_void = std::mem::replace(&mut self.fn_ret.void, false);
        let prev_double = std::mem::replace(&mut self.fn_ret.double, false);
        let lowered_body = self.lower_fn_body(body, returns_nullable);
        self.fn_ret.double = prev_double;
        self.fn_ret.void = prev_void;
        self.pending_stmts = prev_pending;
        self.bindings = previous;
        Expr::Lambda {
            parameters: quiet_unread_params(lowered_params, &lowered_body),
            return_type: None,
            body: Box::new(lowered_body),
            position: Some(pos),
        }
    }

    pub(super) fn lower_expr(&mut self, expr: &DartExpr) -> Expr {
        if let Some(value) = self.math_constant(expr) {
            return Expr::Float(value);
        }
        match expr {
            DartExpr::ConstructorTearOff { target, pos } => {
                self.lower_constructor_tear_off(target, *pos)
            }
            DartExpr::Instantiation { target, pos } => self.lower_instantiation(target, *pos),
            DartExpr::DotShorthand { pos, .. } => {
                self.unlowered("dot shorthand without a declared enum context", *pos)
            }
            DartExpr::Int(n) => Expr::Integer(*n),
            DartExpr::Float(f) => Expr::Float(*f),
            DartExpr::Bool(b) => Expr::Bool(*b),
            DartExpr::Null => nullable::null_expr(),
            DartExpr::Throw(value) => {
                self.raises_null_check = true;
                nullable::raise_string(self.lower_expr(value))
            }
            DartExpr::Str(s) => Expr::Str(s.clone()),
            DartExpr::Interpolated(parts) => self.lower_interpolated(parts),
            DartExpr::Assign {
                target,
                op,
                value,
                postfix,
                pos,
            } => self.lower_assign_expr(target, op.as_deref(), value, *postfix, *pos),
            DartExpr::Ident(name) => self.lower_ident(name),
            DartExpr::List(items, pos, ty) => self.lower_list(items, *pos, ty.as_ref()),
            DartExpr::Record(values) => self.lower_record(values),
            DartExpr::NamedRecord(fields) => self.lower_named_record(fields),
            DartExpr::Spread { pos, .. } => self.unlowered("spread outside a list", *pos),
            DartExpr::CollectionIf { pos, .. }
            | DartExpr::CollectionFor { pos, .. }
            | DartExpr::CollectionForLoop { pos, .. } => {
                self.unlowered("control-flow element outside a list", *pos)
            }
            DartExpr::MapElements(items, pos) => self.lower_map_elements(items, *pos),
            DartExpr::MapEntry { key, value } => self.lower_map_entry(key, value),
            DartExpr::Map(entries, _) => self.lower_map(entries),
            DartExpr::Unary { op, operand } => self.lower_unary(op, operand),
            DartExpr::Binary {
                op,
                left,
                right,
                pos,
            } => self.lower_binary(op, left, right, *pos),
            DartExpr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => self.lower_ternary(cond, then_expr, else_expr),
            DartExpr::Field { target, field } => self.lower_field(target, field),
            DartExpr::RuntimeType { target, pos } => self.lower_runtime_type(target, *pos),
            DartExpr::Cast { expr, ty, pos } => self.lower_cast(expr, ty, *pos),
            DartExpr::Is {
                expr,
                ty,
                negated,
                pos,
            } => self.lower_type_test(expr, if *negated { "is!" } else { "is" }, ty, *pos),
            DartExpr::Unlowered { construct, pos } => self.unlowered(construct, *pos),
            DartExpr::NullCheck(inner, pos) => self.lower_null_check(inner, *pos),
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => self.lower_null_aware(target, binder, rest),
            DartExpr::Index { target, index, pos } => self.lower_index(target, index, *pos),
            DartExpr::Call {
                callee,
                type_args,
                args,
                pos,
            } => self.lower_call(callee, type_args, args, *pos),
            // No callback type is expected here, so nothing but a written type can say
            // what the parameter is: removing one would leave it `any` (#861).
            DartExpr::Lambda { params, body, pos } => super::lower_context::needed_lambda_types(
                self.lower_lambda(params, body, false, *pos),
            ),
            DartExpr::SwitchExpr {
                scrutinee,
                arms,
                pos,
            } => self.lower_switch_expr(scrutinee, arms, *pos),
            DartExpr::Cascade { pos, .. } => self.lower_cascade(expr, *pos),
            DartExpr::CascadeReceiver(pos) => match &self.cascade_receiver {
                Some(name) => Expr::Identifier(name.clone()),
                None => self.unlowered("a selector without a cascade receiver", *pos),
            },
        }
    }

    /// `target?.rest` ([FLAVOR-DART-NULLABLE]).
    fn lower_null_aware(&mut self, target: &DartExpr, binder: &str, rest: &DartExpr) -> Expr {
        let inner_ty = self.expression_type_hint(target).map(|ty| match ty {
            super::ast::DartType::Nullable(inner) => *inner,
            other => other,
        });
        let target = self.lower_expr(target);
        let prev = self.bindings.insert(binder.to_owned(), inner_ty);
        let rest_hint = self.expression_type_hint(rest);
        let lowered_rest = self.lower_expr(rest);
        match prev {
            Some(old) => drop(self.bindings.insert(binder.to_owned(), old)),
            None => drop(self.bindings.remove(binder)),
        }
        nullable::null_aware(target, binder, lowered_rest, rest_hint.as_ref())
    }

    pub(super) fn narrow_sealed_var(
        &mut self,
        declared: Option<&super::ast::DartType>,
        value: Expr,
    ) -> (Expr, Option<osprey_ast::TypeExpr>) {
        let Some(super::ast::DartType::Named { name, args, .. }) = declared else {
            return (value, declared.map(|t| self.lower_type(t)));
        };
        if !args.is_empty() {
            return (value, declared.map(|t| self.lower_type(t)));
        }
        let Some(fields) = self
            .project
            .and_then(|p| p.sealed_variants.get(name))
            .cloned()
        else {
            return (value, declared.map(|t| self.lower_type(t)));
        };
        self.raises_null_check = true;
        let data_name = format!("{name}_Data");
        let assigns: Vec<FieldAssignment> = fields
            .iter()
            .map(|f| FieldAssignment {
                name: f.clone(),
                value: Expr::Identifier(f.clone()),
            })
            .collect();
        let matched = Expr::Match {
            value: Box::new(value),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: name.clone(),
                        fields,
                        sub_patterns: Vec::new(),
                    },
                    body: Expr::TypeConstructor {
                        name: data_name,
                        type_args: Vec::new(),
                        fields: assigns,
                    },
                },
                MatchArm {
                    pattern: Pattern::Wildcard,
                    body: nullable::raise_error(&format!("type cast failed: expected {name}")),
                },
            ],
        };
        (matched, None)
    }

    /// `c ? a : b`, lifting the non-`null` branch when the other is `null`.
    fn lower_ternary(
        &mut self,
        cond: &DartExpr,
        then_expr: &DartExpr,
        else_expr: &DartExpr,
    ) -> Expr {
        let (lift_then, lift_else) = self.ternary_lifts(then_expr, else_expr);
        let lifted = |this: &mut Self, expr: &DartExpr| {
            let lift = if std::ptr::eq(expr, then_expr) {
                lift_then
            } else {
                lift_else
            };
            let hint = this.expression_type_hint(expr);
            let lowered = this.lower_expr(expr);
            if lift {
                nullable::lift(lowered, hint.as_ref())
            } else {
                lowered
            }
        };
        if let Some(promoted) = self.lower_promoting_ternary(cond, then_expr, else_expr, lifted) {
            return promoted;
        }
        let then_is_double = self.expression_type_hint(then_expr).is_some_and(|t| {
            matches!(t, super::ast::DartType::Named { name, .. } if matches!(name.as_str(), "double" | "num"))
        });
        let else_is_double = self.expression_type_hint(else_expr).is_some_and(|t| {
            matches!(t, super::ast::DartType::Named { name, .. } if matches!(name.as_str(), "double" | "num"))
        });
        let mut branch = |expr: &DartExpr, lift: bool, coerce_double: bool| {
            let saved_pending = self.pending_stmts.take();
            let hint = self.expression_type_hint(expr);
            let lowered = self.lower_numeric_arg(expr, coerce_double);
            self.pending_stmts = saved_pending;
            if lift {
                nullable::lift(lowered, hint.as_ref())
            } else {
                lowered
            }
        };
        let (then_value, else_value) = (
            branch(then_expr, lift_then, else_is_double),
            branch(else_expr, lift_else, then_is_double),
        );
        crate::desugar::bool_match(self.lower_expr(cond), then_value, else_value)
    }

    fn lower_or_chain(&mut self, left: &DartExpr, right: &DartExpr, pos: Position) -> Option<Expr> {
        if let DartExpr::Is {
            expr,
            ty,
            negated: true,
            ..
        } = left
            && let DartExpr::Ident(name) = expr.as_ref()
            && self.narrows_within_family(expr, ty)
        {
            let lhs = self.lower_expr(left);
            let rhs = self.with_promoted(name, ty, |this| this.lower_expr(right));
            return Some(crate::desugar::bool_match(lhs, Expr::Bool(true), rhs));
        }
        if let DartExpr::Binary {
            op,
            left: nl,
            right: nr,
            ..
        } = left
            && op == "=="
            && let Some(expr) =
                self.lower_null_guard_match(nl, nr, "__dart#orn", Expr::Bool(true), pos, |this| {
                    this.lower_expr(right)
                })
        {
            return Some(expr);
        }
        None
    }

    fn lower_null_guard_match(
        &mut self,
        nl: &DartExpr,
        nr: &DartExpr,
        binder: &str,
        fallback: Expr,
        pos: Position,
        build_rhs: impl FnOnce(&mut Self) -> Expr,
    ) -> Option<Expr> {
        let (name, expr) = match (nl, nr) {
            (DartExpr::Ident(n), DartExpr::Null) => (n.as_str(), nl),
            (DartExpr::Null, DartExpr::Ident(n)) => (n.as_str(), nr),
            _ => return None,
        };
        let Some(Some(super::ast::DartType::Nullable(inner))) = self.bindings.get(name).cloned()
        else {
            return None;
        };
        let value = self.lower_expr(expr);
        let rhs = self.with_promoted(name, &inner, build_rhs);
        let bound_rhs = self.let_block(name, Expr::Identifier(binder.to_owned()), rhs, pos);
        Some(nullable::match_some(value, binder, bound_rhs, fallback))
    }

    fn lower_and_chain(
        &mut self,
        left: &DartExpr,
        right: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let mut operands: Vec<&DartExpr> = Vec::new();
        collect_and_operands(left, &mut operands);
        collect_and_operands(right, &mut operands);
        self.lower_and_operands(&operands, pos, false)
    }

    fn lower_and_operands(
        &mut self,
        operands: &[&DartExpr],
        pos: Position,
        already_promoted: bool,
    ) -> Option<Expr> {
        let (&first, rest) = operands.split_first()?;
        if rest.is_empty() {
            return already_promoted.then(|| self.lower_expr(first));
        }
        if let DartExpr::Is {
            expr,
            ty,
            negated: false,
            ..
        } = first
            && let DartExpr::Ident(name) = expr.as_ref()
        {
            if self.narrows_within_family(expr, ty) {
                let lhs = self.lower_expr(first);
                let rhs = self.with_promoted(name, ty, |this| {
                    this.lower_and_operands(rest, pos, true)
                        .unwrap_or(Expr::Bool(true))
                });
                return Some(crate::desugar::bool_match(lhs, rhs, Expr::Bool(false)));
            }
            if let Some((arm_ty, src_nullable, members)) = self.erased_and_promotion(expr, ty) {
                let value = self.lower_expr(expr);
                let binder = format!("__dart#andp{}", operands.len());
                let rhs = self.with_promoted(name, ty, |this| {
                    this.lower_and_operands(rest, pos, true)
                        .unwrap_or(Expr::Bool(true))
                });
                let bound_rhs = self.let_block(name, Expr::Identifier(binder.clone()), rhs, pos);
                let arm_body = if let Some(members) = members.filter(|m| !m.is_empty()) {
                    let tag_check = tag_matches_expr(
                        Expr::FieldAccess {
                            target: Box::new(Expr::Identifier(binder.clone())),
                            field: super::lower_runtime_type::TYPE_NAME.to_owned(),
                        },
                        &members,
                    );
                    crate::desugar::bool_match(tag_check, bound_rhs, Expr::Bool(false))
                } else {
                    bound_rhs
                };
                let inner_pat = Pattern::TypeAnnotated {
                    name: binder,
                    ty: arm_ty,
                };
                return Some(nullable::match_maybe_some(
                    src_nullable,
                    value,
                    inner_pat,
                    arm_body,
                    Expr::Bool(false),
                ));
            }
        }
        if let DartExpr::Binary {
            op,
            left: nl,
            right: nr,
            ..
        } = first
            && op == "!="
            && let Some(expr) = self.lower_null_guard_match(
                nl,
                nr,
                &format!("__dart#andn{}", operands.len()),
                Expr::Bool(false),
                pos,
                |this| {
                    this.lower_and_operands(rest, pos, true)
                        .unwrap_or(Expr::Bool(true))
                },
            )
        {
            return Some(expr);
        }
        let rest_expr = self.lower_and_operands(rest, pos, already_promoted)?;
        let lhs = self.lower_expr(first);
        Some(Expr::Binary {
            op: "&&".to_owned(),
            left: Box::new(lhs),
            right: Box::new(rest_expr),
            position: Some(pos),
        })
    }

    fn lower_sealed_base_field_read(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        let owner = self.expression_type_hint(target)?;
        let super::ast::DartType::Named { name, .. } = super::ast::DartType::non_nullable(&owner)
        else {
            return None;
        };
        let project = self.project?;
        if !project.sealed_parents.values().any(|parent| parent == name) {
            return None;
        }
        let (_, cls) = project.classes.get(name)?;
        if !cls.fields.iter().any(|f| !f.is_static && f.name == field) {
            return None;
        }
        let recv = self.lower_expr(target);
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(format!("{name}_{field}"))),
            arguments: vec![recv],
            named_arguments: Vec::new(),
        })
    }

    fn lower_unary(&mut self, op: &str, operand: &DartExpr) -> Expr {
        let lowered = self.lower_expr(operand);
        if op == "~" {
            return super::lower_forms::positional_call("bitNot", vec![lowered]);
        }
        if op == "-"
            && !matches!(operand, DartExpr::Int(_) | DartExpr::Float(_))
            && matches!(
                self.expression_type_hint(operand)
                    .as_ref()
                    .map(super::ast::DartType::non_nullable),
                Some(super::ast::DartType::Named { name, .. }) if name == "int"
            )
        {
            return super::lower_forms::positional_call("wrapSub", vec![Expr::Integer(0), lowered]);
        }
        Expr::Unary {
            op: op.to_owned(),
            operand: Box::new(lowered),
        }
    }

    /// Lower custom comparisons, integer bit masks and nullable operations.
    fn lower_binary(&mut self, op: &str, left: &DartExpr, right: &DartExpr, pos: Position) -> Expr {
        if op == "&&"
            && let Some(promoted) = self.lower_and_chain(left, right, pos)
        {
            return promoted;
        }
        if op == "||"
            && let Some(promoted) = self.lower_or_chain(left, right, pos)
        {
            return promoted;
        }
        if let Some(call) = self.lower_equality_operator(op, left, right) {
            return call;
        }
        if let Some(call) = self.lower_ordering_operator(op, left, right) {
            return call;
        }
        if let Some(call) = self.lower_shift(op, left, right, pos) {
            return call;
        }
        if let Some(function) = bitwise_builtin(op) {
            return Expr::Call {
                function: Box::new(Expr::Identifier(function.to_owned())),
                arguments: vec![self.lower_expr(left), self.lower_expr(right)],
                named_arguments: Vec::new(),
            };
        }
        match nullable::null_test(op, left, right) {
            Some((operand, present)) => nullable::presence(self.lower_expr(operand), present),
            None if op == "??" => {
                let fallback_nullable = matches!(
                    self.expression_type_hint(right),
                    Some(super::ast::DartType::Nullable(_))
                );
                nullable::or_default(
                    self.lower_expr(left),
                    self.lower_expr(right),
                    fallback_nullable,
                )
            }
            None => {
                let lh = self.expression_type_hint(left);
                let rh = self.expression_type_hint(right);
                // An int facing a double is a double, as in Dart (#725, #710).
                let l_expr = self.lower_num_operand(left, lh.as_ref(), rh.as_ref());
                let r_expr = self.lower_num_operand(right, rh.as_ref(), lh.as_ref());
                if op == "~/" && (is_double_type(lh.as_ref()) || is_double_type(rh.as_ref())) {
                    return self.lower_double_int_div(l_expr, r_expr);
                }
                super::lower_forms::lower_arith_binary(
                    op,
                    lh.as_ref(),
                    rh.as_ref(),
                    l_expr.clone(),
                    r_expr.clone(),
                )
                .unwrap_or(Expr::Binary {
                    op: op.to_owned(),
                    left: Box::new(l_expr),
                    right: Box::new(r_expr),
                    position: Some(pos),
                })
            }
        }
    }

    /// `name = value` / `name op= value`: a `State` field write, an implicit
    /// `this.name` write, or a rebinding of the local `name`.
    fn lower_assign_stmt(
        &mut self,
        name: &str,
        op: Option<&str>,
        value: &DartExpr,
        apos: Position,
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        if let Some(stmt) = self.lower_state_assign(name, op, value, apos) {
            out_stmts.push(stmt);
            return None;
        }
        if (self.current_fields.contains(name) && !self.bindings.contains_key(name))
            || self.is_own_setter(name)
        {
            // An implicit `this.name = value` writes the field or calls the
            // setter; it never declares a local that shadows it.
            return self.lower_member_assign(&this_field(name), op, value, apos, out_stmts);
        }
        let target = DartExpr::Ident(name.to_owned());
        let mode = super::static_cells::AssignMode {
            op,
            postfix: false,
            as_expr: false,
        };
        if let Some(expr) = self
            .lower_local_cell_assign(&target, mode, value, apos)
            .or_else(|| self.lower_static_cell_assign(&target, op, value, false, false, apos))
            .or_else(|| self.lower_top_setter_assign(name, op, value, false, false, apos))
        {
            out_stmts.push(Stmt::Expr {
                value: expr,
                doc: None,
                position: Some(apos),
            });
            return None;
        }
        if op == Some("??")
            && matches!(
                self.bindings.get(name),
                Some(Some(super::ast::DartType::Nullable(_)))
            )
        {
            // `w ??= v` on a nullable local is `w = w ?? v`: Dart promotes `w`
            // to non-null after it, so it rebinds to the unwrapped value (#727).
            let joined = DartExpr::Binary {
                op: "??".to_owned(),
                left: Box::new(target),
                right: Box::new(value.clone()),
                pos: apos,
            };
            return self.lower_assign_stmt(name, None, &joined, apos, out_stmts);
        }
        let rhs_hint = self.expression_type_hint(value);
        let rhs =
            if op == Some("??") && matches!(value, DartExpr::Ident(n) if n == "defaultCompare") {
                default_compare_lambda(apos)
            } else {
                self.lower_expr(value)
            };
        let target_hint = self.expression_type_hint(&DartExpr::Ident(name.to_owned()));
        let bound = match op {
            Some("??") => {
                nullable::assign_if_null(Expr::Identifier(name.to_owned()), rhs, rhs_hint.as_ref())
            }
            Some(bin_op) => super::lower_forms::apply_compound_op(
                bin_op,
                target_hint.as_ref(),
                rhs_hint.as_ref(),
                self.checked_read(name, Expr::Identifier(name.to_owned())),
                rhs,
                apos,
            ),
            None => rhs,
        };
        self.mark_set(name);
        if let Some(Some(super::ast::DartType::Nullable(inner))) = self.bindings.get(name).cloned()
        {
            if op == Some("??") {
                drop(self.bindings.insert(name.to_owned(), Some(*inner)));
            } else if op.is_none()
                && let Some(new_ty) = rhs_hint
                && !matches!(new_ty, super::ast::DartType::Nullable(_))
            {
                drop(self.bindings.insert(name.to_owned(), Some(new_ty)));
            }
        } else if op.is_none()
            && let Some(new_ty @ super::ast::DartType::Nullable(_)) = rhs_hint
        {
            drop(self.bindings.insert(name.to_owned(), Some(new_ty)));
        }
        out_stmts.push(Stmt::Let {
            name: name.to_owned(),
            mutable: false,
            ty: None,
            value: bound,
            doc: None,
            position: Some(apos),
        });
        None
    }

    fn lower_list(
        &mut self,
        items: &[DartExpr],
        pos: Position,
        ty: Option<&super::ast::DartType>,
    ) -> Expr {
        let value = match ty {
            // A `List<double>` lists its int literals as doubles (#725).
            Some(super::ast::DartType::Named { args, .. }) if is_double_type(args.first()) => {
                let items: Vec<DartExpr> = items.iter().map(int_literal_as_double).collect();
                self.lower_list_elements(&items, pos)
            }
            _ => self.lower_list_elements(items, pos),
        };
        let Some(ty) = ty else { return value };
        let name = "__dartList".to_owned();
        finish_block(
            vec![Stmt::Let {
                name: name.clone(),
                mutable: false,
                ty: Some(super::synthetic_type(self.lower_type(ty))),
                value,
                doc: None,
                position: Some(pos),
            }],
            Some(Expr::Identifier(name)),
            pos,
        )
    }

    pub(super) fn lower_field(&mut self, target: &DartExpr, field: &str) -> Expr {
        if let Some(expr) = self.lower_stdlib_field(target, field) {
            return expr;
        }
        if let Some(expr) = self.lower_mutable_field_read(target, field) {
            return expr;
        }
        if let Some(expr) = self.lower_double_constant(target, field) {
            return expr;
        }
        if let DartExpr::Ident(name) = target
            && self.import_aliases.contains(name)
        {
            return Expr::Path(osprey_ast::SymbolPath::new([name.as_str(), field]));
        }
        if let DartExpr::Ident(name) = target
            && !self.bindings.contains_key(name)
            && (self.enum_names.contains(name)
                || self.static_modules.contains(name)
                || is_upper(name)
                || self.project.is_some_and(|p| p.classes.contains_key(name)))
        {
            if let Some(expr) = self.lower_static_cell_read(name, field) {
                return expr;
            }
            return self.lower_static_member_reference(name, field);
        }
        if let Some(expr) = self.lower_sealed_base_field_read(target, field) {
            return expr;
        }
        if let Some(expr) = self.lower_member_slot_read(target, field) {
            return expr;
        }
        if let Some(expr) = self.lower_inherited_widget_field(target, field) {
            return expr;
        }
        if let Some(expr) = self.lower_state_receiver_call(target, field, &[], Position::default())
        {
            return expr;
        }
        if self.project.is_some_and(|p| p.getters.contains(field))
            && !self.receiver_has_instance_field(target, field)
            && self.receiver_allows_getter_call(target, field)
        {
            return self.member_access(target, |this, recv| Expr::MethodCall {
                target: Box::new(recv),
                method: this.receiver_member(target, field),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            });
        }
        self.member_access(target, |this, recv| Expr::FieldAccess {
            target: Box::new(recv),
            field: this.receiver_member(target, field),
        })
    }

    /// A member access on `target`. A receiver whose evaluation raises never
    /// reaches the access, so the raise stands for the whole expression (#755).
    fn member_access(
        &mut self,
        target: &DartExpr,
        access: impl FnOnce(&mut Self, Expr) -> Expr,
    ) -> Expr {
        let receiver = if matches!(target, DartExpr::Ident(n) if n == "this") {
            Expr::Identifier("this".to_owned())
        } else {
            self.lower_expr(target)
        };
        if nullable::is_raise(&receiver) {
            receiver
        } else {
            access(self, receiver)
        }
    }

    fn lower_inherited_widget_field(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        let owner = self.expression_type_hint(target)?;
        let super::ast::DartType::Named { name, .. } = super::ast::DartType::non_nullable(&owner)
        else {
            return None;
        };
        let project = self.project?;
        if super::hierarchy::widget_subclass_kind(project, name)
            != Some(super::hierarchy::WidgetKind::Inherited)
        {
            return None;
        }
        if !project
            .inherited_fields(name)
            .iter()
            .any(|f| f.name == field)
        {
            return None;
        }
        let fields_ty = format!("{name}_Fields");
        let lowered_target = self.lower_expr(target);
        self.raises_null_check = true;
        let binder = "__dart#inh";
        let payload_pat = nullable::some_pat(Pattern::TypeAnnotated {
            name: binder.to_owned(),
            ty: osprey_ast::TypeExpr::named(fields_ty),
        });
        let scope_pat = Pattern::Constructor {
            name: "InheritedScope".to_owned(),
            fields: vec!["typeName".to_owned(), "data".to_owned(), "child".to_owned()],
            sub_patterns: vec![Pattern::Wildcard, payload_pat, Pattern::Wildcard],
        };
        Some(super::lower_forms::match_or_default(
            lowered_target,
            scope_pat,
            super::lower_forms::field_access_ident(binder, field),
            super::lower_forms::unfilled_call(),
        ))
    }

    /// Lower `receiver.member(...)` or `receiver.getter` on a `ChangeNotifier`
    /// subclass lowered via `state.rs` (whose methods take no `this` parameter).
    fn lower_state_receiver_call(
        &mut self,
        target: &DartExpr,
        member: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let owner = self.expression_type_hint(target)?;
        let super::ast::DartType::Named { name, .. } = super::ast::DartType::non_nullable(&owner)
        else {
            return None;
        };
        let (_, cls) = self.project?.classes.get(name)?;
        drop(super::state::state_base(cls)?);
        let found = cls
            .methods
            .iter()
            .find(|m| !m.is_static && m.name == member && m.body.is_some())?;
        if args.is_empty() && !found.is_getter && !found.params.is_empty() {
            return None;
        }
        let target_file = self.project?.classes.get(name)?.0;
        let multi_state = self.project.is_some_and(|p| {
            p.classes
                .values()
                .filter(|(f, c)| *f == target_file && super::state::state_base(c).is_some())
                .count()
                > 1
        });
        let fn_name = if multi_state {
            format!("{name}_{member}")
        } else {
            member.to_owned()
        };
        let recv = self.lower_expr(target);
        let key = format!("{name}#{member}");
        let (pos_args, named_args) = self.lower_static_call_args(&key, args);
        let call = Expr::Call {
            function: Box::new(Expr::Identifier(fn_name)),
            arguments: pos_args,
            named_arguments: named_args,
        };
        Some(Expr::Block {
            statements: vec![Stmt::Let {
                name: "_".to_owned(),
                mutable: false,
                ty: None,
                value: recv,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(call)),
            position: Some(pos),
        })
    }

    fn receiver_allows_getter_call(&self, target: &DartExpr, field: &str) -> bool {
        let Some(project) = self.project else {
            return false;
        };
        if self.expression_type_hint(target).is_some() {
            return true;
        }
        !project
            .classes
            .values()
            .any(|(_, cls)| cls.fields.iter().any(|f| !f.is_static && f.name == field))
    }

    fn receiver_has_instance_field(&self, target: &DartExpr, field: &str) -> bool {
        let Some(owner) = self.expression_type_hint(target) else {
            return false;
        };
        let super::ast::DartType::Named { name, .. } = super::ast::DartType::non_nullable(&owner)
        else {
            return false;
        };
        let Some(project) = self.project else {
            return false;
        };
        if let Some(root) = project.vtable_family(name)
            && let Some(vbase) = project.vtable_bases.get(&root)
            && vbase.methods.iter().any(|m| m.name == field)
        {
            return false;
        }
        project
            .instantiated_ancestors(name)
            .into_iter()
            .any(|(cls, _)| cls.fields.iter().any(|f| !f.is_static && f.name == field))
    }

    pub(super) fn lower_static_member_reference(&self, owner: &str, member: &str) -> Expr {
        let name = enum_variant_name(owner, member);
        if self.local_top_getters.contains(&name)
            || self
                .project
                .is_some_and(|index| index.top_getters.contains(&name))
        {
            Expr::Call {
                function: Box::new(Expr::Identifier(name)),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else {
            Expr::Identifier(name)
        }
    }

    fn lower_static_call_args(
        &mut self,
        key: &str,
        args: &[DartArg],
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        self.lower_static_call_args_with(key, args, |value| value)
    }

    pub(super) fn lower_args_against_params(
        &mut self,
        params: &[(String, bool, Option<DartExpr>, Option<super::ast::DartType>)],
        args: &[DartArg],
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        self.lower_args_against_params_with(params, args, |value| value)
    }

    pub(super) fn lower_static_call_args_with(
        &mut self,
        key: &str,
        args: &[DartArg],
        bind: impl FnMut(Expr) -> Expr,
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        let Some(sig) = self.project.and_then(|p| p.static_sigs.get(key)).cloned() else {
            return self.lower_args(args);
        };
        self.lower_args_against_params_with(&sig.params, args, bind)
    }

    fn lower_args_against_params_with(
        &mut self,
        params: &[(String, bool, Option<DartExpr>, Option<super::ast::DartType>)],
        args: &[DartArg],
        mut bind: impl FnMut(Expr) -> Expr,
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        let mut by_name: std::collections::BTreeMap<String, Expr> =
            std::collections::BTreeMap::new();
        let mut pos_idx = 0;
        for arg in args {
            let (pname, is_double, param_ty) = if let Some(n) = &arg.name {
                let found = params.iter().find(|(pn, _, _, _)| pn == n);
                (
                    n.clone(),
                    found.is_some_and(|(_, d, _, _)| *d),
                    found.and_then(|(_, _, _, t)| t.clone()),
                )
            } else if let Some((pn, dbl, _, ty)) = params.get(pos_idx) {
                pos_idx += 1;
                (pn.clone(), *dbl, ty.clone())
            } else {
                pos_idx += 1;
                (format!("_{pos_idx}"), false, None)
            };
            let raw = if is_double {
                self.lower_numeric_arg(&arg.value, true)
            } else {
                self.lower_typed_value(&arg.value, param_ty.as_ref())
            };
            let val = bind(raw);
            drop(by_name.insert(pname, val));
        }
        let mut ordered = Vec::with_capacity(params.len());
        for (pname, is_double, default, param_ty) in params {
            if let Some(val) = by_name.remove(pname) {
                ordered.push(val);
            } else if let Some(def) = default {
                let val = self.lower_default_arg(def, *is_double, param_ty.as_ref());
                ordered.push(val);
            }
        }
        (ordered, Vec::new())
    }

    fn lower_default_arg(
        &mut self,
        def: &DartExpr,
        is_double: bool,
        param_ty: Option<&super::ast::DartType>,
    ) -> Expr {
        if let DartExpr::Field { target, field } = def
            && let DartExpr::Ident(owner) = target.as_ref()
            && let Some(project) = self.project
            && let Some(ns) = project.class_namespaces.get(owner)
            && self.namespace.as_deref() != Some(ns.as_str())
        {
            let member = enum_variant_name(owner, field);
            let path = Expr::Path(osprey_ast::SymbolPath::new([
                ns.as_str(),
                "Library",
                member.as_str(),
            ]));
            let value = if project.top_getters.contains(&member) {
                Expr::Call {
                    function: Box::new(path),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                }
            } else {
                path
            };
            return if matches!(param_ty, Some(super::ast::DartType::Nullable(_))) {
                nullable::some_expr(value)
            } else {
                value
            };
        }
        if is_double {
            self.lower_numeric_arg(def, true)
        } else {
            self.lower_typed_value(def, param_ty)
        }
    }

    /// Wrap each positional argument a top-level function expects as a
    /// `Matcher` but that is not one already.
    fn wrap_matcher_args(&mut self, name: &str, args: &[DartArg], pos_args: &mut [Expr]) {
        let is_matcher = |t: &super::ast::DartType| matches!(t, super::ast::DartType::Named { name, .. } if name == "Matcher");
        let Some(param_tys) = self
            .project
            .and_then(|p| p.top_fn_params.get(name))
            .cloned()
        else {
            return;
        };
        let positional = args.iter().filter(|arg| arg.name.is_none());
        for (pos_i, arg) in positional.enumerate() {
            let expects_matcher = param_tys
                .get(pos_i)
                .and_then(Option::as_ref)
                .is_some_and(is_matcher);
            if !expects_matcher
                || self
                    .expression_type_hint(&arg.value)
                    .is_some_and(|t| is_matcher(&t))
            {
                continue;
            }
            if let Some(slot) = pos_args.get_mut(pos_i) {
                let raw = std::mem::replace(slot, unit_expr());
                *slot = Expr::Call {
                    function: Box::new(Expr::Identifier(MATCHER_WRAPPER.to_owned())),
                    arguments: vec![raw],
                    named_arguments: Vec::new(),
                };
            }
        }
    }

    /// `Name(field: value, …)` for an upper-case name: a type constructor
    /// with every field named.
    fn lower_named_type_literal(
        &mut self,
        name: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
    ) -> Option<Expr> {
        if !is_upper(name) || args.is_empty() || args.iter().any(|a| a.name.is_none()) {
            return None;
        }
        // `TonalSpot(source: 21)` may call a capitalised top-level function
        // or a closure, not build a record (#736).
        let is_function = self.bindings.contains_key(name)
            || self.project.is_some_and(|p| {
                p.top_fn_params.contains_key(name) || p.top_fn_returns.contains_key(name)
            });
        if is_function {
            return None;
        }
        let tag = self.runtime_tag_assignment(name);
        let fields = args
            .iter()
            .filter_map(|a| {
                a.name.as_ref().map(|n| FieldAssignment {
                    name: n.clone(),
                    value: self.lower_expr(&a.value),
                })
            })
            .chain(tag)
            .collect();
        let targs = self.clamped_ctor_type_args(name, type_args);
        Some(Expr::TypeConstructor {
            name: name.to_owned(),
            type_args: targs,
            fields,
        })
    }

    /// A fold's combining lambda, its accumulator typed by the initial value
    /// and its item by the list, so a `T?` accumulator stays a `T?`.
    pub(super) fn lower_fold_combine(
        &mut self,
        combine: &DartExpr,
        init: Option<super::ast::DartType>,
        elem: Option<super::ast::DartType>,
    ) -> Expr {
        let Some(acc) = init.filter(|_| matches!(combine, DartExpr::Lambda { .. })) else {
            return self.lower_expr(combine);
        };
        let pos = Position::default();
        let expected = super::ast::DartType::Function {
            params: vec![
                acc.clone(),
                elem.unwrap_or_else(|| super::lower_context::named_dart_type("dynamic", pos)),
            ],
            ret: Box::new(acc),
            pos,
        };
        self.lower_typed_value(combine, Some(&expected))
    }

    fn lower_call(
        &mut self,
        callee: &DartExpr,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        if matches!(callee, DartExpr::Ident(name) if name == "attempt" && !self.bindings.contains_key(name))
        {
            return self.lower_attempt(args, pos);
        }
        if let Some(call) = self.lower_dart_print(callee, args) {
            return call;
        }
        if let Some(call) = self.lower_witness_factory_call(callee, type_args, args, pos) {
            return call;
        }
        if let Some(call) = self.lower_self_call(callee, type_args, args, pos) {
            return call;
        }
        if let Some(call) = self.lower_math_call(callee, args, pos) {
            return call;
        }
        if let DartExpr::Field { target, field } = callee {
            return self.lower_field_call(target, field, type_args, args, pos);
        }
        if let (DartExpr::Ident(name), [list, init, combine]) = (callee, args)
            && name == "foldList"
            && !self.bindings.contains_key(name)
        {
            let elem = self
                .expression_type_hint(&list.value)
                .and_then(|ty| super::stdlib_methods::list_element_of(&ty).cloned());
            let init_hint = self.expression_type_hint(&init.value);
            let lowered = vec![
                self.lower_expr(&list.value),
                self.lower_expr(&init.value),
                self.lower_fold_combine(&combine.value, init_hint, elem),
            ];
            return super::lower_forms::positional_call("foldList", lowered);
        }
        if let DartExpr::Ident(name) = callee
            && let Some(expr) = self.lower_ident_call(name, type_args, args, pos)
        {
            return expr;
        }
        let (mut pos_args, named_args) = if let DartExpr::Ident(name) = callee {
            self.lower_static_call_args(name, args)
        } else {
            self.lower_args(args)
        };
        if let DartExpr::Ident(name) = callee {
            self.wrap_matcher_args(name, args, &mut pos_args);
        }
        let lowered_callee = self.lower_expr(callee);
        let func = self.apply_type_args(lowered_callee, type_args, pos);
        Expr::Call {
            function: Box::new(func),
            arguments: pos_args,
            named_arguments: named_args,
        }
    }

    fn lower_attempt(&mut self, args: &[DartArg], pos: Position) -> Expr {
        if let [DartArg { name: None, value }] = args {
            crate::desugar::arithmetic_attempt(self.lower_expr(value), pos)
        } else {
            self.errors.push(crate::SyntaxError {
                message: crate::desugar::ATTEMPT_ARITY_MESSAGE.to_owned(),
                position: pos,
            });
            unit_expr()
        }
    }

    fn lower_field_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        if let DartExpr::Ident(prefix) = target
            && self.import_aliases.contains(prefix)
        {
            let (pos_args, named_args) = self.lower_static_call_args(field, args);
            let func = self.apply_type_args(
                Expr::Path(osprey_ast::SymbolPath::new([prefix.as_str(), field])),
                type_args,
                pos,
            );
            return Expr::Call {
                function: Box::new(func),
                arguments: pos_args,
                named_arguments: named_args,
            };
        }
        if let DartExpr::Ident(name) = target
            && !self.bindings.contains_key(name)
            && (self.static_modules.contains(name)
                || is_upper(name)
                || self.project.is_some_and(|p| p.classes.contains_key(name)))
            && let Some(expr) = self.lower_core_static_call(name, field, type_args, args, pos)
        {
            return expr;
        }
        if type_args.is_empty()
            && let Some(expr) = self.lower_mutable_list_call(target, field, args)
        {
            return expr;
        }
        if let Some(expr) = self.lower_erased_list_cast_call(target, field, type_args, args, pos) {
            return expr;
        }
        if let Some(expr) = self.lower_stdlib_call(target, field, args, pos) {
            return expr;
        }
        if matches!(
            field,
            "dependOnInheritedWidgetOfExactType"
                | "getElementForInheritedWidgetOfExactType"
                | "findAncestorWidgetOfExactType"
                | "findAncestorStateOfType"
        ) && args.is_empty()
        {
            let type_name = type_args
                .first()
                .and_then(|t| match super::ast::DartType::non_nullable(t) {
                    super::ast::DartType::Named { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            return Expr::MethodCall {
                target: Box::new(self.lower_expr(target)),
                method: self.receiver_member(target, field),
                arguments: vec![Expr::Str(type_name)],
                named_arguments: Vec::new(),
            };
        }
        if let DartExpr::Ident(name) = target
            && let Some(expr) = self.lower_static_owner_call(name, field, type_args, args, pos)
        {
            return expr;
        }
        if let Some(expr) = self.lower_state_receiver_call(target, field, args, pos) {
            return expr;
        }
        if let Some(expr) = self.lower_member_slot_call(target, field, args, pos) {
            return expr;
        }
        if let Some(owner_ty) = self.expression_type_hint(target)
            && let super::ast::DartType::Named {
                name: owner_name, ..
            } = super::ast::DartType::non_nullable(&owner_ty)
            && self.project.is_some_and(|p| {
                p.instantiated_ancestors(owner_name)
                    .into_iter()
                    .any(|(cls, _)| {
                        cls.methods
                            .iter()
                            .any(|m| !m.is_static && m.is_getter && m.name == field)
                    })
            })
        {
            let func = self.lower_field(target, field);
            let (pos_args, named_args) = self.lower_args(args);
            return Expr::Call {
                function: Box::new(func),
                arguments: pos_args,
                named_arguments: named_args,
            };
        }
        self.lower_instance_method_call(target, field, type_args, args, pos)
    }

    fn lower_instance_method_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        if let Some((root, method)) = self.family_generic_method(target, field) {
            return self.lower_generic_vtable_call(target, &root, &method, type_args, args, pos);
        }
        self.member_access(target, |this, receiver| {
            let (pos_args, named_args) = this.lower_method_call_args(target, field, args, pos);
            let method = this.receiver_member(target, field);
            if type_args.is_empty() {
                return Expr::MethodCall {
                    target: Box::new(receiver),
                    method,
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            // `o.m<T>(a)` keeps its explicit type arguments as `m<T>(o, a)`, the call a method call
            // stands for, so the checker holds the arguments to them.
            let function = this.apply_type_args(Expr::Identifier(method), type_args, pos);
            Expr::Call {
                function: Box::new(function),
                arguments: std::iter::once(receiver).chain(pos_args).collect(),
                named_arguments: named_args,
            }
        })
    }

    fn lower_erased_list_cast_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let [elem_ty] = type_args else {
            return None;
        };
        if field != "cast" || !args.is_empty() {
            return None;
        }
        let hint = self.expression_type_hint(target)?;
        if !matches!(
            super::ast::DartType::non_nullable(&hint),
            super::ast::DartType::Named { name, args, .. }
                if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
        ) {
            return None;
        }
        let src_nullable = matches!(hint, super::ast::DartType::Nullable(_));
        let mut list_te = osprey_ast::TypeExpr::named("List");
        list_te.generic_params = vec![self.lower_type(elem_ty)];
        let typed_pat = Pattern::TypeAnnotated {
            name: "__dart#castl".to_owned(),
            ty: list_te,
        };
        let value = self.lower_expr(target);
        Some(nullable::match_maybe_some(
            src_nullable,
            value,
            typed_pat,
            Expr::Identifier("__dart#castl".to_owned()),
            Expr::List(Vec::new(), Some(pos)),
        ))
    }

    fn lower_static_owner_call(
        &mut self,
        name: &str,
        field: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        if name == "super"
            && let Some(expr) = self.lower_state_super_call(field, pos)
        {
            return Some(expr);
        }
        if name == "super" && field == "debugFillProperties" {
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(unit_expr());
        }
        if self.bindings.contains_key(name)
            || !(self.static_modules.contains(name)
                || is_upper(name)
                || self.project.is_some_and(|p| p.classes.contains_key(name)))
        {
            return None;
        }
        if type_args.is_empty()
            && let Some(value) = self
                .lower_forwarding_factory(name, field, args, pos)
                .or_else(|| self.lower_direct_named_ctor(name, field, args, pos))
        {
            return Some(value);
        }
        let key = format!("{name}_{field}");
        let (pos_args, named_args) = self.lower_static_call_args(&key, args);
        let mut func = Expr::Identifier(key);
        let expected_targs = self
            .project
            .and_then(|p| p.classes.get(name))
            .and_then(|(_, cls)| {
                cls.methods
                    .iter()
                    .find(|m| m.is_static && m.name == field)
                    .map(|m| m.type_params.len())
            });
        let limit = expected_targs.unwrap_or(type_args.len());
        if limit > 0 && !type_args.is_empty() {
            let targs = type_args
                .iter()
                .take(limit)
                .map(|t| self.lower_type(t))
                .collect();
            func = Expr::TypeApply {
                function: Box::new(func),
                type_args: targs,
                position: Some(pos),
            };
        }
        Some(Expr::Call {
            function: Box::new(func),
            arguments: pos_args,
            named_arguments: named_args,
        })
    }

    fn lower_ident_call(
        &mut self,
        name: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        if !self.bindings.contains_key(name)
            && let Some(class) = self.class_scope
            && class
                .methods
                .iter()
                .any(|m| !m.is_static && m.is_getter && m.name == name)
        {
            let func = self.lower_ident(name);
            let (pos_args, named_args) = self.lower_args(args);
            return Some(Expr::Call {
                function: Box::new(func),
                arguments: pos_args,
                named_arguments: named_args,
            });
        }
        if self.state_effect.is_some()
            && self.multi_state_file
            && !self.bindings.contains_key(name)
            && let Some(class) = self.class_scope
            && class
                .methods
                .iter()
                .any(|m| !m.is_static && m.name == name && m.body.is_some())
        {
            let key = format!("{}#{name}", class.name);
            let (pos_args, named_args) = self.lower_static_call_args(&key, args);
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier(format!("{}_{name}", class.name))),
                arguments: pos_args,
                named_arguments: named_args,
            });
        }
        if !self.bindings.contains_key(name)
            && let Some(class) = self.class_scope
            && class.methods.iter().any(|m| m.is_static && m.name == name)
        {
            let key = format!("{}_{name}", class.name);
            let (pos_args, named_args) = self.lower_static_call_args(&key, args);
            let func = self.apply_type_args(Expr::Identifier(key), type_args, pos);
            return Some(Expr::Call {
                function: Box::new(func),
                arguments: pos_args,
                named_arguments: named_args,
            });
        }
        if !self.is_mutable_class(name)
            && self.project.is_some_and(|p| p.factory_ctors.contains(name))
        {
            let key = format!("{name}_new");
            let (pos_args, named_args) = self.lower_static_call_args(&key, args);
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier(key)),
                arguments: pos_args,
                named_arguments: named_args,
            });
        }
        if let Some(expr) = self.lower_core_ctor_call(name, type_args, args, pos) {
            return Some(expr);
        }
        if let Some(expr) = self.lower_initialized_call(name, args, pos) {
            return Some(expr);
        }
        if name == "setState"
            && let Some(expr) = self.lower_set_state(args, pos)
        {
            return Some(expr);
        }
        if name == "notifyListeners"
            && let Some(expr) = self.lower_notify_listeners(pos)
        {
            return Some(expr);
        }
        if self.project.is_some_and(|p| {
            p.vtable_bases.contains_key("Listenable")
                && p.classes.get(name).is_some_and(|(_, c)| {
                    super::state::state_base(c).is_some_and(|b| b.widget_type().is_none())
                })
        }) {
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier(format!("{name}_new"))),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            });
        }
        if let Some(expr) = self.lower_subclass_ctor_call(name, type_args, args, pos) {
            return Some(expr);
        }
        if type_args.is_empty()
            && let Some(expr) = self.lower_mutable_ctor_call(name, args)
        {
            return Some(expr);
        }
        if let Some(ctor) = self.ctors.get(name).cloned() {
            return Some(self.lower_ctor_call(name, type_args, args, &ctor, pos));
        }
        self.lower_named_type_literal(name, type_args, args)
    }

    fn apply_type_args(
        &self,
        func: Expr,
        type_args: &[super::ast::DartType],
        pos: Position,
    ) -> Expr {
        if type_args.is_empty() {
            return func;
        }
        let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
        Expr::TypeApply {
            function: Box::new(func),
            type_args: targs,
            position: Some(pos),
        }
    }

    /// [FLAVOR-DART-CONSTRUCTOR-TEAR-OFF] Make a callable without constructing a value.
    fn lower_constructor_tear_off(&mut self, target: &DartExpr, pos: Position) -> Expr {
        let DartExpr::Ident(name) = target else {
            return self.unlowered("prefixed constructor tear-offs", pos);
        };
        let Some(params) = self.constructor_tear_off_params(name) else {
            return self.unlowered(
                "constructor tear-offs with initializers or unsupported signatures",
                pos,
            );
        };
        let arguments: Vec<_> = params
            .iter()
            .map(|parameter| DartArg {
                name: None,
                value: DartExpr::Ident(parameter.name.clone()),
            })
            .collect();
        let body = self.lower_call(target, &[], &arguments, pos);
        Expr::Lambda {
            parameters: params,
            return_type: None,
            body: Box::new(body),
            position: Some(pos),
        }
    }

    fn constructor_tear_off_params(&self, name: &str) -> Option<Vec<osprey_ast::Parameter>> {
        let (_, class) = self.project?.classes.get(name)?;
        let ctor = class.unnamed_constructor()?;
        if ctor.params.iter().any(|param| param.is_optional) {
            return None;
        }
        if self.project?.initialized_constructor(name).is_none()
            && (class.is_abstract
                || class.superclass.is_some()
                || ctor.is_factory
                || !class.type_params.is_empty()
                || !ctor.initializers.is_empty()
                || ctor.body.is_some()
                || ctor.redirect.is_some()
                || ctor
                    .params
                    .iter()
                    .any(|p| p.is_named || p.is_optional || !p.initializes_field()))
        {
            return None;
        }
        Some(
            ctor.params
                .iter()
                .enumerate()
                .map(|(index, param)| osprey_ast::Parameter {
                    name: format!("__dart#ctorArg{index}"),
                    ty: param
                        .ty
                        .as_ref()
                        .map(|ty| super::synthetic_type(self.lower_type(ty))),
                    inline_constraint: false,
                })
                .collect(),
        )
    }

    fn lower_ctor_call(
        &mut self,
        name: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        ctor: &super::lower::CtorSig,
        pos: Position,
    ) -> Expr {
        let rename_map = self.simple_init_renames(name);
        let mut fields = Vec::new();
        let mut pos_idx = 0;
        for arg in args {
            let raw_name = super::lower_forms::arg_key(arg, &ctor.positional, &mut pos_idx);
            let field_name = rename_map.get(&raw_name).cloned().unwrap_or(raw_name);
            fields.push(FieldAssignment {
                value: self.lower_direct_field_arg(name, &field_name, &arg.value),
                name: field_name,
            });
        }
        for (def_name, def_expr) in &ctor.defaults {
            let field_name = rename_map
                .get(def_name)
                .cloned()
                .unwrap_or_else(|| def_name.clone());
            if !fields.iter().any(|f| f.name == field_name) {
                fields.push(FieldAssignment {
                    value: self.lower_direct_field_arg(name, &field_name, def_expr),
                    name: field_name,
                });
            }
        }
        let given = self.fill_ctor_initializer_fields(name, &mut fields, pos);
        let targs = self.clamped_ctor_type_args(name, type_args);
        let record = self.ordered_direct_construction(name, targs, fields, pos);
        let built = self.run_constructor_body(name, None, record);
        finish_block(given, Some(built), pos)
    }

    /// Give every field the constructor's initializer list sets its value. The
    /// statements returned hold what the arguments made, for a list that reads them.
    fn fill_ctor_initializer_fields(
        &mut self,
        name: &str,
        fields: &mut Vec<FieldAssignment>,
        pos: Position,
    ) -> Vec<Stmt> {
        let Some((_, cls)) = self.project.and_then(|p| p.classes.get(name)).cloned() else {
            return Vec::new();
        };
        let Some(ctor) = cls.unnamed_constructor() else {
            return Vec::new();
        };
        let missing: Vec<(String, DartExpr)> = ctor
            .initializers
            .iter()
            .filter_map(super::lower_init::field_initializer)
            .filter(|(f, _)| !fields.iter().any(|a| a.name == *f))
            .map(|(f, e)| (f.to_owned(), e.clone()))
            .collect();
        let mut given = Vec::new();
        for (field_name, init_expr) in missing {
            let val = if let DartExpr::Ident(param) = &init_expr {
                fields.iter().find(|f| f.name == *param).map_or_else(
                    || self.lower_direct_field_arg(name, &field_name, &init_expr),
                    |f| f.value.clone(),
                )
            } else if super::lower_init::is_simple_const_init(&init_expr) {
                self.lower_direct_field_arg(name, &field_name, &init_expr)
            } else {
                self.capture_fields(fields, pos, &mut given);
                self.computed_field_initializer(&cls, ctor, &field_name, &init_expr, fields, pos)
            };
            fields.push(FieldAssignment {
                name: field_name,
                value: val,
            });
        }
        given
    }

    pub(super) fn ctor_default_for_type(
        &mut self,
        ty: Option<&super::ast::DartType>,
        pos: Position,
    ) -> Expr {
        self.default_expr_for_type(ty, Some(pos), false, nullable::null_expr())
    }

    fn clamped_ctor_type_args(
        &self,
        name: &str,
        type_args: &[super::ast::DartType],
    ) -> Vec<osprey_ast::TypeExpr> {
        if type_args.is_empty() {
            return Vec::new();
        }
        let arity = self.project.and_then(|p| {
            let (_, cls) = p.classes.get(name)?;
            if let Some(base) = super::lower::superclass_name(cls)
                && let Some((_, base_cls)) = p.classes.get(&base)
                && (base_cls.is_sealed || base_cls.is_abstract)
                && !p.vtable_bases.contains_key(&base)
            {
                return Some(base_cls.type_params.len());
            }
            Some(cls.type_params.len())
        });
        let limit = arity.unwrap_or(type_args.len());
        type_args
            .iter()
            .take(limit)
            .map(|t| self.lower_type(t))
            .collect()
    }

    fn simple_init_renames(&self, name: &str) -> std::collections::BTreeMap<String, String> {
        let mut out = std::collections::BTreeMap::new();
        let Some((_, cls)) = self.project.and_then(|p| p.classes.get(name)) else {
            return out;
        };
        let Some(ctor) = cls.unnamed_constructor() else {
            return out;
        };
        for init in &ctor.initializers {
            if let Some((field, DartExpr::Ident(param))) =
                super::lower_init::field_initializer(init)
                && field != param
            {
                drop(out.insert(param.clone(), field.to_owned()));
            }
        }
        out
    }

    pub(super) fn lower_args(&mut self, args: &[DartArg]) -> (Vec<Expr>, Vec<NamedArgument>) {
        let mut pos_args = Vec::new();
        let mut named_args = Vec::new();
        for arg in args {
            let value = self.lower_expr(&arg.value);
            if let Some(name) = &arg.name {
                named_args.push(NamedArgument {
                    name: name.clone(),
                    value,
                });
            } else {
                pos_args.push(value);
            }
        }
        (pos_args, named_args)
    }

    pub(super) fn lower_pattern(
        &mut self,
        pattern: &DartPattern,
        context: Option<&str>,
    ) -> Pattern {
        match pattern {
            DartPattern::Wildcard => Pattern::Wildcard,
            DartPattern::Unlowered { construct, pos } => {
                Pattern::Literal(Box::new(self.unlowered(construct, *pos)))
            }
            DartPattern::Binding(name) => Pattern::Binding(name.clone()),
            DartPattern::TypedBinding { pos, .. } => Pattern::Literal(Box::new(self.unlowered(
                "a typed pattern without a matching declared slot type",
                *pos,
            ))),
            DartPattern::Record(slots) => osprey_ast::tuple_pattern(
                slots
                    .iter()
                    .map(|slot| self.lower_pattern(slot, None))
                    .collect(),
            ),
            DartPattern::Or(alternatives) => Pattern::Or(
                alternatives
                    .iter()
                    .map(|alternative| self.lower_pattern(alternative, context))
                    .collect(),
            ),
            DartPattern::Qualified(enum_name, variant) => Pattern::Constructor {
                name: enum_variant_name(enum_name, variant),
                fields: Vec::new(),
                sub_patterns: Vec::new(),
            },
            DartPattern::Variant { name, fields } => {
                let field_names = fields.iter().map(|(f, _)| f.clone()).collect();
                let sub_patterns = fields
                    .iter()
                    .map(|(_, b)| {
                        if b == "_" {
                            Pattern::Wildcard
                        } else {
                            Pattern::Binding(b.clone())
                        }
                    })
                    .collect();
                Pattern::Constructor {
                    name: name.clone(),
                    fields: field_names,
                    sub_patterns,
                }
            }
            DartPattern::Literal(expr) => {
                if matches!(expr, DartExpr::Null) {
                    return nullable::none_pat();
                }
                if let DartExpr::DotShorthand { member, pos } = expr {
                    if let Some(name) = context.filter(|name| self.enum_has_member(name, member)) {
                        return self.lower_pattern(
                            &DartPattern::Qualified(name.to_owned(), member.clone()),
                            None,
                        );
                    }
                    return Pattern::Literal(Box::new(
                        self.unlowered(
                            "dot shorthand pattern without a matching enum member",
                            *pos,
                        ),
                    ));
                }
                if let DartExpr::Ident(name) = expr {
                    if let Some(qualified) = self.enum_case(name) {
                        return self.lower_pattern(&qualified, None);
                    }
                    if is_upper(name) {
                        return Pattern::Constructor {
                            name: name.clone(),
                            fields: Vec::new(),
                            sub_patterns: Vec::new(),
                        };
                    }
                    return Pattern::Binding(name.clone());
                }
                Pattern::Literal(Box::new(self.lower_expr(expr)))
            }
        }
    }
}

fn bitwise_builtin(op: &str) -> Option<&'static str> {
    match op {
        "&" => Some("bitAnd"),
        "|" => Some("bitOr"),
        "^" => Some("bitXor"),
        _ => None,
    }
}

fn expression_statement(
    value: Expr,
    pos: Position,
    is_last: bool,
    statements: &mut Vec<Stmt>,
) -> Option<Expr> {
    if is_last {
        return Some(finish_block(std::mem::take(statements), Some(value), pos));
    }
    // Dart discards an expression statement's value, whatever its type.
    statements.push(Stmt::Let {
        name: "_".to_owned(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: Some(pos),
    });
    None
}

/// `this.name`, the member a bare `name` means inside its class.
fn this_field(name: &str) -> DartExpr {
    DartExpr::Field {
        target: Box::new(DartExpr::Ident("this".to_owned())),
        field: name.to_owned(),
    }
}

pub(super) fn finish_block(statements: Vec<Stmt>, value: Option<Expr>, pos: Position) -> Expr {
    if statements.is_empty()
        && let Some(v) = value
    {
        return v;
    }
    Expr::Block {
        statements,
        value: value.map(Box::new),
        position: Some(pos),
    }
}

pub(super) fn unit_expr() -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: None,
        position: None,
    }
}

fn is_upper(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

fn collect_and_operands<'a>(expr: &'a DartExpr, out: &mut Vec<&'a DartExpr>) {
    if let DartExpr::Binary {
        op, left, right, ..
    } = expr
        && op == "&&"
    {
        collect_and_operands(left, out);
        collect_and_operands(right, out);
    } else {
        out.push(expr);
    }
}

fn tag_matches_expr(tag: Expr, members: &[String]) -> Expr {
    let mut arms: Vec<MatchArm> = members
        .iter()
        .map(|name| MatchArm {
            pattern: Pattern::Literal(Box::new(Expr::Str(name.clone()))),
            body: Expr::Bool(true),
        })
        .collect();
    arms.push(MatchArm {
        pattern: Pattern::Wildcard,
        body: Expr::Bool(false),
    });
    Expr::Match {
        value: Box::new(tag),
        arms,
    }
}

fn default_compare_lambda(apos: Position) -> Expr {
    let a_ident = Expr::Identifier("__dart#ca".to_owned());
    let b_ident = Expr::Identifier("__dart#cb".to_owned());
    let body = Expr::Block {
        statements: vec![
            Stmt::Let {
                name: "__dart#ca1".to_owned(),
                mutable: false,
                ty: Some(osprey_ast::TypeExpr::named("any")),
                value: a_ident,
                doc: None,
                position: Some(apos),
            },
            Stmt::Let {
                name: "__dart#cb1".to_owned(),
                mutable: false,
                ty: Some(osprey_ast::TypeExpr::named("any")),
                value: b_ident,
                doc: None,
                position: Some(apos),
            },
        ],
        value: Some(Box::new(Expr::Call {
            function: Box::new(Expr::Identifier("defaultCompare".to_owned())),
            arguments: vec![
                nullable::some_expr(Expr::Identifier("__dart#ca1".to_owned())),
                nullable::some_expr(Expr::Identifier("__dart#cb1".to_owned())),
            ],
            named_arguments: Vec::new(),
        })),
        position: Some(apos),
    };
    Expr::Lambda {
        parameters: vec![
            osprey_ast::Parameter {
                name: "__dart#ca".to_owned(),
                ty: None,
                inline_constraint: false,
            },
            osprey_ast::Parameter {
                name: "__dart#cb".to_owned(),
                ty: None,
                inline_constraint: false,
            },
        ],
        return_type: None,
        body: Box::new(body),
        position: Some(apos),
    }
}

impl Lowerer<'_> {
    /// One operand of a binary operator: an int literal or `int` value facing
    /// a `double` operand widens to a double, as Dart's `num` operators do.
    fn lower_num_operand(
        &mut self,
        operand: &DartExpr,
        own: Option<&super::ast::DartType>,
        other: Option<&super::ast::DartType>,
    ) -> Expr {
        let faces_double = is_double_type(other);
        let is_int = matches!(
            own.map(super::ast::DartType::non_nullable),
            Some(super::ast::DartType::Named { name, .. }) if name == "int"
        );
        if faces_double && is_int && !matches!(operand, DartExpr::Int(_)) {
            return super::lower_forms::positional_call("toFloat", vec![self.lower_expr(operand)]);
        }
        self.lower_numeric_arg(operand, faces_double)
    }
}

/// A Dart callback's parameters are fixed by the function type it is passed
/// as, and Dart never flags one its body ignores, so an unread one takes the
/// conventional `_` prefix and is never an unused parameter (#746).
fn quiet_unread_params(
    params: Vec<osprey_ast::Parameter>,
    body: &Expr,
) -> Vec<osprey_ast::Parameter> {
    let mut read = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents(body, &mut read);
    params
        .into_iter()
        .map(|mut param| {
            if !param.name.starts_with('_') && !read.contains(&param.name) {
                param.name = format!("_{}", param.name);
            }
            param
        })
        .collect()
}

/// Whether a Dart static type is `double`.
pub(super) fn is_double_type(ty: Option<&super::ast::DartType>) -> bool {
    matches!(
        ty.map(super::ast::DartType::non_nullable),
        Some(super::ast::DartType::Named { name, .. }) if name == "double"
    )
}

/// An int literal (or its negation) as the double literal Dart reads it as.
fn int_literal_as_double(item: &DartExpr) -> DartExpr {
    match item {
        DartExpr::Int(n) => i32::try_from(*n)
            .map_or_else(|_| item.clone(), |exact| DartExpr::Float(f64::from(exact))),
        DartExpr::Unary { op, operand }
            if op == "-" && matches!(operand.as_ref(), DartExpr::Int(_)) =>
        {
            DartExpr::Unary {
                op: op.clone(),
                operand: Box::new(int_literal_as_double(operand)),
            }
        }
        other => other.clone(),
    }
}

/// Whether `expr` is a `List` or `Map` write whose Dart result is `void`.
fn is_void_collection_write(expr: &DartExpr) -> bool {
    matches!(expr, DartExpr::Call { callee, .. }
        if matches!(callee.as_ref(), DartExpr::Field { field, .. }
            if matches!(field.as_str(), "add" | "addAll" | "clear")))
}
