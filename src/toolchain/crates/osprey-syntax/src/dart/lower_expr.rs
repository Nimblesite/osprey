//! Statement, expression, and pattern lowering for the Dart flavor frontend.
use super::ast::{DartArg, DartExpr, DartInterpPart, DartPattern, DartStmt, DartSwitchCase};
use super::lower::{enum_variant_name, Lowerer};
use super::nullable;
use osprey_ast::{
    Expr, FieldAssignment, InterpolatedPart, MapEntry, MatchArm, NamedArgument, Pattern, Position,
    Stmt,
};

impl Lowerer<'_> {
    pub(super) fn lower_block(&mut self, stmts: &[DartStmt], pos: Position) -> Expr {
        self.lower_stmts_tail(stmts, pos)
    }

    fn lower_stmts_tail(&mut self, stmts: &[DartStmt], pos: Position) -> Expr {
        let mut out_stmts = Vec::new();
        for (i, stmt) in stmts.iter().enumerate() {
            let is_last = i + 1 == stmts.len();
            let rest = stmts.get(i + 1..).unwrap_or(&[]);
            if let Some(done) = self.lower_one_stmt(stmt, is_last, rest, &mut out_stmts) {
                return done;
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
                pattern: self.lower_pattern(&c.pattern),
                body: self.lower_stmts_tail(&c.body, spos),
            })
            .collect();
        let matched = Expr::Match {
            value: Box::new(value),
            arms,
        };
        if is_last {
            return Some(finish_block(std::mem::take(out_stmts), Some(matched), spos));
        }
        out_stmts.push(Stmt::Expr {
            value: matched,
            doc: None,
            position: Some(spos),
        });
        None
    }

    fn lower_one_stmt(
        &mut self,
        stmt: &DartStmt,
        is_last: bool,
        rest: &[DartStmt],
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        match stmt {
            DartStmt::Var(var) => {
                let value = self.lower_expr(&var.init);
                out_stmts.push(Stmt::Let {
                    name: var.name.clone(),
                    mutable: false,
                    ty: var.ty.as_ref().map(|t| self.lower_type(t)),
                    value,
                    doc: None,
                    position: Some(var.pos),
                });
                None
            }
            DartStmt::Assign {
                name,
                op,
                value,
                pos: apos,
            } => {
                if let Some(stmt) = self.lower_state_assign(name, op.as_deref(), value, *apos) {
                    out_stmts.push(stmt);
                    return None;
                }
                let rhs = self.lower_expr(value);
                let bound = match op {
                    Some(bin_op) => Expr::Binary {
                        op: bin_op.clone(),
                        left: Box::new(Expr::Identifier(name.clone())),
                        right: Box::new(rhs),
                        position: Some(*apos),
                    },
                    None => rhs,
                };
                out_stmts.push(Stmt::Let {
                    name: name.clone(),
                    mutable: false,
                    ty: None,
                    value: bound,
                    doc: None,
                    position: Some(*apos),
                });
                None
            }
            DartStmt::Return(expr, rpos) => {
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
                if is_last {
                    return Some(finish_block(
                        std::mem::take(out_stmts),
                        Some(lowered),
                        *epos,
                    ));
                }
                out_stmts.push(Stmt::Expr {
                    value: lowered,
                    doc: None,
                    position: Some(*epos),
                });
                None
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
        let c = self.lower_expr(cond);
        let t = self.lower_stmts_tail(then_branch, ipos);
        let e = if let Some(el) = else_branch {
            self.lower_stmts_tail(el, ipos)
        } else if !is_last && ends_in_return(then_branch) {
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

    pub(super) fn lower_expr(&mut self, expr: &DartExpr) -> Expr {
        match expr {
            DartExpr::Int(n) => Expr::Integer(*n),
            DartExpr::Float(f) => Expr::Float(*f),
            DartExpr::Bool(b) => Expr::Bool(*b),
            DartExpr::Null => nullable::null_expr(),
            DartExpr::Str(s) => Expr::Str(s.clone()),
            DartExpr::Interpolated(parts) => {
                let lowered = parts
                    .iter()
                    .map(|p| match p {
                        DartInterpPart::Text(t) => InterpolatedPart::Text(t.clone()),
                        DartInterpPart::Expr(e) => InterpolatedPart::Expr(self.lower_expr(e)),
                    })
                    .collect();
                Expr::InterpolatedStr(lowered)
            }
            DartExpr::Ident(name) => {
                if let Some(read) = self.lower_state_read(name) {
                    read
                } else if self.current_fields.contains(name) {
                    Expr::FieldAccess {
                        target: Box::new(Expr::Identifier("this".to_owned())),
                        field: name.clone(),
                    }
                } else {
                    Expr::Identifier(name.clone())
                }
            }
            DartExpr::List(items, pos, ty) => self.lower_list(items, *pos, ty.as_ref()),
            DartExpr::Map(entries) => {
                let lowered = entries
                    .iter()
                    .map(|(k, v)| MapEntry {
                        key: self.lower_expr(k),
                        value: self.lower_expr(v),
                    })
                    .collect();
                Expr::Map(lowered)
            }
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
            DartExpr::NullCheck(inner) => {
                self.raises_null_check = true;
                nullable::null_check(self.lower_expr(inner))
            }
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => self.lower_null_aware(target, binder, rest),
            DartExpr::Index { target, index } => Expr::Index {
                target: Box::new(self.lower_expr(target)),
                index: Box::new(self.lower_expr(index)),
            },
            DartExpr::Call {
                callee,
                type_args,
                args,
                pos,
            } => self.lower_call(callee, type_args, args, *pos),
            DartExpr::Lambda { params, body, pos } => {
                let lowered_params = params.iter().map(|p| self.lower_param(p)).collect();
                let lowered_body = self.lower_fn_body(body, false);
                Expr::Lambda {
                    parameters: lowered_params,
                    return_type: None,
                    body: Box::new(lowered_body),
                    position: Some(*pos),
                }
            }
            DartExpr::SwitchExpr { scrutinee, arms } => {
                let value = self.lower_expr(scrutinee);
                let lowered_arms = arms
                    .iter()
                    .map(|(pat, body)| MatchArm {
                        pattern: self.lower_pattern(pat),
                        body: self.lower_expr(body),
                    })
                    .collect();
                Expr::Match {
                    value: Box::new(value),
                    arms: lowered_arms,
                }
            }
        }
    }

    /// `target?.rest` ([FLAVOR-DART-NULLABLE]).
    fn lower_null_aware(&mut self, target: &DartExpr, binder: &str, rest: &DartExpr) -> Expr {
        self.lifts_nullable = true;
        let target = self.lower_expr(target);
        nullable::null_aware(target, binder, self.lower_expr(rest))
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
        let mut branch = |expr: &DartExpr, lift: bool| {
            let lowered = self.lower_expr(expr);
            if lift {
                nullable::lift(lowered)
            } else {
                lowered
            }
        };
        let (then_value, else_value) = (branch(then_expr, lift_then), branch(else_expr, lift_else));
        bool_match(self.lower_expr(cond), then_value, else_value)
    }

    /// `==`/`!=` against `null` test presence, `??` falls back on absence
    /// ([FLAVOR-DART-NULLABLE]); every other operator stays a binary.
    fn lower_binary(&mut self, op: &str, left: &DartExpr, right: &DartExpr, pos: Position) -> Expr {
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

    fn lower_list(
        &mut self,
        items: &[DartExpr],
        pos: Position,
        ty: Option<&super::ast::DartType>,
    ) -> Expr {
        let value = Expr::List(
            items.iter().map(|i| self.lower_expr(i)).collect(),
            Some(pos),
        );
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

    fn lower_field(&mut self, target: &DartExpr, field: &str) -> Expr {
        if let DartExpr::Ident(name) = target {
            if self.enum_names.contains(name)
                || self.static_modules.contains(name)
                || is_upper(name)
            {
                return Expr::Identifier(enum_variant_name(name, field));
            }
        }
        Expr::FieldAccess {
            target: Box::new(self.lower_expr(target)),
            field: field.to_owned(),
        }
    }

    fn lower_call(
        &mut self,
        callee: &DartExpr,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        if let (DartExpr::Field { target, field }, []) = (callee, type_args) {
            if let DartExpr::Ident(name) = target.as_ref() {
                if self.static_modules.contains(name) || is_upper(name) {
                    let (pos_args, named_args) = self.lower_args(args);
                    return Expr::Call {
                        function: Box::new(Expr::Identifier(format!("{name}_{field}"))),
                        arguments: pos_args,
                        named_arguments: named_args,
                    };
                }
            }
            let (pos_args, named_args) = self.lower_args(args);
            return Expr::MethodCall {
                target: Box::new(self.lower_expr(target)),
                method: field.clone(),
                arguments: pos_args,
                named_arguments: named_args,
            };
        }

        if let DartExpr::Ident(name) = callee {
            if name == "setState" {
                if let Some(expr) = self.lower_set_state(args, pos) {
                    return expr;
                }
            }
            if name == "notifyListeners" {
                if let Some(expr) = self.lower_notify_listeners(pos) {
                    return expr;
                }
            }
            if let Some(expr) = self.lower_subclass_ctor_call(name, args) {
                return expr;
            }
            if let Some(ctor) = self.ctors.get(name) {
                let positional_names = ctor.positional.clone();
                let defaults = ctor.defaults.clone();
                return self.lower_ctor_call(name, type_args, args, &positional_names, &defaults);
            }
            if is_upper(name) && args.iter().all(|a| a.name.is_some()) && !args.is_empty() {
                let fields = args
                    .iter()
                    .filter_map(|a| {
                        a.name.as_ref().map(|n| FieldAssignment {
                            name: n.clone(),
                            value: self.lower_expr(&a.value),
                        })
                    })
                    .collect();
                let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
                return Expr::TypeConstructor {
                    name: name.clone(),
                    type_args: targs,
                    fields,
                };
            }
        }

        let (pos_args, named_args) = self.lower_args(args);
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

    fn lower_ctor_call(
        &mut self,
        name: &str,
        type_args: &[super::ast::DartType],
        args: &[DartArg],
        positional_names: &[String],
        defaults: &[(String, DartExpr)],
    ) -> Expr {
        let mut fields = Vec::new();
        let mut pos_idx = 0;
        for arg in args {
            let field_name = if let Some(n) = &arg.name {
                n.clone()
            } else if let Some(n) = positional_names.get(pos_idx) {
                pos_idx += 1;
                n.clone()
            } else {
                pos_idx += 1;
                format!("_{pos_idx}")
            };
            fields.push(FieldAssignment {
                name: field_name,
                value: self.lower_expr(&arg.value),
            });
        }
        for (def_name, def_expr) in defaults {
            if !fields.iter().any(|f| f.name == *def_name) {
                fields.push(FieldAssignment {
                    name: def_name.clone(),
                    value: self.lower_expr(def_expr),
                });
            }
        }
        let targs = type_args.iter().map(|t| self.lower_type(t)).collect();
        Expr::TypeConstructor {
            name: name.to_owned(),
            type_args: targs,
            fields,
        }
    }

    fn lower_args(&mut self, args: &[DartArg]) -> (Vec<Expr>, Vec<NamedArgument>) {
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

    fn lower_pattern(&mut self, pattern: &DartPattern) -> Pattern {
        match pattern {
            DartPattern::Wildcard => Pattern::Wildcard,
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
                if let DartExpr::Ident(name) = expr {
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

fn finish_block(statements: Vec<Stmt>, value: Option<Expr>, pos: Position) -> Expr {
    if statements.is_empty() {
        if let Some(v) = value {
            return v;
        }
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

fn unit_expr() -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: None,
        position: None,
    }
}

fn ends_in_return(stmts: &[DartStmt]) -> bool {
    matches!(stmts.last(), Some(DartStmt::Return(..)))
}

fn is_upper(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}
