//! Lowering for cascades and for Dart syntax the frontend parses but cannot
//! lower yet: the latter is rejected with an explicit error, never run with
//! the construct silently dropped ([FLAVOR-DART-CST]).
use super::ast::{DartArg, DartExpr, DartInterpPart, DartPattern, DartStmt, DartSwitchArm, DartType};
use super::lower::Lowerer;
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, InterpolatedPart, MatchArm, Pattern, Position, Stmt};

/// The binder a cascade's receiver is held in while its sections run.
const CASCADE_BINDER: &str = "__cascade";

/// The binder a cast's value is checked at its target type in.
const CAST_BINDER: &str = "__cast";

impl Lowerer<'_> {
    /// [FLAVOR-DART-ASSERT] Check once and evaluate the diagnostic only on failure.
    pub(super) fn lower_assert(
        &mut self,
        condition: &DartExpr,
        message: Option<&DartExpr>,
    ) -> Expr {
        self.raises_null_check = true;
        let condition = self.lower_expr(condition);
        let failure = message.map_or_else(
            || nullable::raise_error("Failed assertion"),
            |message| {
                nullable::raise_string(Expr::InterpolatedStr(vec![
                    InterpolatedPart::Text("Failed assertion: ".to_owned()),
                    InterpolatedPart::Expr(self.lower_expr(message)),
                ]))
            },
        );
        crate::desugar::bool_match(condition, super::lower_expr::unit_expr(), failure)
    }

    /// [FLAVOR-DART-LIST-SPREAD] Group ordinary elements and concatenate in source order.
    pub(super) fn lower_list_elements(&mut self, items: &[DartExpr], pos: Position) -> Expr {
        let mut parts = Vec::new();
        let mut pending = Vec::new();
        for item in items {
            if let DartExpr::Spread {
                value, null_aware, ..
            } = item
            {
                flush_list_part(&mut parts, &mut pending, pos);
                let value = self.lower_expr(value);
                parts.push(if *null_aware {
                    crate::desugar::result_default(value, Expr::List(Vec::new(), Some(pos)))
                } else {
                    value
                });
            } else {
                pending.push(self.lower_expr(item));
            }
        }
        flush_list_part(&mut parts, &mut pending, pos);
        parts
            .into_iter()
            .reduce(concat_list_parts)
            .unwrap_or_else(|| Expr::List(Vec::new(), Some(pos)))
    }

    /// `target..method(args)`: call `method` on `target`, then yield `target`.
    pub(super) fn lower_cascade(
        &mut self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        let receiver = self.lower_expr(target);
        let (arguments, named_arguments) = self.lower_args(args);
        let binder = || Expr::Identifier(CASCADE_BINDER.to_owned());
        let bind = Stmt::Let {
            name: CASCADE_BINDER.to_owned(),
            mutable: false,
            ty: None,
            value: receiver,
            doc: None,
            position: Some(pos),
        };
        let call = Stmt::Let {
            name: "_".to_owned(),
            mutable: false,
            ty: None,
            value: Expr::MethodCall {
                target: Box::new(binder()),
                method: method.to_owned(),
                arguments,
                named_arguments,
            },
            doc: None,
            position: Some(pos),
        };
        Expr::Block {
            statements: vec![bind, call],
            value: Some(Box::new(binder())),
            position: Some(pos),
        }
    }

    /// `e as T` binds `e` at the declared type `T`: it compiles exactly when
    /// `e`'s static type is already `T`, where Dart's cast cannot fail, and is
    /// rejected otherwise until [FLAVOR-DART-RUNTIME-TYPE] lands.
    pub(super) fn lower_cast(&mut self, expr: &DartExpr, ty: &DartType, pos: Position) -> Expr {
        let value = self.lower_expr(expr);
        let bind = Stmt::Let {
            name: CAST_BINDER.to_owned(),
            mutable: false,
            ty: Some(self.lower_type(ty)),
            value,
            doc: None,
            position: Some(pos),
        };
        Expr::Block {
            statements: vec![bind],
            value: Some(Box::new(Expr::Identifier(CAST_BINDER.to_owned()))),
            position: Some(pos),
        }
    }

    /// `e is T` and `e is! T` over nominal vtable types ([FLAVOR-DART-RUNTIME-TYPE]).
    pub(super) fn lower_type_test(
        &mut self,
        expr: &DartExpr,
        op: &str,
        ty: &DartType,
        pos: Position,
    ) -> Expr {
        let value = self.lower_expr(expr);
        if let DartType::Named { name, args, .. } = ty {
            if args.is_empty() {
                if let Some(members) = self
                    .project
                    .and_then(|index| index.nominal_runtime_members(name))
                {
                    return super::lower_runtime_type::matches_runtime_type(
                        value,
                        members,
                        op == "is!",
                    );
                }
            }
        }
        let construct = format!(
            "`{op} {}` (needs [FLAVOR-DART-RUNTIME-TYPE])",
            self.type_string(ty)
        );
        self.unlowered(&construct, pos)
    }

    /// `target.member op= value` / `target[index] op= value`.
    pub(super) fn lower_member_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        if op.is_none() {
            if let DartExpr::Field {
                target: recv,
                field,
            } = target
            {
                if self.project.is_some_and(|p| p.setters.contains(field)) {
                    let recv_expr = self.lower_expr(recv);
                    let val_expr = self.lower_expr(value);
                    out_stmts.push(Stmt::Expr {
                        value: Expr::MethodCall {
                            target: Box::new(recv_expr),
                            method: format!("set_{field}"),
                            arguments: vec![val_expr],
                            named_arguments: Vec::new(),
                        },
                        doc: None,
                        position: Some(pos),
                    });
                    return None;
                }
            }
        }
        let _ = (self.lower_expr(target), self.lower_expr(value));
        let construct = format!("`{}=` on a field or index", op.unwrap_or(""));
        self.unlowered_stmt(&construct, pos)
    }

    /// A statement form lowering does not support yet.
    pub(super) fn unlowered_stmt(&mut self, construct: &str, pos: Position) -> Option<Expr> {
        let _ = self.unlowered(construct, pos);
        None
    }

    /// `{ … }` then `rest`, spliced into the enclosing body so the block's
    /// assignments stay visible after it; a block's own declarations would
    /// leak that way, so those are rejected.
    pub(super) fn lower_block_stmt(
        &mut self,
        inner: &[DartStmt],
        rest: &[DartStmt],
        pos: Position,
        out_stmts: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        if inner.iter().any(|s| matches!(s, DartStmt::Var(_))) {
            return self.unlowered_stmt("block statements that declare variables", pos);
        }
        let joined = [inner, rest].concat();
        Some(self.lower_stmts_into(&joined, std::mem::take(out_stmts), pos))
    }

    /// Reports `construct` at `pos` as not supported yet.
    pub(super) fn unlowered(&mut self, construct: &str, pos: Position) -> Expr {
        self.errors.push(crate::SyntaxError {
            message: format!("Dart flavor: {construct} is not supported yet"),
            position: pos,
        });
        super::lower_expr::unit_expr()
    }
}

