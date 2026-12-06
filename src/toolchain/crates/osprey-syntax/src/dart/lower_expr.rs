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
            DartStmt::Try(t) => Some(t.pos),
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
            DartStmt::Try(t) => Some(self.unlowered("a `try` statement", t.pos)),
            DartStmt::Rethrow(pos) => {
                let value = self.lower_rethrow(*pos);
                Some(value)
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
            DartStmt::Vars(variables) => {
                for variable in variables {
                    self.lower_local(variable, out_stmts);
                }
                None
            }
            DartStmt::Assign {
                name,
                op,
                value,
                pos: apos,
            } => self.lower_assign_stmt(name, op.as_deref(), value, *apos, out_stmts),
            DartStmt::Return(expr, rpos) => {
                if self.returns_void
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
            DartStmt::Expr(expr, epos) => {
                let lowered = self.lower_expr(expr);
                let is_discarded_result = matches!(expr, DartExpr::NullAware { .. })
                    || matches!(
                        self.expression_type_hint(expr),
                        Some(super::ast::DartType::Nullable(_))
                    )
                    || matches!(
                        expr,
                        DartExpr::Call { callee, .. }
                            if matches!(callee.as_ref(), DartExpr::Ident(n) if n == "runZonedGuarded")
                                || matches!(
                                    callee.as_ref(),
                                    DartExpr::Field { field, .. }
                                        if matches!(
                                            field.as_str(),
                                            "remove" | "invokeMethod" | "invokeListMethod" | "invokeMapMethod"
                                        )
                                )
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
                                pattern: Pattern::Wildcard,
                                body: unit_expr(),
                            },
                        ],
                    }
                } else {
                    lowered
                };
                expression_statement(val, *epos, is_last && !self.returns_void, out_stmts)
            }
        }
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
                Some(bool_match(c, t, tail)),
                ipos,
            ));
        } else {
            unit_expr()
        };
        let matched = bool_match(c, t, e);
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
                let bound = match op {
                    Some(bin_op) => super::lower_forms::apply_compound_op(
                        bin_op,
                        Expr::Identifier(name.clone()),
                        rhs,
                        pos,
                    ),
                    None => rhs,
                };
                if postfix {
                    self.synth_seq = self.synth_seq.saturating_add(1);
                    let old = format!("__dart#post_{}", self.synth_seq);
                    if let Some(pending) = self.pending_stmts.as_mut() {
                        pending.push(Stmt::Let {
                            name: old.clone(),
                            mutable: false,
                            ty: None,
                            value: Expr::Identifier(name.clone()),
                            doc: None,
                            position: Some(pos),
                        });
                        pending.push(Stmt::Let {
                            name: name.clone(),
                            mutable: false,
                            ty: None,
                            value: bound,
                            doc: None,
                            position: Some(pos),
                        });
                    }
                    return Expr::Identifier(old);
                }
                if let Some(pending) = self.pending_stmts.as_mut() {
                    pending.push(Stmt::Let {
                        name: name.clone(),
                        mutable: false,
                        ty: None,
                        value: bound,
                        doc: None,
                        position: Some(pos),
                    });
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
        if let Some(expr) = self.lower_static_cell_assign(target, op, value, postfix, pos) {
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

    fn lower_lambda(
        &mut self,
        params: &[super::ast::DartParam],
        body: &super::ast::DartFnBody,
        returns_nullable: bool,
        pos: Position,
    ) -> Expr {
        let lowered_params = params.iter().map(|p| self.lower_param(p)).collect();
        let previous = self.install_parameter_types(params);
        let prev_pending = self.pending_stmts.take();
        let prev_void = std::mem::replace(&mut self.returns_void, false);
        let prev_double = std::mem::replace(&mut self.returns_double, false);
        let lowered_body = self.lower_fn_body(body, returns_nullable);
        self.returns_double = prev_double;
        self.returns_void = prev_void;
        self.pending_stmts = prev_pending;
        self.bindings = previous;
        Expr::Lambda {
            parameters: lowered_params,
            return_type: None,
            body: Box::new(lowered_body),
            position: Some(pos),
        }
    }

    pub(super) fn lower_expr(&mut self, expr: &DartExpr) -> Expr {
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
            DartExpr::Map(entries) => self.lower_map(entries),
            DartExpr::Unary { op, operand } if op == "~" => Expr::Call {
                function: Box::new(Expr::Identifier("bitNot".to_owned())),
                arguments: vec![self.lower_expr(operand)],
                named_arguments: Vec::new(),
            },
            DartExpr::Unary { op, operand } => Expr::Unary {
                op: op.clone(),
                operand: Box::new(self.lower_expr(operand)),
            },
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
            DartExpr::Lambda { params, body, pos } => self.lower_lambda(params, body, false, *pos),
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
        self.lifts_nullable = true;
        let inner_ty = self.expression_type_hint(target).map(|ty| match ty {
            super::ast::DartType::Nullable(inner) => *inner,
            other => other,
        });
        let target = self.lower_expr(target);
        let prev = self.bindings.insert(binder.to_owned(), inner_ty);
        let lowered_rest = self.lower_expr(rest);
        match prev {
            Some(old) => drop(self.bindings.insert(binder.to_owned(), old)),
            None => drop(self.bindings.remove(binder)),
        }
        nullable::null_aware(target, binder, lowered_rest)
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
        let (lift_then, lift_else) = nullable::null_branches(then_expr, else_expr);
        self.lifts_nullable |= lift_then || lift_else;
        let lifted = |this: &mut Self, expr: &DartExpr| {
            let lift = if std::ptr::eq(expr, then_expr) {
                lift_then
            } else {
                lift_else
            };
            let lowered = this.lower_expr(expr);
            if lift {
                nullable::lift(lowered)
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
            let lowered = self.lower_numeric_arg(expr, coerce_double);
            self.pending_stmts = saved_pending;
            if lift {
                nullable::lift(lowered)
            } else {
                lowered
            }
        };
        let (then_value, else_value) = (
            branch(then_expr, lift_then, else_is_double),
            branch(else_expr, lift_else, then_is_double),
        );
        bool_match(self.lower_expr(cond), then_value, else_value)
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
            return Some(bool_match(lhs, Expr::Bool(true), rhs));
        }
        if let DartExpr::Binary {
            op,
            left: nl,
            right: nr,
            ..
        } = left
            && op == "=="
        {
            let tested = match (nl.as_ref(), nr.as_ref()) {
                (DartExpr::Ident(n), DartExpr::Null) => Some((n.as_str(), nl.as_ref())),
                (DartExpr::Null, DartExpr::Ident(n)) => Some((n.as_str(), nr.as_ref())),
                _ => None,
            };
            if let Some((name, expr)) = tested
                && let Some(Some(super::ast::DartType::Nullable(inner))) =
                    self.bindings.get(name).cloned()
            {
                let value = self.lower_expr(expr);
                let binder = "__dart#orn";
                let rhs = self.with_promoted(name, &inner, |this| this.lower_expr(right));
                let bound_rhs = Expr::Block {
                    statements: vec![Stmt::Let {
                        name: name.to_owned(),
                        mutable: false,
                        ty: None,
                        value: Expr::Identifier(binder.to_owned()),
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(rhs)),
                    position: Some(pos),
                };
                return Some(Expr::Match {
                    value: Box::new(value),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Constructor {
                                name: "Success".to_owned(),
                                fields: vec![binder.to_owned()],
                                sub_patterns: Vec::new(),
                            },
                            body: bound_rhs,
                        },
                        MatchArm {
                            pattern: Pattern::Wildcard,
                            body: Expr::Bool(true),
                        },
                    ],
                });
            }
        }
        None
    }

    fn lower_and_chain(&mut self, left: &DartExpr, right: &DartExpr, pos: Position) -> Option<Expr> {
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
                        .unwrap_or_else(|| Expr::Bool(true))
                });
                return Some(bool_match(lhs, rhs, Expr::Bool(false)));
            }
            if let Some((arm_ty, src_nullable, members)) = self.erased_and_promotion(expr, ty) {
                let value = self.lower_expr(expr);
                let binder = format!("__dart#andp{}", operands.len());
                let rhs = self.with_promoted(name, ty, |this| {
                    this.lower_and_operands(rest, pos, true)
                        .unwrap_or_else(|| Expr::Bool(true))
                });
                let bound_rhs = Expr::Block {
                    statements: vec![Stmt::Let {
                        name: name.clone(),
                        mutable: false,
                        ty: None,
                        value: Expr::Identifier(binder.clone()),
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(rhs)),
                    position: Some(pos),
                };
                let arm_body = if let Some(members) = members.filter(|m| !m.is_empty()) {
                    let tag_check = tag_matches_expr(
                        Expr::FieldAccess {
                            target: Box::new(Expr::Identifier(binder.clone())),
                            field: super::lower_runtime_type::TYPE_NAME.to_owned(),
                        },
                        &members,
                    );
                    bool_match(tag_check, bound_rhs, Expr::Bool(false))
                } else {
                    bound_rhs
                };
                let inner_pat = Pattern::TypeAnnotated {
                    name: binder,
                    ty: arm_ty,
                };
                let pattern = if src_nullable {
                    Pattern::Constructor {
                        name: "Success".to_owned(),
                        fields: vec!["value".to_owned()],
                        sub_patterns: vec![inner_pat],
                    }
                } else {
                    inner_pat
                };
                return Some(Expr::Match {
                    value: Box::new(value),
                    arms: vec![
                        MatchArm {
                            pattern,
                            body: arm_body,
                        },
                        MatchArm {
                            pattern: Pattern::Wildcard,
                            body: Expr::Bool(false),
                        },
                    ],
                });
            }
        }
        if let DartExpr::Binary {
            op,
            left: nl,
            right: nr,
            ..
        } = first
            && op == "!="
        {
            let tested = match (nl.as_ref(), nr.as_ref()) {
                (DartExpr::Ident(n), DartExpr::Null) => Some((n.as_str(), nl.as_ref())),
                (DartExpr::Null, DartExpr::Ident(n)) => Some((n.as_str(), nr.as_ref())),
                _ => None,
            };
            if let Some((name, expr)) = tested
                && let Some(Some(super::ast::DartType::Nullable(inner))) =
                    self.bindings.get(name).cloned()
            {
                let value = self.lower_expr(expr);
                let binder = format!("__dart#andn{}", operands.len());
                let rhs = self.with_promoted(name, &inner, |this| {
                    this.lower_and_operands(rest, pos, true)
                        .unwrap_or_else(|| Expr::Bool(true))
                });
                let bound_rhs = Expr::Block {
                    statements: vec![Stmt::Let {
                        name: name.to_owned(),
                        mutable: false,
                        ty: None,
                        value: Expr::Identifier(binder.clone()),
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(rhs)),
                    position: Some(pos),
                };
                return Some(Expr::Match {
                    value: Box::new(value),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Constructor {
                                name: "Success".to_owned(),
                                fields: vec![binder],
                                sub_patterns: Vec::new(),
                            },
                            body: bound_rhs,
                        },
                        MatchArm {
                            pattern: Pattern::Wildcard,
                            body: Expr::Bool(false),
                        },
                    ],
                });
            }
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
                crate::desugar::result_default(self.lower_expr(left), self.lower_expr(right))
            }
            None => Expr::Binary {
                op: op.to_owned(),
                left: Box::new(self.lower_expr(left)),
                right: Box::new(self.lower_expr(right)),
                position: Some(pos),
            },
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
        if self.current_fields.contains(name) && !self.bindings.contains_key(name) {
            // An implicit `this.name = value` writes the field; it never
            // declares a local that shadows it.
            let field = DartExpr::Field {
                target: Box::new(DartExpr::Ident("this".to_owned())),
                field: name.to_owned(),
            };
            return self.lower_member_assign(&field, op, value, apos, out_stmts);
        }
        let rhs_hint = self.expression_type_hint(value);
        let rhs = if op == Some("??")
            && matches!(value, DartExpr::Ident(n) if n == "defaultCompare")
        {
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
                        super::imperative::returned(Expr::Identifier("__dart#ca1".to_owned())),
                        super::imperative::returned(Expr::Identifier("__dart#cb1".to_owned())),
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
        } else {
            self.lower_expr(value)
        };
        let bound = match op {
            Some("??") => crate::desugar::result_default(Expr::Identifier(name.to_owned()), rhs),
            Some(bin_op) => Expr::Binary {
                op: bin_op.to_owned(),
                left: Box::new(Expr::Identifier(name.to_owned())),
                right: Box::new(rhs),
                position: Some(apos),
            },
            None => rhs,
        };
        if let Some(Some(super::ast::DartType::Nullable(inner))) =
            self.bindings.get(name).cloned()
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
        let value = self.lower_list_elements(items, pos);
        let Some(ty) = ty else { return value };
        let name = "__dartList".to_owned();
        finish_block(
            vec![Stmt::Let {
                name: name.clone(),
                mutable: false,
                ty: Some(self.lower_type(ty)),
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
            let recv = if matches!(target, DartExpr::Ident(n) if n == "this") {
                Expr::Identifier("this".to_owned())
            } else {
                self.lower_expr(target)
            };
            return Expr::MethodCall {
                target: Box::new(recv),
                method: self.receiver_member(target, field),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            };
        }
        let recv = if matches!(target, DartExpr::Ident(n) if n == "this") {
            Expr::Identifier("this".to_owned())
        } else {
            self.lower_expr(target)
        };
        Expr::FieldAccess {
            target: Box::new(recv),
            field: self.receiver_member(target, field),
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
        let payload_pat = Pattern::Constructor {
            name: "Success".to_owned(),
            fields: vec!["value".to_owned()],
            sub_patterns: vec![Pattern::TypeAnnotated {
                name: binder.to_owned(),
                ty: osprey_ast::TypeExpr::named(fields_ty),
            }],
        };
        Some(Expr::Match {
            value: Box::new(lowered_target),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: "InheritedScope".to_owned(),
                        fields: vec![
                            "typeName".to_owned(),
                            "data".to_owned(),
                            "child".to_owned(),
                        ],
                        sub_patterns: vec![
                            Pattern::Wildcard,
                            payload_pat,
                            Pattern::Wildcard,
                        ],
                    },
                    body: Expr::FieldAccess {
                        target: Box::new(Expr::Identifier(binder.to_owned())),
                        field: field.to_owned(),
                    },
                },
                MatchArm {
                    pattern: Pattern::Wildcard,
                    body: Expr::Call {
                        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                            nullable::UNFILLED_PATH,
                        ))),
                        arguments: Vec::new(),
                        named_arguments: Vec::new(),
                    },
                },
            ],
        })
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
        if super::state::state_base(cls).is_none() {
            return None;
        }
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
        !project.classes.values().any(|(_, cls)| {
            cls.fields
                .iter()
                .any(|f| !f.is_static && f.name == field)
        })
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
        params: &[(
            String,
            bool,
            Option<DartExpr>,
            Option<super::ast::DartType>,
        )],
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
        params: &[(
            String,
            bool,
            Option<DartExpr>,
            Option<super::ast::DartType>,
        )],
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
        for (pname, is_double, default, _) in params {
            if let Some(val) = by_name.remove(pname) {
                ordered.push(val);
            } else if let Some(def) = default {
                let val = self.lower_default_arg(def, *is_double);
                ordered.push(val);
            }
        }
        (ordered, Vec::new())
    }

    fn lower_default_arg(&mut self, def: &DartExpr, is_double: bool) -> Expr {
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
            if project.top_getters.contains(&member) {
                return Expr::Call {
                    function: Box::new(path),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                };
            }
            return path;
        }
        self.lower_numeric_arg(def, is_double)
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

    fn lower_call(
        &mut self,
        callee: &DartExpr,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        if let Some(call) = self.lower_witness_factory_call(callee, type_args, args, pos) {
            return call;
        }
        if let Some(call) = self.lower_self_call(callee, type_args, args, pos) {
            return call;
        }
        if let DartExpr::Field { target, field } = callee {
            if let DartExpr::Ident(prefix) = target.as_ref()
                && self.import_aliases.contains(prefix)
            {
                let (pos_args, named_args) = self.lower_static_call_args(field, args);
                let mut func = Expr::Path(osprey_ast::SymbolPath::new([prefix.as_str(), field]));
                if !type_args.is_empty() {
                    let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
                    func = Expr::TypeApply {
                        function: Box::new(func),
                        type_args: targs,
                        position: Some(pos),
                    };
                }
                return Expr::Call {
                    function: Box::new(func),
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            if let DartExpr::Ident(name) = target.as_ref()
                && !self.bindings.contains_key(name)
                && (self.static_modules.contains(name)
                    || is_upper(name)
                    || self.project.is_some_and(|p| p.classes.contains_key(name)))
                && let Some(expr) =
                    self.lower_core_static_call(name, field, type_args, args, pos)
            {
                return expr;
            }
            if type_args.is_empty()
                && let Some(expr) = self.lower_mutable_list_call(target, field, args)
            {
                return expr;
            }
            if field == "cast" && args.is_empty() && type_args.len() == 1 {
                if let Some(hint) = self.expression_type_hint(target)
                    && matches!(
                        super::ast::DartType::non_nullable(&hint),
                        super::ast::DartType::Named { name, args, .. }
                            if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
                    )
                {
                    let src_nullable = matches!(hint, super::ast::DartType::Nullable(_));
                    let mut list_te = osprey_ast::TypeExpr::named("List");
                    list_te.generic_params = vec![self.lower_type(&type_args[0])];
                    let typed_pat = Pattern::TypeAnnotated {
                        name: "__dart#castl".to_owned(),
                        ty: list_te,
                    };
                    let pat = if src_nullable {
                        Pattern::Constructor {
                            name: "Success".to_owned(),
                            fields: vec!["value".to_owned()],
                            sub_patterns: vec![typed_pat],
                        }
                    } else {
                        typed_pat
                    };
                    return Expr::Match {
                        value: Box::new(self.lower_expr(target)),
                        arms: vec![
                            MatchArm {
                                pattern: pat,
                                body: Expr::Identifier("__dart#castl".to_owned()),
                            },
                            MatchArm {
                                pattern: Pattern::Wildcard,
                                body: Expr::List(Vec::new(), Some(pos)),
                            },
                        ],
                    };
                }
            }
            if let Some(expr) = self.lower_stdlib_call(target, field, args, pos) {
                return expr;
            }
            if matches!(
                field.as_str(),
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
            if let DartExpr::Ident(name) = target.as_ref() {
                if name == "super"
                    && let Some(expr) = self.lower_state_super_call(field, pos)
                {
                    return expr;
                }
                if name == "super" && field == "debugFillProperties" {
                    for arg in args {
                        drop(self.lower_expr(&arg.value));
                    }
                    return unit_expr();
                }
                if !self.bindings.contains_key(name)
                    && (self.static_modules.contains(name)
                        || is_upper(name)
                        || self.project.is_some_and(|p| p.classes.contains_key(name)))
                {
                    if type_args.is_empty()
                        && let Some(value) = self.lower_direct_named_ctor(name, field, args, pos)
                    {
                        return value;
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
                                .find(|m| m.is_static && m.name == *field)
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
                    return Expr::Call {
                        function: Box::new(func),
                        arguments: pos_args,
                        named_arguments: named_args,
                    };
                }
            }
            if let Some(expr) = self.lower_state_receiver_call(target, field, args, pos) {
                return expr;
            }
            if let Some(expr) = self.lower_member_slot_call(target, field, args, pos) {
                return expr;
            }
            if let Some(owner_ty) = self.expression_type_hint(target)
                && let super::ast::DartType::Named { name: owner_name, .. } =
                    super::ast::DartType::non_nullable(&owner_ty)
                && self.project.is_some_and(|p| {
                    p.instantiated_ancestors(owner_name)
                        .into_iter()
                        .any(|(cls, _)| {
                            cls.methods
                                .iter()
                                .any(|m| !m.is_static && m.is_getter && m.name == *field)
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
            let (pos_args, named_args) = self.lower_method_call_args(target, field, args, pos);
            return Expr::MethodCall {
                target: Box::new(self.lower_expr(target)),
                method: self.receiver_member(target, field),
                arguments: pos_args,
                named_arguments: named_args,
            };
        }

        if let DartExpr::Ident(name) = callee {
            if !self.bindings.contains_key(name)
                && let Some(class) = self.class_scope
                && class
                    .methods
                    .iter()
                    .any(|m| !m.is_static && m.is_getter && m.name == *name)
            {
                let func = self.lower_ident(name);
                let (pos_args, named_args) = self.lower_args(args);
                return Expr::Call {
                    function: Box::new(func),
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            if self.state_effect.is_some()
                && self.multi_state_file
                && !self.bindings.contains_key(name)
                && let Some(class) = self.class_scope
                && class
                    .methods
                    .iter()
                    .any(|m| !m.is_static && m.name == *name && m.body.is_some())
            {
                let key = format!("{}#{name}", class.name);
                let (pos_args, named_args) = self.lower_static_call_args(&key, args);
                return Expr::Call {
                    function: Box::new(Expr::Identifier(format!("{}_{name}", class.name))),
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            if !self.bindings.contains_key(name)
                && let Some(class) = self.class_scope
                && class
                    .methods
                    .iter()
                    .any(|m| m.is_static && m.name == *name)
            {
                let key = format!("{}_{name}", class.name);
                let (pos_args, named_args) = self.lower_static_call_args(&key, args);
                let mut func = Expr::Identifier(key);
                if !type_args.is_empty() {
                    let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
                    func = Expr::TypeApply {
                        function: Box::new(func),
                        type_args: targs,
                        position: Some(pos),
                    };
                }
                return Expr::Call {
                    function: Box::new(func),
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            if !self.is_mutable_class(name)
                && self
                    .project
                    .is_some_and(|p| p.factory_ctors.contains(name))
            {
                let key = format!("{name}_new");
                let (pos_args, named_args) = self.lower_static_call_args(&key, args);
                return Expr::Call {
                    function: Box::new(Expr::Identifier(key)),
                    arguments: pos_args,
                    named_arguments: named_args,
                };
            }
            if let Some(expr) = self.lower_core_ctor_call(name, type_args, args, pos) {
                return expr;
            }
            if let Some(expr) = self.lower_initialized_call(name, args, pos) {
                return expr;
            }
            if name == "setState"
                && let Some(expr) = self.lower_set_state(args, pos)
            {
                return expr;
            }
            if name == "notifyListeners"
                && let Some(expr) = self.lower_notify_listeners(pos)
            {
                return expr;
            }
            if self.project.is_some_and(|p| {
                p.vtable_bases.contains_key("Listenable")
                    && p.classes.get(name).is_some_and(|(_, c)| {
                        super::state::state_base(c).is_some_and(|b| b.widget_type().is_none())
                    })
            }) {
                return Expr::Call {
                    function: Box::new(Expr::Identifier(format!("{name}_new"))),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                };
            }
            if let Some(expr) = self.lower_subclass_ctor_call(name, type_args, args, pos) {
                return expr;
            }
            if type_args.is_empty()
                && let Some(expr) = self.lower_mutable_ctor_call(name, args)
            {
                return expr;
            }
            if let Some(ctor) = self.ctors.get(name).cloned() {
                return self.lower_ctor_call(name, type_args, args, &ctor, pos);
            }
            if let Some(literal) = self.lower_named_type_literal(name, type_args, args) {
                return literal;
            }
        }

        let (mut pos_args, named_args) = if let DartExpr::Ident(name) = callee {
            self.lower_static_call_args(name, args)
        } else {
            self.lower_args(args)
        };
        if let DartExpr::Ident(name) = callee {
            self.wrap_matcher_args(name, args, &mut pos_args);
        }
        let mut func = self.lower_expr(callee);
        if !type_args.is_empty() {
            let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
            func = Expr::TypeApply {
                function: Box::new(func),
                type_args: targs,
                position: Some(pos),
            };
        }
        Expr::Call {
            function: Box::new(func),
            arguments: pos_args,
            named_arguments: named_args,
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
                    ty: param.ty.as_ref().map(|ty| self.lower_type(ty)),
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
            let raw_name = if let Some(n) = &arg.name {
                n.clone()
            } else if let Some(n) = ctor.positional.get(pos_idx) {
                pos_idx += 1;
                n.clone()
            } else {
                pos_idx += 1;
                format!("_{pos_idx}")
            };
            let field_name = rename_map
                .get(&raw_name)
                .cloned()
                .unwrap_or(raw_name);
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
        self.fill_ctor_initializer_fields(name, &mut fields, pos);
        let targs = self.clamped_ctor_type_args(name, type_args);
        self.ordered_direct_construction(name, targs, fields, pos)
    }

    fn fill_ctor_initializer_fields(
        &mut self,
        name: &str,
        fields: &mut Vec<FieldAssignment>,
        pos: Position,
    ) {
        let Some((_, cls)) = self.project.and_then(|p| p.classes.get(name)).cloned() else {
            return;
        };
        let Some(ctor) = cls.unnamed_constructor() else {
            return;
        };
        let missing: Vec<(String, DartExpr)> = ctor
            .initializers
            .iter()
            .filter_map(super::lower_init::field_initializer)
            .filter(|(f, _)| !fields.iter().any(|a| a.name == *f))
            .map(|(f, e)| (f.to_owned(), e.clone()))
            .collect();
        for (field_name, init_expr) in missing {
            let val = match &init_expr {
                DartExpr::Ident(param) => fields
                    .iter()
                    .find(|f| f.name == *param)
                    .map(|f| f.value.clone())
                    .unwrap_or_else(|| self.lower_direct_field_arg(name, &field_name, &init_expr)),
                _ => {
                    let field_ty = cls
                        .fields
                        .iter()
                        .find(|f| !f.is_static && f.name == field_name)
                        .and_then(|f| f.ty.clone());
                    self.ctor_default_for_type(field_ty.as_ref(), pos)
                }
            };
            fields.push(FieldAssignment {
                name: field_name,
                value: val,
            });
        }
    }

    pub(super) fn ctor_default_for_type(
        &mut self,
        ty: Option<&super::ast::DartType>,
        pos: Position,
    ) -> Expr {
        match ty {
            Some(super::ast::DartType::Nullable(_)) => nullable::null_expr(),
            Some(super::ast::DartType::Named { name, .. }) => match name.as_str() {
                "int" => Expr::Integer(0),
                "double" | "num" => Expr::Float(0.0),
                "bool" => Expr::Bool(false),
                "String" => Expr::Str(String::new()),
                "List" | "Iterable" | "Set" => Expr::List(Vec::new(), Some(pos)),
                "Map" => Expr::Map(Vec::new()),
                _ => {
                    self.raises_null_check = true;
                    Expr::Call {
                        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                            nullable::UNFILLED_PATH,
                        ))),
                        arguments: Vec::new(),
                        named_arguments: Vec::new(),
                    }
                }
            },
            _ => nullable::null_expr(),
        }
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
            if let Some((field, DartExpr::Ident(param))) = super::lower_init::field_initializer(init)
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
                    return Pattern::Constructor {
                        name: "Error".to_owned(),
                        fields: Vec::new(),
                        sub_patterns: Vec::new(),
                    };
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

fn bool_match(cond: Expr, then_branch: Expr, else_branch: Expr) -> Expr {
    Expr::Match {
        value: Box::new(cond),
        arms: vec![
            MatchArm {
                pattern: Pattern::Literal(Box::new(Expr::Bool(true))),
                body: then_branch,
            },
            MatchArm {
                pattern: Pattern::Literal(Box::new(Expr::Bool(false))),
                body: else_branch,
            },
        ],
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
