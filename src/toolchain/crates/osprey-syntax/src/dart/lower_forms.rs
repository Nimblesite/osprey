//! Lowering for cascades and for Dart syntax the frontend parses but cannot
//! lower yet: the latter is rejected with an explicit error, never run with
//! the construct silently dropped ([FLAVOR-DART-CST]).
use super::ast::{DartExpr, DartInterpPart, DartPattern, DartStmt, DartSwitchArm, DartType};
use super::lower::Lowerer;
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, InterpolatedPart, MatchArm, Pattern, Position, Stmt};

/// The binder a cascade's receiver is held in while its sections run.
const CASCADE_BINDER: &str = "__dart#cascade";

impl Lowerer<'_> {
    pub(super) fn lower_index(&mut self, target: &DartExpr, index: &DartExpr, pos: Position) -> Expr {
        if let Some(call) = self.lower_index_operator(target, index, None) {
            return call;
        }
        let item_type = self.list_element_type(target).map(|ty| self.lower_type(ty));
        let target = self.lower_expr(target);
        let index = self.lower_expr(index);
        if let Some(ty) = item_type {
            self.raises_null_check = true;
            let lookup = Expr::Call {
                function: Box::new(Expr::Identifier("listGet".to_owned())),
                arguments: vec![target, index],
                named_arguments: Vec::new(),
            };
            return nullable::checked_value(lookup, "List index out of range", Some((ty, pos)));
        }
        Expr::Index { target: Box::new(target), index: Box::new(index) }
    }

    pub(super) fn lower_shift(
        &mut self,
        op: &str,
        left: &DartExpr,
        right: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let function = match op {
            "<<" => "shiftLeft",
            ">>" => "shiftRight",
            ">>>" => "shiftRightLogical",
            _ => return None,
        };
        let value = self.lower_expr(left);
        let count = self.lower_expr(right);
        if matches!(right, DartExpr::Int(amount) if *amount >= 0) {
            return Some(shift_call(function, vec![value, count]));
        }
        self.raises_null_check = true;
        Some(checked_shift(function, value, count, pos))
    }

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
            if let Some(part) = self.lower_list_part(item, pos) {
                flush_list_part(&mut parts, &mut pending, pos);
                parts.push(part);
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

    fn lower_list_part(&mut self, item: &DartExpr, pos: Position) -> Option<Expr> {
        match item {
            DartExpr::Spread {
                value, null_aware, ..
            } => {
                let value = self.lower_expr(value);
                Some(if *null_aware {
                    crate::desugar::result_default(value, Expr::List(Vec::new(), Some(pos)))
                } else {
                    value
                })
            }
            DartExpr::CollectionIf {
                condition,
                then_item,
                else_item,
                ..
            } => {
                let condition = self.lower_expr(condition);
                let yes = self.lower_list_branch(Some(then_item), pos);
                let no = self.lower_list_branch(else_item.as_deref(), pos);
                Some(crate::desugar::bool_match(condition, yes, no))
            }
            _ => None,
        }
    }

    fn lower_list_branch(&mut self, item: Option<&DartExpr>, pos: Position) -> Expr {
        match item {
            Some(item) => self
                .lower_list_part(item, pos)
                .unwrap_or_else(|| Expr::List(vec![self.lower_expr(item)], Some(pos))),
            None => Expr::List(Vec::new(), Some(pos)),
        }
    }

    /// Run read and call steps on a captured receiver in expression position.
    pub(super) fn lower_cascade(&mut self, expr: &DartExpr, pos: Position) -> Expr {
        let (receiver, steps) = cascade_steps(expr);
        for (section, section_pos) in steps.iter().rev() {
            if let DartExpr::Assign { target, op, .. } = section {
                let unsupported = cascade_assignment_diagnostic(target, op.as_deref(), true);
                return self.unlowered(unsupported, *section_pos);
            }
        }
        let ty = self.expression_type_hint(receiver);
        let mut statements = vec![Stmt::Let {
            name: CASCADE_BINDER.to_owned(),
            mutable: false,
            ty: ty.as_ref().map(|ty| self.lower_type(ty)),
            value: self.lower_expr(receiver),
            doc: None,
            position: Some(pos),
        }];
        let previous_type = self.bindings.insert(CASCADE_BINDER.to_owned(), ty);
        self.append_cascade_steps(CASCADE_BINDER, steps, &mut statements);
        if let Some(ty) = previous_type {
            let _ = self.bindings.insert(CASCADE_BINDER.to_owned(), ty);
        } else {
            let _ = self.bindings.remove(CASCADE_BINDER);
        }
        Expr::Block {
            statements,
            value: Some(Box::new(Expr::Identifier(CASCADE_BINDER.to_owned()))),
            position: Some(pos),
        }
    }

    /// Keep the allocated receiver in the enclosing block across setter calls.
    pub(super) fn lower_local(&mut self, var: &super::ast::DartVar, out: &mut Vec<Stmt>) {
        let Some(init) = var.init.as_ref() else {
            let _ = self.bindings.insert(var.name.clone(), var.ty.clone());
            return;
        };
        let (receiver, steps) = cascade_steps(init);
        let value = self.lower_typed_value(receiver, var.ty.as_ref());
        let (value, ty) = self.narrow_sealed_var(var.ty.as_ref(), value);
        let receiver_type = var.ty.clone().or_else(|| self.expression_type_hint(receiver));
        let _ = self.bindings.insert(var.name.clone(), receiver_type);
        out.push(Stmt::Let {
            name: var.name.clone(),
            mutable: false,
            ty,
            value,
            doc: None,
            position: Some(var.pos),
        });
        self.append_cascade_steps(&var.name, steps, out);
    }

    fn append_cascade_steps(
        &mut self,
        binder: &str,
        steps: Vec<(&DartExpr, Position)>,
        out: &mut Vec<Stmt>,
    ) {
        if steps.is_empty() {
            return;
        }
        let previous = self.cascade_receiver.replace(binder.to_owned());
        out.extend(
            steps
                .into_iter()
                .rev()
                .map(|(section, pos)| self.lower_cascade_section(section, pos)),
        );
        self.cascade_receiver = previous;
    }

    fn lower_cascade_section(&mut self, section: &DartExpr, pos: Position) -> Stmt {
        if let DartExpr::Assign {
            target, op, value, ..
        } = section
        {
            let value = self
                .lower_simple_assignment(target, op.as_deref(), value)
                .unwrap_or_else(|| {
                    self.unlowered(cascade_assignment_diagnostic(target, op.as_deref(), false), pos)
                });
            return Stmt::Expr {
                value,
                doc: None,
                position: Some(pos),
            };
        }
        Stmt::Let {
            name: "_".to_owned(),
            mutable: false,
            ty: None,
            value: self.lower_expr(section),
            doc: None,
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
        if matches!(expr, DartExpr::Ident(name) if name == "this") {
            if let Some(matches) = self.project.and_then(|index| {
                index.specialized_receiver_matches(self.vtable_receiver_type.as_ref()?, ty)
            }) {
                return Expr::Bool(matches ^ (op == "is!"));
            }
            if let Some(test) = self
                .vtable_receiver_type
                .as_ref()
                .and_then(|receiver| self.receiver_witness_test(receiver, ty))
            {
                return if op == "is!" {
                    Expr::Unary {
                        op: "!".to_owned(),
                        operand: Box::new(test),
                    }
                } else {
                    test
                };
            }
        }
        let value = self.lower_expr(expr);
        if let Some(members) = self
            .project
            .and_then(|index| index.nominal_runtime_members(ty))
        {
            return super::lower_runtime_type::matches_runtime_type(value, members, op == "is!");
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
        if let Some(call) = self.lower_simple_assignment(target, op, value) {
            out_stmts.push(Stmt::Expr {
                value: call,
                doc: None,
                position: Some(pos),
            });
            return None;
        }
        let _ = (self.lower_expr(target), self.lower_expr(value));
        let construct = format!("`{}=` on a field or index", op.unwrap_or(""));
        self.unlowered_stmt(&construct, pos)
    }

    fn lower_simple_assignment(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
    ) -> Option<Expr> {
        if op.is_none() {
            if let DartExpr::Index { target, index, .. } = target {
                return self.lower_index_operator(target, index, Some(value));
            }
        }
        let (
            DartExpr::Field {
                target: receiver,
                field,
            },
            None,
        ) = (target, op)
        else {
            return None;
        };
        if !self
            .project
            .is_some_and(|project| project.setters.contains(field))
        {
            return None;
        }
        Some(setter_call(
            self.lower_expr(receiver),
            field,
            self.lower_expr(value),
        ))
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
        if inner.iter().any(|s| matches!(s, DartStmt::Vars(_))) {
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

fn checked_shift(function: &str, value: Expr, count: Expr, pos: Position) -> Expr {
    let names = ["__dart#shiftValue", "__dart#shiftCount"];
    let statements = names
        .into_iter()
        .zip([value, count])
        .map(|(name, value)| Stmt::Let {
            name: name.to_owned(),
            mutable: false,
            ty: None,
            value,
            doc: None,
            position: Some(pos),
        })
        .collect();
    let negative = Expr::Binary {
        op: "<".to_owned(),
        left: Box::new(Expr::Identifier("__dart#shiftCount".to_owned())),
        right: Box::new(Expr::Integer(0)),
        position: Some(pos),
    };
    let operands = names
        .into_iter()
        .map(|name| Expr::Identifier(name.to_owned()))
        .collect();
    let result = crate::desugar::bool_match(
        negative,
        nullable::raise_error("Negative shift count"),
        shift_call(function, operands),
    );
    super::lower_expr::finish_block(statements, Some(result), pos)
}

fn shift_call(function: &str, arguments: Vec<Expr>) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier(function.to_owned())),
        arguments,
        named_arguments: Vec::new(),
    }
}

fn cascade_steps(mut expr: &DartExpr) -> (&DartExpr, Vec<(&DartExpr, Position)>) {
    let mut steps = Vec::new();
    while let DartExpr::Cascade {
        target,
        section,
        pos,
    } = expr
    {
        steps.push((section.as_ref(), *pos));
        expr = target;
    }
    (expr, steps)
}

fn cascade_assignment_diagnostic(target: &DartExpr, op: Option<&str>, as_expression: bool) -> &'static str {
    match (target, op, as_expression) {
        (DartExpr::Index { .. }, _, _) => "indexed cascade writes",
        (_, Some(_), _) => "compound cascade writes",
        (_, None, true) => "cascade setter writes outside local declarations",
        _ => "cascade writes to fields without a declared setter",
    }
}

fn setter_call(receiver: Expr, field: &str, value: Expr) -> Expr {
    Expr::MethodCall {
        target: Box::new(receiver),
        method: format!("set_{field}"),
        arguments: vec![value],
        named_arguments: Vec::new(),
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
        if self.bindings.contains_key(name) {
            Expr::Identifier(name.to_owned())
        } else if let Some(read) = self.lower_state_read(name) {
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
            return self.lower_guarded_switch(value, arms, scrutinee, pos);
        }
        let arms = arms
            .iter()
            .map(|arm| MatchArm {
                pattern: self.lower_value_pattern(&arm.pattern, scrutinee),
                body: self.with_pattern_bindings(&arm.pattern, |lowerer| lowerer.lower_expr(&arm.body)),
            })
            .collect();
        Expr::Match {
            value: Box::new(value),
            arms,
        }
    }

    fn lower_guarded_switch(
        &mut self,
        value: Expr,
        arms: &[DartSwitchArm],
        source: &DartExpr,
        pos: Position,
    ) -> Expr {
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
            self.lower_value_pattern(&last.pattern, source),
            self.with_pattern_bindings(&last.pattern, |lowerer| lowerer.lower_expr(&last.body)),
        );
        for arm in prefix.iter().rev() {
            let attempt = self.lower_guarded_arm(&scrutinee, arm, source);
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

    fn lower_guarded_arm(
        &mut self,
        scrutinee: &Expr,
        arm: &DartSwitchArm,
        source: &DartExpr,
    ) -> Expr {
        let pattern = self.lower_value_pattern(&arm.pattern, source);
        let value = self.with_pattern_bindings(&arm.pattern, |lowerer| {
            let value = Expr::TypeConstructor {
                name: "Success".to_owned(),
                type_args: Vec::new(),
                fields: vec![FieldAssignment {
                    name: "value".to_owned(),
                    value: lowerer.lower_expr(&arm.body),
                }],
            };
            if let Some(guard) = &arm.guard {
                crate::desugar::bool_match(lowerer.lower_expr(guard), value, nullable::null_expr())
            } else {
                value
            }
        });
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