fn flush_list_part(parts: &mut Vec<Expr>, pending: &mut Vec<Expr>, pos: Position) {
    if !pending.is_empty() {
        parts.push(Expr::List(std::mem::take(pending), Some(pos)));
    }
}

fn concat_list_parts(left: Expr, right: Expr) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier("listConcat".to_owned())),
        arguments: vec![left, right],
        named_arguments: Vec::new(),
    }
}

impl Lowerer<'_> {
    /// An argument to a `double` parameter: an integer literal is the double
    /// it denotes, as in Dart. Only literals a double holds exactly convert;
    /// any other value lowers unchanged and is checked by its type.
    pub(super) fn lower_numeric_arg(&mut self, value: &DartExpr, is_double: bool) -> Expr {
        match (value, is_double) {
            (DartExpr::Int(n), true) => match i32::try_from(*n) {
                Ok(exact) => Expr::Float(f64::from(exact)),
                Err(_) => self.lower_expr(value),
            },
            _ => self.lower_expr(value),
        }
    }
}

impl Lowerer<'_> {
    /// `'text $value ${expr}'`.
    pub(super) fn lower_interpolated(&mut self, parts: &[DartInterpPart]) -> Expr {
        let lowered = parts
            .iter()
            .map(|part| match part {
                DartInterpPart::Text(text) => InterpolatedPart::Text(text.clone()),
                DartInterpPart::Expr(expr) => InterpolatedPart::Expr(self.lower_expr(expr)),
            })
            .collect();
        Expr::InterpolatedStr(lowered)
    }

    /// A name: a `State` field read, an implicit `this.` field, a class used
    /// as a type literal (its name), or a plain identifier.
    pub(super) fn lower_ident(&mut self, name: &str) -> Expr {
        if let Some(read) = self.lower_state_read(name) {
            read
        } else if self.current_fields.contains(name) {
            Expr::FieldAccess {
                target: Box::new(Expr::Identifier("this".to_owned())),
                field: name.to_owned(),
            }
        } else if self.project.is_some_and(|p| p.classes.contains_key(name)) {
            Expr::Str(name.to_owned())
        } else {
            Expr::Identifier(name.to_owned())
        }
    }

    /// `switch (scrutinee) { pattern => body, … }` as an expression.
    pub(super) fn lower_switch_expr(
        &mut self,
        scrutinee: &DartExpr,
        arms: &[DartSwitchArm],
        pos: Position,
    ) -> Expr {
        let value = self.lower_expr(scrutinee);
        if arms.iter().any(|arm| arm.guard.is_some()) {
            return self.lower_guarded_switch(value, arms, pos);
        }
        let arms = arms
            .iter()
            .map(|arm| MatchArm {
                pattern: self.lower_pattern(&arm.pattern),
                body: self.lower_expr(&arm.body),
            })
            .collect();
        Expr::Match {
            value: Box::new(value),
            arms,
        }
    }

    fn lower_guarded_switch(&mut self, value: Expr, arms: &[DartSwitchArm], pos: Position) -> Expr {
        let Some((last, prefix)) = arms.split_last() else {
            return value;
        };
        if last.guard.is_some() || !irrefutable(&last.pattern) {
            return self.unlowered(
                "guarded switches without a final unconditional catch-all arm",
                pos,
            );
        }
        // `#` cannot appear inside a Dart identifier, so no source binder can shadow this name.
        let name = format!("__dart#switch{}:{}", pos.line, pos.column);
        let scrutinee = Expr::Identifier(name.clone());
        let mut tail = match_one(
            scrutinee.clone(),
            self.lower_pattern(&last.pattern),
            self.lower_expr(&last.body),
        );
        for arm in prefix.iter().rev() {
            let attempt = self.lower_guarded_arm(&scrutinee, arm);
            tail = crate::desugar::result_default(attempt, tail);
        }
        Expr::Block {
            statements: vec![Stmt::Let {
                name,
                mutable: false,
                ty: None,
                value,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(tail)),
            position: Some(pos),
        }
    }

    fn lower_guarded_arm(&mut self, scrutinee: &Expr, arm: &DartSwitchArm) -> Expr {
        let pattern = self.lower_pattern(&arm.pattern);
        let value = Expr::TypeConstructor {
            name: "Success".to_owned(),
            type_args: Vec::new(),
            fields: vec![FieldAssignment {
                name: "value".to_owned(),
                value: self.lower_expr(&arm.body),
            }],
        };
        let value = if let Some(guard) = &arm.guard {
            crate::desugar::bool_match(self.lower_expr(guard), value, nullable::null_expr())
        } else {
            value
        };
        let mut arms = vec![MatchArm { pattern, body: value }];
        if !irrefutable(&arm.pattern) {
            arms.push(MatchArm {
                pattern: Pattern::Wildcard,
                body: nullable::null_expr(),
            });
        }
        Expr::Match {
            value: Box::new(scrutinee.clone()),
            arms,
        }
    }
}

fn irrefutable(pattern: &DartPattern) -> bool {
    match pattern {
        DartPattern::Wildcard | DartPattern::Binding(_) => true,
        DartPattern::Or(alternatives) => alternatives.iter().any(irrefutable),
        _ => false,
    }
}

fn match_one(value: Expr, pattern: Pattern, body: Expr) -> Expr {
    Expr::Match {
        value: Box::new(value),
        arms: vec![MatchArm { pattern, body }],
    }
}
