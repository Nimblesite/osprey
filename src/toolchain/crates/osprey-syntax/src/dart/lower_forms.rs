//! Lowering for cascades and for Dart syntax the frontend parses but cannot
//! lower yet: the latter is rejected with an explicit error, never run with
//! the construct silently dropped ([FLAVOR-DART-CST]).
use super::ast::{DartExpr, DartInterpPart, DartPattern, DartStmt, DartSwitchArm, DartType};
use super::lower::Lowerer;
use super::nullable;
use osprey_ast::{
    Expr, FieldAssignment, InterpolatedPart, MatchArm, Parameter, Pattern, Position, Stmt,
};

/// The binder a cascade's receiver is held in while its sections run.
const CASCADE_BINDER: &str = "__dart#cascade";

impl Lowerer<'_> {
    pub(super) fn lower_index(
        &mut self,
        target: &DartExpr,
        index: &DartExpr,
        pos: Position,
    ) -> Expr {
        if let Some(call) = self.lower_index_operator(target, index, None) {
            return call;
        }
        let item_type = self
            .list_element_type(target)
            .cloned()
            .or_else(|| {
                let owner = self.expression_type_hint(target)?;
                super::stdlib_methods::list_element_of(&owner).cloned()
            })
            .map(|ty| self.lower_type(&ty));
        if self.has_type_named(target, "RegExpMatch") {
            let groups = Expr::FieldAccess {
                target: Box::new(self.lower_expr(target)),
                field: "groups".to_owned(),
            };
            let idx = self.lower_expr(index);
            return match_success(
                positional_call("listGet", vec![groups, idx]),
                None,
                Expr::Identifier("value".to_owned()),
                nullable::null_expr(),
            );
        }
        if self.has_type_named(target, "Expando") {
            drop(self.lower_expr(target));
            drop(self.lower_expr(index));
            return nullable::null_expr();
        }
        let is_erased_map = self.expression_type_hint(target).is_some_and(|ty| {
            matches!(
                DartType::non_nullable(&ty),
                DartType::Named { name, args, .. }
                    if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
            )
        }) && self.expression_type_hint(index).is_some_and(|ty| {
            matches!(DartType::non_nullable(&ty), DartType::Named { name, .. } if name == "String")
        });
        if is_erased_map {
            return self.lower_erased_map_index(target, index);
        }
        let is_map = self.expression_type_hint(target).is_some_and(|ty| {
            matches!(
                DartType::non_nullable(&ty),
                DartType::Named { name, .. }
                    if matches!(
                        name.as_str(),
                        "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap"
                    )
            )
        });
        if is_map {
            let map_expr = self.lower_expr(target);
            let key_expr = self.lower_map_key(index);
            let get = positional_call("mapGet", vec![map_expr, key_expr]);
            return nullable::result_as_nullable(get);
        }
        let target = self.lower_expr(target);
        let index = self.lower_expr(index);
        self.raises_null_check = true;
        let lookup = Expr::Call {
            function: Box::new(Expr::Identifier("listGet".to_owned())),
            arguments: vec![target, index],
            named_arguments: Vec::new(),
        };
        nullable::checked_result(
            lookup,
            "List index out of range",
            item_type.map(|ty| (ty, pos)),
        )
    }

    fn lower_erased_map_index(&mut self, target: &DartExpr, index: &DartExpr) -> Expr {
        let src_nullable = matches!(
            self.expression_type_hint(target),
            Some(DartType::Nullable(_))
        );
        let map_expr = self.lower_expr(target);
        let key_expr = self.lower_map_key(index);
        let mut map_ty = osprey_ast::TypeExpr::named("Map");
        map_ty.generic_params = vec![
            osprey_ast::TypeExpr::named("string"),
            osprey_ast::TypeExpr::named("any"),
        ];
        let typed = Pattern::TypeAnnotated {
            name: "__dart#em".to_owned(),
            ty: map_ty,
        };
        let lookup = positional_call(
            "mapGet",
            vec![Expr::Identifier("__dart#em".to_owned()), key_expr],
        );
        let wrapped = match_success(
            lookup,
            None,
            nullable::some_expr(Expr::Identifier("value".to_owned())),
            nullable::null_expr(),
        );
        nullable::match_maybe_some(
            src_nullable,
            map_expr,
            typed,
            wrapped,
            nullable::null_expr(),
        )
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
            return Some(positional_call(function, vec![value, count]));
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

    /// Run read and call steps on a captured receiver in expression position.
    pub(super) fn lower_cascade(&mut self, expr: &DartExpr, pos: Position) -> Expr {
        if let Some(folded) = self
            .project
            .and_then(|p| super::fresh_cascade::fold(p, expr))
        {
            return self.lower_expr(&folded);
        }
        let (receiver, steps) = cascade_steps(expr);
        let ty = self.expression_type_hint(receiver);
        let mut statements = vec![Stmt::Let {
            name: CASCADE_BINDER.to_owned(),
            mutable: false,
            ty: ty
                .as_ref()
                .map(|ty| super::synthetic_type(self.lower_type(ty))),
            value: self.lower_expr(receiver),
            doc: None,
            position: None,
        }];
        let previous_type = self.bindings.insert(CASCADE_BINDER.to_owned(), ty);
        self.append_cascade_steps(CASCADE_BINDER, steps, &mut statements);
        self.restore_binding(CASCADE_BINDER, previous_type.as_ref());
        Expr::Block {
            statements,
            value: Some(Box::new(Expr::Identifier(CASCADE_BINDER.to_owned()))),
            position: Some(pos),
        }
    }

    /// The local `var`, with `rest` still to run in its block. A cascade keeps
    /// the allocated receiver in the enclosing block across setter calls.
    pub(super) fn lower_local(
        &mut self,
        var: &super::ast::DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) {
        let Some(init) = var.init.as_ref() else {
            if !super::definite_assignment::needs_stand_in(rest, &var.name) {
                drop(self.bindings.insert(var.name.clone(), var.ty.clone()));
                return;
            }
            let unset = super::definite_assignment::starts_null(var);
            if let Some(unset) = &unset {
                self.mark_unset(unset);
            }
            let var = unset.as_ref().unwrap_or(var);
            drop(self.bindings.insert(var.name.clone(), var.ty.clone()));
            let default_val = self.ctor_default_for_type(var.ty.as_ref(), var.pos);
            out.push(Stmt::Let {
                name: var.name.clone(),
                mutable: false,
                ty: var
                    .ty
                    .as_ref()
                    .map(|t| super::synthetic_type(self.lower_type(t))),
                value: default_val,
                doc: None,
                position: Some(var.pos),
            });
            return;
        };
        let folded = self
            .project
            .and_then(|p| super::fresh_cascade::fold(p, init));
        let (receiver, steps) = cascade_steps(folded.as_ref().unwrap_or(init));
        let value = self.lower_typed_value(receiver, var.ty.as_ref());
        let (value, ty) = self.narrow_sealed_var(var.ty.as_ref(), value);
        // A local the compiler declared for a `for`-`in` has no source text to fix (#861).
        let ty = if var.start == 0 {
            ty.map(super::synthetic_type)
        } else {
            ty
        };
        let receiver_type = var
            .ty
            .clone()
            .or_else(|| self.expression_type_hint(receiver));
        drop(self.bindings.insert(var.name.clone(), receiver_type));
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
                .lower_member_assign_expr(target, op.as_deref(), value, pos)
                .unwrap_or_else(|| {
                    self.unlowered(
                        cascade_assignment_diagnostic(target, op.as_deref(), false),
                        pos,
                    )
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
                return negate_if(op == "is!", test);
            }
        }
        if let Some(result) = self.lower_erased_scalar_test(expr, op == "is!", ty) {
            return result;
        }
        if let Some(result) = self.lower_static_type_test(expr, op == "is!", ty) {
            return result;
        }
        if let Some(result) = self.lower_tagged_test(expr, op == "is!", ty) {
            return result;
        }
        let source_ty = self.expression_type_hint(expr);
        let value = self.lower_expr(expr);
        if let Some(members) = self
            .project
            .and_then(|index| index.nominal_runtime_members(ty))
        {
            let negated = op == "is!";
            let src_nullable = matches!(source_ty, Some(DartType::Nullable(_)));
            let src_erased = source_ty.as_ref().is_some_and(|s| {
                matches!(
                    DartType::non_nullable(s),
                    DartType::Named { name, args, .. }
                        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
                )
            });
            if src_erased || src_nullable {
                let target_root = match DartType::non_nullable(ty) {
                    DartType::Named { name, .. } => self
                        .project
                        .and_then(|p| p.vtable_family(name))
                        .unwrap_or_else(|| name.clone()),
                    _ => String::new(),
                };
                let binder = "__dart#rtv";
                let inner_pat = if src_erased && !target_root.is_empty() {
                    Pattern::TypeAnnotated {
                        name: binder.to_owned(),
                        ty: osprey_ast::TypeExpr::named(target_root),
                    }
                } else {
                    Pattern::Binding(binder.to_owned())
                };
                let body = super::lower_runtime_type::matches_runtime_type(
                    Expr::Identifier(binder.to_owned()),
                    members,
                    negated,
                );
                return nullable::match_maybe_some(
                    src_nullable,
                    value,
                    inner_pat,
                    body,
                    Expr::Bool(negated),
                );
            }
            return super::lower_runtime_type::matches_runtime_type(value, members, negated);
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
        if let Some(call) = self.lower_member_assign_expr(target, op, value, pos) {
            out_stmts.push(Stmt::Expr {
                value: call,
                doc: None,
                position: Some(pos),
            });
            return None;
        }
        if self.lower_local_index_assign(target, op, value, pos, out_stmts) {
            return None;
        }
        if let Some(write) = self
            .lower_top_index_assign(target, op, value, pos)
            .or_else(|| self.lower_mutable_index_assign(target, op, value, pos))
            .or_else(|| self.lower_state_index_assign(target, op, value, pos))
        {
            out_stmts.push(Stmt::Expr {
                value: write,
                doc: None,
                position: Some(pos),
            });
            return None;
        }
        drop((self.lower_expr(target), self.lower_expr(value)));
        if let Some(message) = self.field_assign_error(target, op) {
            self.errors.push(crate::SyntaxError {
                message,
                position: pos,
            });
            return None;
        }
        let construct = format!("`{}=` on a field or index", op.unwrap_or(""));
        self.unlowered_stmt(&construct, pos)
    }

    fn lower_member_assign_expr(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        if let Some(expr) = self.lower_static_cell_assign(target, op, value, false, false, pos) {
            return Some(expr);
        }
        match op {
            None => self
                .lower_mutable_field_assign(target, value)
                .or_else(|| self.lower_simple_assignment(target, None, value, pos)),
            Some(bin_op) => self
                .lower_mutable_field_compound_assign(target, bin_op, value, pos)
                .or_else(|| self.lower_setter_assign(target, Some(bin_op), value, false, pos))
                .or_else(|| self.lower_compound_index_op(target, bin_op, value, pos)),
        }
    }

    fn lower_compound_index_op(
        &mut self,
        target: &DartExpr,
        op: &str,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Index {
            target: receiver,
            index,
            ..
        } = target
        else {
            return None;
        };
        let recv_hint = self.expression_type_hint(receiver);
        let idx_hint = self.expression_type_hint(index);
        let recv_name = "__dart#idx_recv";
        let idx_name = "__dart#idx_key";
        let recv_ident = DartExpr::Ident(recv_name.to_owned());
        let idx_ident = DartExpr::Ident(idx_name.to_owned());
        let prev_recv = self.bindings.insert(recv_name.to_owned(), recv_hint);
        let prev_idx = self.bindings.insert(idx_name.to_owned(), idx_hint);
        let read = self.lower_index_operator(&recv_ident, &idx_ident, None);
        let write_probe = self.lower_index_operator(&recv_ident, &idx_ident, Some(&idx_ident));
        self.restore_binding(recv_name, prev_recv.as_ref());
        self.restore_binding(idx_name, prev_idx.as_ref());
        let (Some(current), Some(Expr::MethodCall { method, .. })) = (read, write_probe) else {
            return None;
        };
        let recv_expr = self.lower_expr(receiver);
        let idx_expr = self.lower_expr(index);
        let target_hint = self.expression_type_hint(target);
        let value_hint = self.expression_type_hint(value);
        let next = apply_compound_op(
            op,
            target_hint.as_ref(),
            value_hint.as_ref(),
            current,
            self.lower_expr(value),
            pos,
        );
        let write = Expr::MethodCall {
            target: Box::new(Expr::Identifier(recv_name.to_owned())),
            method,
            arguments: vec![Expr::Identifier(idx_name.to_owned()), next],
            named_arguments: Vec::new(),
        };
        Some(self.let2_block((recv_name, recv_expr), (idx_name, idx_expr), write, pos))
    }

    fn lower_local_index_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
        out_stmts: &mut Vec<Stmt>,
    ) -> bool {
        let DartExpr::Index {
            target: recv,
            index,
            ..
        } = target
        else {
            return false;
        };
        let DartExpr::Ident(name) = recv.as_ref() else {
            return false;
        };
        let Some(bound_ty) = self.bindings.get(name).cloned() else {
            return false;
        };
        let Some((kind, elem_ty)) = bound_ty.as_ref().and_then(|ty| self.index_kind(ty)) else {
            return false;
        };
        let updated = self.indexed_update(kind, name, index, op, value, elem_ty, pos);
        out_stmts.push(let_stmt(name, updated, Some(pos)));
        true
    }

    /// Whether `ty` is a map or list a local or field index write updates,
    /// and its element type.
    pub(super) fn index_kind(
        &self,
        ty: &DartType,
    ) -> Option<(LocalIndexKind, Option<osprey_ast::TypeExpr>)> {
        let DartType::Named { name, args, .. } = ty else {
            return None;
        };
        match name.as_str() {
            "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => {
                Some((LocalIndexKind::Map, args.get(1).map(|t| self.lower_type(t))))
            }
            "List" | "Float64List" | "Float32List" | "Int32List" | "Uint32List" | "Uint8List"
            | "Uint16List" | "Int64List" => Some((
                LocalIndexKind::List,
                args.first().map(|t| self.lower_type(t)),
            )),
            _ => None,
        }
    }

    /// The collection bound to `name` with `[index] op= value` applied.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn indexed_update(
        &mut self,
        kind: LocalIndexKind,
        name: &str,
        index: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        elem_ty: Option<osprey_ast::TypeExpr>,
        pos: Position,
    ) -> Expr {
        let key_expr = match kind {
            LocalIndexKind::Map => self.lower_map_key(index),
            LocalIndexKind::List => self.lower_expr(index),
        };
        let val_expr = self.lower_expr(value);
        match kind {
            LocalIndexKind::Map => {
                self.build_map_index_update(name, key_expr, op, val_expr, elem_ty, pos)
            }
            LocalIndexKind::List => {
                self.build_list_index_update(name, key_expr, op, val_expr, elem_ty, pos)
            }
        }
    }

    fn build_map_index_update(
        &mut self,
        name: &str,
        key: Expr,
        op: Option<&str>,
        val: Expr,
        val_ty: Option<osprey_ast::TypeExpr>,
        pos: Position,
    ) -> Expr {
        let Some(bin_op) = op else {
            return positional_call("mapSet", vec![Expr::Identifier(name.to_owned()), key, val]);
        };
        let key_binder = "__dart#map_key";
        let key_ident = Expr::Identifier(key_binder.to_owned());
        let map_ident = Expr::Identifier(name.to_owned());
        let body = if bin_op == "??" {
            match_result(
                positional_call("mapGet", vec![map_ident.clone(), key_ident.clone()]),
                Vec::new(),
                map_ident.clone(),
                positional_call("mapSet", vec![map_ident, key_ident, val]),
            )
        } else {
            self.raises_null_check = true;
            let val_hint = val_ty.as_ref().map(dart_hint_from_type_expr);
            let current = nullable::checked_result(
                positional_call("mapGet", vec![map_ident.clone(), key_ident.clone()]),
                "Map key not found",
                val_ty.map(|ty| (ty, pos)),
            );
            let next = apply_compound_op(bin_op, val_hint.as_ref(), None, current, val, pos);
            positional_call("mapSet", vec![map_ident, key_ident, next])
        };
        self.let_block(key_binder, key, body, pos)
    }

    fn build_list_index_update(
        &mut self,
        name: &str,
        index: Expr,
        op: Option<&str>,
        val: Expr,
        elem_ty: Option<osprey_ast::TypeExpr>,
        pos: Position,
    ) -> Expr {
        let idx_binder = "__dart#list_idx";
        let next_binder = "__dart#list_next";
        let idx_ident = Expr::Identifier(idx_binder.to_owned());
        let list_ident = Expr::Identifier(name.to_owned());
        let list_ty = elem_ty.as_ref().map(|t| osprey_ast::TypeExpr {
            generic_params: vec![t.clone()],
            ..osprey_ast::TypeExpr::named("List")
        });
        let next_expr = match op {
            None => val,
            Some(bin_op) => {
                self.raises_null_check = true;
                let current = nullable::checked_result(
                    positional_call("listGet", vec![list_ident.clone(), idx_ident.clone()]),
                    "List index out of range",
                    elem_ty.clone().map(|ty| (ty, pos)),
                );
                let elem_hint = elem_ty.as_ref().map(dart_hint_from_type_expr);
                apply_compound_op(bin_op, elem_hint.as_ref(), None, current, val, pos)
            }
        };
        if self.project.is_some() {
            let call = positional_call("dartListSet", vec![list_ident, idx_ident, next_expr]);
            return self.let_block(idx_binder, index, call, pos);
        }
        self.synth_seq = self.synth_seq.saturating_add(1);
        let helper = format!("__dart#lset_{}", self.synth_seq);
        let helper_fn =
            build_list_set_helper_fn(&helper, &self.type_scope, list_ty.clone(), elem_ty, pos);
        self.hoisted.push(helper_fn);
        let empty_binder = "__dart#list_empty";
        let call = positional_call(
            &helper,
            vec![
                list_ident,
                idx_ident,
                Expr::Identifier(next_binder.to_owned()),
                Expr::Integer(0),
                Expr::Identifier(empty_binder.to_owned()),
            ],
        );
        Expr::Block {
            statements: vec![
                let_stmt(idx_binder, index, Some(pos)),
                let_stmt(next_binder, next_expr, Some(pos)),
                Stmt::Let {
                    name: empty_binder.to_owned(),
                    mutable: false,
                    ty: list_ty,
                    value: Expr::List(Vec::new(), Some(pos)),
                    doc: None,
                    position: Some(pos),
                },
            ],
            value: Some(Box::new(call)),
            position: Some(pos),
        }
    }

    fn lower_simple_assignment(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        if op.is_none()
            && let DartExpr::Index { target, index, .. } = target
        {
            return self.lower_index_operator(target, index, Some(value));
        }
        self.lower_setter_assign(target, op, value, false, pos)
    }

    /// Class name of `receiver` when statically known: `this` in the
    /// enclosing class (#748), or a local, field or call with a declared class.
    fn receiver_class_name(&self, receiver: &DartExpr) -> Option<String> {
        if matches!(receiver, DartExpr::Ident(name) if name == "this")
            && !self.bindings.contains_key("this")
            && let Some(class) = self.class_scope
        {
            return Some(class.name.clone());
        }
        let ty = match self.expression_type_hint(receiver)? {
            DartType::Nullable(inner) => *inner,
            other => other,
        };
        match ty {
            DartType::Named { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Walks `class_name` and every class it extends, mixes in, implements or
    /// (a mixin) is constrained `on`, until `find` answers `Some`.
    fn class_hierarchy_find<T>(
        &self,
        class_name: &str,
        mut find: impl FnMut(&super::ast::DartClass) -> Option<T>,
    ) -> Option<T> {
        let project = self.project?;
        let mut pending = vec![class_name.to_owned()];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(name) = pending.pop() {
            let Some((_, cls)) = project.classes.get(&name) else {
                continue;
            };
            if !seen.insert(name) {
                continue;
            }
            if let Some(found) = find(cls) {
                return Some(found);
            }
            pending.extend(
                cls.superclass
                    .iter()
                    .chain(&cls.mixins)
                    .chain(&cls.interfaces)
                    .chain(&cls.constraints)
                    .filter_map(|ty| match ty {
                        DartType::Named { name, .. } => Some(name.clone()),
                        _ => None,
                    }),
            );
        }
        None
    }

    /// Whether `pred` holds for `class_name`, a superclass or a mixin of either.
    fn class_hierarchy_any(
        &self,
        class_name: &str,
        pred: impl Fn(&super::ast::DartClass) -> bool,
    ) -> bool {
        self.class_hierarchy_find(class_name, |cls| pred(cls).then_some(()))
            .is_some()
    }

    /// Parameter type of `receiver`'s declared `set <field>(...)` setter, if statically known.
    fn setter_param_type(&self, receiver: &DartExpr, field: &str) -> Option<DartType> {
        let class_name = self.receiver_class_name(receiver)?;
        let setter_name = format!("set_{field}");
        self.class_hierarchy_find(&class_name, |cls| {
            cls.methods
                .iter()
                .find(|m| m.is_setter && !m.is_static && m.name == setter_name)
                .and_then(|m| m.params.first()?.ty.clone())
        })
    }

    /// Whether `class_name` declares, inherits or mixes in an instance `set <field>(...)`.
    fn class_has_setter(&self, class_name: &str, field: &str) -> bool {
        let setter_name = format!("set_{field}");
        self.class_hierarchy_any(class_name, |cls| {
            cls.methods
                .iter()
                .any(|m| m.is_setter && !m.is_static && m.name == setter_name)
        })
    }

    /// Whether a bare `name = value` here writes the enclosing class's
    /// `set <name>(...)`: no local or parameter shadows it (#678).
    pub(super) fn is_own_setter(&self, name: &str) -> bool {
        !self.bindings.contains_key(name)
            && self
                .class_scope
                .is_some_and(|class| self.class_has_setter(&class.name, name))
    }

    /// Whether `receiver` can invoke a declared `set <field>(...)` setter (#678).
    fn receiver_has_setter(&self, receiver: &DartExpr, field: &str) -> bool {
        let Some(project) = self.project else {
            return false;
        };
        if !project.setters.contains(field) {
            return false;
        }
        let Some(class_name) = self.receiver_class_name(receiver) else {
            return true;
        };
        !project.classes.contains_key(&class_name) || self.class_has_setter(&class_name, field)
    }

    /// `expr` bound to a fresh local, so it is evaluated once and later uses
    /// read the local. When `expected` is set, lowers `expr` against that
    /// parameter type (coercing `int` literals to `double` and lifting `T` to `T?`).
    /// The caller unbinds the returned name when it is done.
    pub(super) fn bind_setter_temp(
        &mut self,
        expr: &DartExpr,
        expected: Option<&DartType>,
        pos: Position,
        statements: &mut Vec<Stmt>,
    ) -> String {
        self.synth_seq = self.synth_seq.saturating_add(1);
        let name = format!("__dart#set_{}", self.synth_seq);
        let hint = expected
            .cloned()
            .or_else(|| self.expression_type_hint(expr));
        let lowered = self.lower_typed_value(expr, expected);
        statements.push(let_stmt(&name, lowered, Some(pos)));
        drop(self.bindings.insert(name.clone(), hint));
        name
    }

    /// `receiver.field = value` or `receiver.field op= value` as a call of the
    /// declared setter, lowered like any other method call so arguments,
    /// `this`, inherited and mixed-in setters resolve the same way. Dart's
    /// order holds: receiver once, then the value, then the setter; `as_expr`
    /// yields the assigned value (#678).
    pub(super) fn lower_setter_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        as_expr: bool,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Field {
            target: receiver,
            field,
        } = target
        else {
            return None;
        };
        if !self.receiver_has_setter(receiver, field) {
            return None;
        }
        let mut statements = Vec::new();
        let mut temps = Vec::new();
        let pure_recv = matches!(
            receiver.as_ref(),
            DartExpr::Ident(name) if name == "this" || self.bindings.contains_key(name)
        );
        let recv = if pure_recv {
            receiver.as_ref().clone()
        } else {
            temps.push(self.bind_setter_temp(receiver, None, pos, &mut statements));
            DartExpr::Ident(temps.concat())
        };
        // The class's own getter is read by its bare name, which also reaches
        // one that only an implemented interface declares.
        let own = matches!(&recv, DartExpr::Ident(name) if name == "this")
            && !self.bindings.contains_key(field);
        let current = if own {
            DartExpr::Ident(field.clone())
        } else {
            DartExpr::Field {
                target: Box::new(recv.clone()),
                field: field.clone(),
            }
        };
        let assigned = match op {
            Some(bin_op) => DartExpr::Binary {
                op: bin_op.to_owned(),
                left: Box::new(current),
                right: Box::new(value.clone()),
                pos,
            },
            None => value.clone(),
        };
        let param_ty = as_expr
            .then(|| self.setter_param_type(receiver, field))
            .flatten();
        let yielded = as_expr
            .then(|| self.bind_setter_temp(&assigned, param_ty.as_ref(), pos, &mut statements));
        let argument = yielded.clone().map_or(assigned, DartExpr::Ident);
        let call = self.lower_expr(&DartExpr::Call {
            callee: Box::new(DartExpr::Field {
                target: Box::new(recv),
                field: format!("set_{field}"),
            }),
            type_args: Vec::new(),
            args: vec![super::ast::DartArg {
                name: None,
                value: argument,
            }],
            pos,
        });
        for name in temps.iter().chain(&yielded) {
            drop(self.bindings.remove(name));
        }
        if statements.is_empty() {
            return Some(call);
        }
        statements.push(Stmt::Expr {
            value: call,
            doc: None,
            position: Some(pos),
        });
        Some(Expr::Block {
            statements,
            value: yielded.map(|name| Box::new(Expr::Identifier(name))),
            position: Some(pos),
        })
    }

    /// Clear diagnostic when assigning to a `final` or setterless field on a known class (#678).
    fn field_assign_error(&self, target: &DartExpr, op: Option<&str>) -> Option<String> {
        let DartExpr::Field {
            target: receiver,
            field,
        } = target
        else {
            return None;
        };
        let class_name = self.receiver_class_name(receiver)?;
        let project = self.project?;
        if !project.classes.contains_key(&class_name) {
            return None;
        }
        let is_final = self.class_hierarchy_any(&class_name, |cls| {
            cls.fields
                .iter()
                .any(|f| !f.is_static && f.is_final && f.name == *field)
        });
        if is_final {
            return Some(format!(
                "Cannot assign to final field `{field}` on `{class_name}`. Declare `set {field}(...)` or remove `final`."
            ));
        }
        op.is_none().then(|| {
            format!(
                "Class `{class_name}` has no setter or mutable field `{field}`. Declare `set {field}(...)` or a non-final field."
            )
        })
    }

    /// A statement form lowering does not support yet.
    pub(super) fn unlowered_stmt(&mut self, construct: &str, pos: Position) -> Option<Expr> {
        drop(self.unlowered(construct, pos));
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
            if inner_block_escapes(inner, &self.bindings) {
                return self.unlowered_stmt("block statements that declare variables", pos);
            }
            let scoped = self.lower_block(inner, pos);
            out_stmts.push(Stmt::Expr {
                value: scoped,
                doc: None,
                position: Some(pos),
            });
            return None;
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

fn inner_block_escapes(
    stmts: &[DartStmt],
    outer: &std::collections::BTreeMap<String, Option<DartType>>,
) -> bool {
    let mut local_shadow = std::collections::BTreeSet::new();
    for stmt in stmts {
        match stmt {
            DartStmt::Vars(vars) => {
                for v in vars {
                    let _ = local_shadow.insert(v.name.as_str());
                }
            }
            DartStmt::Assign { name, .. }
                if !local_shadow.contains(name.as_str()) && outer.contains_key(name) =>
            {
                return true;
            }
            DartStmt::Return(..) | DartStmt::Break(_) | DartStmt::Continue(_) => return true,
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                if inner_block_escapes(then_branch, outer)
                    || else_branch
                        .as_deref()
                        .is_some_and(|e| inner_block_escapes(e, outer))
                {
                    return true;
                }
            }
            DartStmt::Block(inner, _) if inner_block_escapes(inner, outer) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

#[derive(Clone, Copy)]
pub(super) enum LocalIndexKind {
    List,
    Map,
}

pub(super) fn dart_hint_from_type_expr(ty: &osprey_ast::TypeExpr) -> DartType {
    let name = match ty.name.as_str() {
        "float" => "double",
        "string" => "String",
        other => other,
    };
    DartType::Named {
        name: name.to_owned(),
        args: Vec::new(),
        pos: Position { line: 1, column: 1 },
    }
}

fn is_dart_named(hint: Option<&DartType>, want: &str) -> bool {
    matches!(
        hint.map(DartType::non_nullable),
        Some(DartType::Named { name, .. }) if name == want
    )
}

fn is_dart_non_int(hint: Option<&DartType>) -> bool {
    matches!(
        hint.map(DartType::non_nullable),
        Some(DartType::Named { name, .. }) if name != "int"
    )
}

fn coerce_dart_float(hint: Option<&DartType>, expr: Expr) -> Expr {
    match expr {
        Expr::Integer(n) => i32::try_from(n).map_or(
            positional_call("toFloat", vec![Expr::Integer(n)]),
            |exact| Expr::Float(f64::from(exact)),
        ),
        other if is_dart_named(hint, "int") => positional_call("toFloat", vec![other]),
        other => other,
    }
}

/// Lower Dart integer `+ - *` to `wrap*`, `/` to `floatDiv`, and `~/` to
/// `intDiv` ([FLAVOR-DART-ARITH]).
pub(super) fn lower_arith_binary(
    op: &str,
    left_hint: Option<&DartType>,
    right_hint: Option<&DartType>,
    left: Expr,
    right: Expr,
) -> Option<Expr> {
    match op {
        "~/" => Some(positional_call("intDiv", vec![left, right])),
        "%" => Some(super::modulo::lower_dart_modulo(
            left_hint, right_hint, left, right,
        )),
        "/" => Some(positional_call(
            "floatDiv",
            vec![
                coerce_dart_float(left_hint, left),
                coerce_dart_float(right_hint, right),
            ],
        )),
        "+" | "-" | "*"
            if !is_dart_non_int(left_hint)
                && !is_dart_non_int(right_hint)
                && (is_dart_named(left_hint, "int")
                    || is_dart_named(right_hint, "int")
                    || matches!(left, Expr::Integer(_))
                    || matches!(right, Expr::Integer(_))) =>
        {
            let name = match op {
                "+" => "wrapAdd",
                "-" => "wrapSub",
                _ => "wrapMul",
            };
            Some(positional_call(name, vec![left, right]))
        }
        _ => None,
    }
}

pub(super) fn apply_compound_op(
    op: &str,
    left_hint: Option<&DartType>,
    right_hint: Option<&DartType>,
    current: Expr,
    rhs: Expr,
    pos: Position,
) -> Expr {
    if let Some(expr) = lower_arith_binary(op, left_hint, right_hint, current.clone(), rhs.clone())
    {
        return expr;
    }
    match op {
        "??" => nullable::assign_if_null(current, rhs, right_hint),
        "<<" => positional_call("shiftLeft", vec![current, rhs]),
        ">>" => positional_call("shiftRight", vec![current, rhs]),
        ">>>" => positional_call("shiftRightLogical", vec![current, rhs]),
        _ => Expr::Binary {
            op: op.to_owned(),
            left: Box::new(current),
            right: Box::new(rhs),
            position: Some(pos),
        },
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
    let negative = bin_op(
        "<",
        Expr::Identifier("__dart#shiftCount".to_owned()),
        Expr::Integer(0),
        Some(pos),
    );
    let operands = names
        .into_iter()
        .map(|name| Expr::Identifier(name.to_owned()))
        .collect();
    let result = crate::desugar::bool_match(
        negative,
        nullable::raise_error("Negative shift count"),
        positional_call(function, operands),
    );
    super::lower_expr::finish_block(statements, Some(result), pos)
}

pub(super) fn positional_call(function: &str, arguments: Vec<Expr>) -> Expr {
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

fn cascade_assignment_diagnostic(
    target: &DartExpr,
    op: Option<&str>,
    as_expression: bool,
) -> &'static str {
    match (target, op, as_expression) {
        (DartExpr::Index { .. }, _, _) => "indexed cascade writes",
        (_, Some(_), _) => "compound cascade writes",
        (_, None, true) => "cascade setter writes outside local declarations",
        _ => "cascade writes to fields without a declared setter",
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
            (DartExpr::Unary { op, operand }, true)
                if op == "-" && matches!(operand.as_ref(), DartExpr::Int(_)) =>
            {
                if let DartExpr::Int(n) = operand.as_ref()
                    && let Ok(exact) = i32::try_from(*n)
                {
                    Expr::Unary {
                        op: "-".to_owned(),
                        operand: Box::new(Expr::Float(f64::from(exact))),
                    }
                } else {
                    self.lower_expr(value)
                }
            }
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
                DartInterpPart::Expr(expr) => InterpolatedPart::Expr(self.lower_shown(expr)),
            })
            .collect();
        Expr::InterpolatedStr(lowered)
    }

    /// A name: a `State` field read, an implicit `this.` field, a class used
    /// as a type literal (its name), or a plain identifier.
    fn instance_method_tear_off(&self, name: &str) -> Option<Expr> {
        let class = self.class_scope?;
        let method = class
            .methods
            .iter()
            .find(|m| !m.is_static && !m.is_getter && !m.is_setter && m.name == name)?;
        if self.state_effect.is_some() {
            let fn_name = if self.multi_state_file {
                format!("{}_{name}", class.name)
            } else {
                name.to_owned()
            };
            return Some(Expr::Identifier(fn_name));
        }
        let fn_name = if let Some(dispatch) = self.self_dispatch.as_ref()
            && dispatch.has_method(name)
        {
            format!("{}_{name}", dispatch.class())
        } else if self.project.is_some_and(|p| {
            p.scopes_members(&class.name) || p.vtable_family(&class.name).is_some()
        }) {
            format!("{}_{name}", class.name)
        } else {
            name.to_owned()
        };
        let parameters: Vec<Parameter> =
            method.params.iter().map(|p| self.lower_param(p)).collect();
        let mut arguments = vec![Expr::Identifier("this".to_owned())];
        for p in &method.params {
            arguments.push(Expr::Identifier(p.name.clone()));
        }
        Some(Expr::Lambda {
            parameters,
            return_type: None,
            body: Box::new(Expr::Call {
                function: Box::new(Expr::Identifier(fn_name)),
                arguments,
                named_arguments: Vec::new(),
            }),
            position: Some(method.pos),
        })
    }

    fn subclass_getter_read(&self, name: &str) -> Option<Expr> {
        let dispatch = self.self_dispatch.as_ref()?;
        if dispatch.is_plain() {
            return None;
        }
        let project = self.project?;
        let is_getter = project
            .instantiated_ancestors(dispatch.class())
            .into_iter()
            .any(|(cls, _)| {
                cls.methods
                    .iter()
                    .any(|m| !m.is_static && m.is_getter && m.name == name)
            });
        if !is_getter {
            return None;
        }
        if dispatch.has_method(name) {
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier(format!("{}_{name}", dispatch.class()))),
                arguments: vec![Expr::Identifier("this".to_owned())],
                named_arguments: Vec::new(),
            });
        }
        None
    }

    pub(super) fn lower_ident(&mut self, name: &str) -> Expr {
        if name == "this"
            && let Some(dispatch) = self.self_dispatch.as_ref().filter(|d| !d.is_plain())
            && self
                .project
                .is_some_and(|p| p.vtable_root_of(dispatch.class()).is_some())
        {
            return Expr::Call {
                function: Box::new(Expr::Identifier(format!(
                    "{}_from_fields",
                    dispatch.class()
                ))),
                arguments: vec![Expr::Identifier("this".to_owned())],
                named_arguments: Vec::new(),
            };
        }
        if self.bindings.contains_key(name) {
            self.checked_read(name, Expr::Identifier(name.to_owned()))
        } else if let Some(read) = self.lower_local_cell_read(name) {
            self.checked_read(name, read)
        } else if name == "runtimeType"
            && let Some(class) = self.class_scope
        {
            Expr::Str(class.name.clone())
        } else if name == "context" && self.state_effect.is_some() {
            Expr::Call {
                function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                    "flutter",
                    "Widgets",
                    "stateDefaultContext",
                ]))),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else if let Some(read) = self.lower_state_read(name) {
            read
        } else if self.state_effect.is_some()
            && self.multi_state_file
            && let Some(class) = self.class_scope
            && class
                .methods
                .iter()
                .any(|m| !m.is_static && m.is_getter && m.name == name && m.body.is_some())
        {
            Expr::Call {
                function: Box::new(Expr::Identifier(format!("{}_{name}", class.name))),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else if self.current_fields.contains(name) {
            self.lower_current_field_ident(name)
        } else if let Some(read) = self.plain_getter_read(name) {
            read
        } else if let Some(read) = self.subclass_getter_read(name) {
            read
        } else if let Some(read) = self.enum_getter_read(name) {
            read
        } else if let Some(expr) = self.lower_class_static_ident(name) {
            expr
        } else if let Some(tear_off) = self.instance_method_tear_off(name) {
            tear_off
        } else if self.project.is_some_and(|p| p.classes.contains_key(name)) {
            Expr::Str(name.to_owned())
        } else if self.local_top_getters.contains(name)
            || self.project.is_some_and(|p| p.top_getters.contains(name))
        {
            Expr::Call {
                function: Box::new(Expr::Identifier(name.to_owned())),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else if self.class_scope.is_none()
            && let Some(Some(DartType::Named { name: on_name, .. })) = self.bindings.get("this")
            && let on_name = on_name.clone()
            && let Some(ext_expr) = self.lower_extension_bare_ident(&on_name, name)
        {
            ext_expr
        } else {
            Expr::Identifier(name.to_owned())
        }
    }

    fn lower_current_field_ident(&self, name: &str) -> Expr {
        if let Some(class) = self
            .class_scope
            .filter(|c| self.sealed_bases.contains_key(&c.name))
        {
            Expr::Call {
                function: Box::new(Expr::Identifier(format!("{}_{name}", class.name))),
                arguments: vec![Expr::Identifier("this".to_owned())],
                named_arguments: Vec::new(),
            }
        } else if let Some((owner, class)) = self.own_mutable_field(name, false) {
            Expr::MethodCall {
                target: Box::new(owner),
                method: super::mutable_store::accessor(&class, super::mutable_store::GET, name),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else {
            field_access_ident("this", name)
        }
    }

    fn lower_class_static_ident(&mut self, name: &str) -> Option<Expr> {
        let class = self.class_scope?;
        if class
            .fields
            .iter()
            .any(|field| field.is_static && field.name == name)
        {
            if let Some(expr) = self.lower_static_cell_read(&class.name, name) {
                return Some(expr);
            }
            return Some(self.lower_static_member_reference(&class.name, name));
        }
        let method = class
            .methods
            .iter()
            .find(|m| m.is_static && m.name == name)?;
        let ident = Expr::Identifier(format!("{}_{name}", class.name));
        Some(if method.is_getter {
            Expr::Call {
                function: Box::new(ident),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else {
            ident
        })
    }

    fn lower_extension_bare_ident(&mut self, on_name: &str, name: &str) -> Option<Expr> {
        if matches!(
            name,
            "length"
                | "isEmpty"
                | "isNotEmpty"
                | "first"
                | "last"
                | "single"
                | "iterator"
                | "reversed"
        ) {
            return self.lower_stdlib_field(&DartExpr::Ident("this".to_owned()), name);
        }
        let project = self.project?;
        if let Some(cur) = self.current_fn_name.as_deref()
            && let Some((prefix, _)) = cur.rsplit_once('_')
        {
            let sibling = format!("{prefix}_{name}");
            if project
                .extensions
                .iter()
                .any(|e| e.is_getter && e.function == sibling)
            {
                return Some(Expr::Call {
                    function: Box::new(Expr::Identifier(sibling)),
                    arguments: vec![Expr::Identifier("this".to_owned())],
                    named_arguments: Vec::new(),
                });
            }
        }
        let matches: Vec<&str> = project
            .extensions
            .iter()
            .filter(|e| {
                e.is_getter
                    && e.member == name
                    && (e.on == on_name || (e.on == "Iterable" && on_name == "List"))
            })
            .map(|e| e.function.as_str())
            .collect();
        if let [only] = matches.as_slice() {
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier((*only).to_owned())),
                arguments: vec![Expr::Identifier("this".to_owned())],
                named_arguments: Vec::new(),
            });
        }
        None
    }

    /// `switch (scrutinee) { pattern => body, … }` as an expression.
    pub(super) fn lower_switch_expr(
        &mut self,
        scrutinee: &DartExpr,
        arms: &[DartSwitchArm],
        pos: Position,
    ) -> Expr {
        let value = self.lower_expr(scrutinee);
        let record_switch = arms.last().is_some_and(|arm| irrefutable(&arm.pattern))
            && arms
                .iter()
                .any(|arm| matches!(arm.pattern, DartPattern::Record(_)));
        if arms.iter().any(|arm| arm.guard.is_some()) || record_switch {
            return self.lower_guarded_switch(value, arms, scrutinee, pos);
        }
        let nullable = self.switch_is_nullable(arms);
        let mut arms: Vec<MatchArm> = arms
            .iter()
            .map(|arm| MatchArm {
                pattern: self.lower_value_pattern(&arm.pattern, scrutinee),
                body: self.switch_arm_body(arm, nullable),
            })
            .collect();
        rewrite_switch_wildcard_arm(&mut arms);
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
        let nullable = self.switch_is_nullable(arms);
        let mut tail = match_one(
            scrutinee.clone(),
            self.lower_value_pattern(&last.pattern, source),
            self.switch_arm_body(last, nullable),
        );
        for arm in prefix.iter().rev() {
            let attempt = self.lower_guarded_arm(&scrutinee, arm, source, nullable);
            tail = nullable::or_default(attempt, tail, false);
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

    /// A switch expression is a `T?` when an arm yields `null` or a `T?`
    /// ([FLAVOR-DART-NULLABLE]).
    fn switch_is_nullable(&mut self, arms: &[DartSwitchArm]) -> bool {
        arms.iter().any(|arm| {
            matches!(arm.body, DartExpr::Null)
                || self.with_pattern_bindings(&arm.pattern, |lowerer| {
                    matches!(
                        lowerer.expression_type_hint(&arm.body),
                        Some(DartType::Nullable(_))
                    )
                })
        })
    }

    /// An arm's value, lifted into `Some` when the switch is a `T?`.
    fn switch_arm_body(&mut self, arm: &DartSwitchArm, nullable: bool) -> Expr {
        self.with_pattern_bindings(&arm.pattern, |lowerer| {
            let hint = lowerer.expression_type_hint(&arm.body);
            let body = lowerer.lower_expr(&arm.body);
            if nullable && !matches!(arm.body, DartExpr::Null) {
                nullable::lift(body, hint.as_ref())
            } else {
                body
            }
        })
    }

    fn lower_guarded_arm(
        &mut self,
        scrutinee: &Expr,
        arm: &DartSwitchArm,
        source: &DartExpr,
        nullable: bool,
    ) -> Expr {
        let pattern = self.lower_value_pattern(&arm.pattern, source);
        let body = self.switch_arm_body(arm, nullable);
        let value = self.with_pattern_bindings(&arm.pattern, |lowerer| {
            let value = nullable::some_expr(body);
            if let Some(guard) = &arm.guard {
                crate::desugar::bool_match(lowerer.lower_expr(guard), value, nullable::null_expr())
            } else {
                value
            }
        });
        let fallback = fallback_pattern(&pattern);
        let mut arms = vec![MatchArm {
            pattern,
            body: value,
        }];
        if !irrefutable(&arm.pattern) {
            arms.push(MatchArm {
                pattern: fallback,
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

pub(super) fn single_field_ctor(name: &str, field: &str, value: Expr) -> Expr {
    Expr::TypeConstructor {
        name: name.to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: field.to_owned(),
            value,
        }],
    }
}

pub(super) fn success_value_pat() -> Pattern {
    Pattern::Constructor {
        name: "Success".to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: Vec::new(),
    }
}

pub(super) fn success_pat(sub: Pattern) -> Pattern {
    Pattern::Constructor {
        name: "Success".to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: vec![sub],
    }
}

pub(super) fn match_result(
    value: Expr,
    ok_fields: Vec<String>,
    ok_body: Expr,
    err_body: Expr,
) -> Expr {
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: ok_fields,
                    sub_patterns: Vec::new(),
                },
                body: ok_body,
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Error".to_owned(),
                    fields: vec!["message".to_owned()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: err_body,
            },
        ],
    }
}

pub(super) fn arg_key(
    arg: &super::ast::DartArg,
    positional: &[String],
    pos_idx: &mut usize,
) -> String {
    if let Some(name) = &arg.name {
        return name.clone();
    }
    let idx = *pos_idx;
    *pos_idx += 1;
    positional
        .get(idx)
        .cloned()
        .unwrap_or_else(|| format!("_{}", *pos_idx))
}

pub(super) fn match_or_default(
    value: Expr,
    pattern: Pattern,
    matched: Expr,
    otherwise: Expr,
) -> Expr {
    let fallback = fallback_pattern(&pattern);
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern,
                body: matched,
            },
            MatchArm {
                pattern: fallback,
                body: otherwise,
            },
        ],
    }
}

pub(super) fn failure_wildcard() -> Pattern {
    Pattern::Constructor {
        name: "Error".to_owned(),
        fields: vec!["message".to_owned()],
        sub_patterns: vec![Pattern::Wildcard],
    }
}

fn success_wildcard() -> Pattern {
    Pattern::Constructor {
        name: "Success".to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: vec![Pattern::Wildcard],
    }
}

pub(super) fn pattern_is_irrefutable(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wildcard | Pattern::Binding(_) => true,
        Pattern::Or(alts) => alts.iter().any(pattern_is_irrefutable),
        _ => false,
    }
}

/// The two cases of `Result` and of `Option` (Dart's `T?`): a fallback
/// covers the other case of whichever a pattern names.
const CASE_PAIRS: [(&str, &str); 2] = [("Success", "Error"), ("Some", "None")];

fn other_case(name: &str) -> Option<&'static str> {
    CASE_PAIRS.iter().find_map(|(a, b)| {
        if name == *a {
            Some(*b)
        } else if name == *b {
            Some(*a)
        } else {
            None
        }
    })
}

fn case_wildcard(name: &str) -> Pattern {
    match name {
        "Success" => success_wildcard(),
        "Error" => failure_wildcard(),
        "Some" => nullable::some_pat(Pattern::Wildcard),
        _ => nullable::none_pat(),
    }
}

fn either_case_wildcard(name: &str) -> Pattern {
    match other_case(name) {
        Some(other) => Pattern::Or(vec![case_wildcard(name), case_wildcard(other)]),
        None => Pattern::Wildcard,
    }
}

fn pattern_mentions_result(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Constructor {
            name, sub_patterns, ..
        } => other_case(name).is_some() || sub_patterns.iter().any(pattern_mentions_result),
        Pattern::Structural { fields, .. } => {
            fields.iter().any(|(_, sub)| pattern_mentions_result(sub))
        }
        Pattern::Or(alts) => alts.iter().any(pattern_mentions_result),
        Pattern::List { elements, .. } => elements.iter().any(pattern_mentions_result),
        _ => false,
    }
}

/// The first `Result` or `Option` case a pattern names, at any depth.
fn first_case(pattern: &Pattern) -> Option<&str> {
    match pattern {
        Pattern::Constructor {
            name, sub_patterns, ..
        } => other_case(name)
            .map(|_| name.as_str())
            .or_else(|| sub_patterns.iter().find_map(first_case)),
        Pattern::Structural { fields, .. } => fields.iter().find_map(|(_, sub)| first_case(sub)),
        Pattern::Or(alts) => alts.iter().find_map(first_case),
        Pattern::List { elements, .. } => elements.iter().find_map(first_case),
        _ => None,
    }
}

/// Both cases of the family `pattern` names.
fn either_wildcard(pattern: &Pattern) -> Pattern {
    first_case(pattern).map_or(Pattern::Wildcard, either_case_wildcard)
}

fn is_irrefutable_case(pattern: &Pattern) -> Option<&str> {
    match pattern {
        Pattern::Constructor {
            name, sub_patterns, ..
        } if other_case(name).is_some() && sub_patterns.iter().all(pattern_is_irrefutable) => {
            Some(name.as_str())
        }
        _ => None,
    }
}

fn rewrite_switch_wildcard_arm(arms: &mut [MatchArm]) {
    let Some((last, earlier)) = arms.split_last_mut() else {
        return;
    };
    let Some(mentioned) = earlier
        .iter()
        .find(|arm| pattern_mentions_result(&arm.pattern))
    else {
        return;
    };
    if !matches!(last.pattern, Pattern::Wildcard) {
        return;
    }
    let covered = earlier
        .iter()
        .find_map(|arm| is_irrefutable_case(&arm.pattern));
    last.pattern = match covered.and_then(other_case) {
        Some(other) => case_wildcard(other),
        None => either_wildcard(&mentioned.pattern),
    };
}

fn fallback_structural(fields: &[(String, Pattern)], open: bool) -> Pattern {
    let refutable_count = fields
        .iter()
        .filter(|(_, sub)| !pattern_is_irrefutable(sub))
        .count();
    let fields = fields
        .iter()
        .map(|(name, sub)| {
            let next = if !pattern_mentions_result(sub) {
                Pattern::Wildcard
            } else if refutable_count == 1 {
                fallback_pattern(sub)
            } else {
                either_wildcard(sub)
            };
            (name.clone(), next)
        })
        .collect();
    Pattern::Structural { fields, open }
}

/// The arm that covers what `pattern` leaves: the other case when `pattern`
/// matches a whole `Result`/`Option` case, else both cases or `_`.
pub(super) fn fallback_pattern(pattern: &Pattern) -> Pattern {
    match pattern {
        Pattern::Constructor { name, .. } if other_case(name).is_some() => {
            match is_irrefutable_case(pattern).and_then(other_case) {
                Some(other) => case_wildcard(other),
                None => either_case_wildcard(name),
            }
        }
        Pattern::Structural { fields, open } if pattern_mentions_result(pattern) => {
            fallback_structural(fields, *open)
        }
        Pattern::Or(alts) if alts.iter().any(pattern_mentions_result) => either_wildcard(pattern),
        _ => Pattern::Wildcard,
    }
}

pub(super) fn match_success(
    value: Expr,
    sub: Option<Pattern>,
    on_success: Expr,
    on_other: Expr,
) -> Expr {
    let pattern = sub.map_or_else(success_value_pat, success_pat);
    match_or_default(value, pattern, on_success, on_other)
}

pub(super) fn negate_if(negated: bool, expr: Expr) -> Expr {
    if negated {
        Expr::Unary {
            op: "!".to_owned(),
            operand: Box::new(expr),
        }
    } else {
        expr
    }
}

pub(super) fn bin_op(op: &str, left: Expr, right: Expr, position: Option<Position>) -> Expr {
    Expr::Binary {
        op: op.to_owned(),
        left: Box::new(left),
        right: Box::new(right),
        position,
    }
}

pub(super) fn let_stmt(name: &str, value: Expr, position: Option<Position>) -> Stmt {
    Stmt::Let {
        name: name.to_owned(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position,
    }
}

impl Lowerer<'_> {
    /// A fresh site for a synthetic temporary: the checker records a `let`'s
    /// type by function and position, so a temp sharing a statement's position
    /// with another binding (`let xs = { let idx = 1; set(xs, idx, v) }`) would
    /// read that binding's type. Each temp gets its own ordinal above every
    /// source column, so no two sites in a file coincide.
    pub(super) fn temp_pos(&mut self, pos: Position) -> Position {
        const SYNTHETIC_COLUMN: u32 = 0x8000_0000;
        self.temp_seq = self.temp_seq.saturating_add(1);
        Position {
            line: pos.line,
            column: SYNTHETIC_COLUMN | self.temp_seq,
        }
    }

    pub(super) fn let_block(&mut self, name: &str, value: Expr, body: Expr, pos: Position) -> Expr {
        let site = self.temp_pos(pos);
        Expr::Block {
            statements: vec![let_stmt(name, value, Some(site))],
            value: Some(Box::new(body)),
            position: Some(pos),
        }
    }

    pub(super) fn let2_block(
        &mut self,
        (n1, v1): (&str, Expr),
        (n2, v2): (&str, Expr),
        body: Expr,
        pos: Position,
    ) -> Expr {
        let (s1, s2) = (self.temp_pos(pos), self.temp_pos(pos));
        Expr::Block {
            statements: vec![let_stmt(n1, v1, Some(s1)), let_stmt(n2, v2, Some(s2))],
            value: Some(Box::new(body)),
            position: Some(pos),
        }
    }
}

pub(super) fn unfilled_call() -> Expr {
    Expr::Call {
        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
            nullable::UNFILLED_PATH,
        ))),
        arguments: Vec::new(),
        named_arguments: Vec::new(),
    }
}

pub(super) fn field_access_ident(record: &str, field: &str) -> Expr {
    Expr::FieldAccess {
        target: Box::new(Expr::Identifier(record.to_owned())),
        field: field.to_owned(),
    }
}

pub(super) fn param(name: &str, ty: Option<osprey_ast::TypeExpr>) -> Parameter {
    Parameter {
        name: name.to_owned(),
        ty,
        inline_constraint: false,
    }
}

pub(super) fn plain_fn(
    name: String,
    type_params: Vec<osprey_ast::TypeParam>,
    mut parameters: Vec<Parameter>,
    return_type: Option<osprey_ast::TypeExpr>,
    body: Expr,
    position: Option<Position>,
) -> Stmt {
    for parameter in &mut parameters {
        parameter.ty = parameter.ty.take().map(super::synthetic_type);
    }
    Stmt::Function {
        name,
        type_params,
        parameters,
        return_type: return_type.map(super::synthetic_type),
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body,
        doc: None,
        position,
    }
}

pub(super) fn instance_field_names(class: &super::ast::DartClass) -> Vec<String> {
    class
        .fields
        .iter()
        .filter(|f| !f.is_static)
        .map(|f| f.name.clone())
        .collect()
}

pub(super) fn collect_class_static_getters(
    class: &super::ast::DartClass,
    out: &mut std::collections::BTreeSet<String>,
) {
    for field in class.fields.iter().filter(|f| f.is_static) {
        if field
            .init
            .as_ref()
            .is_some_and(|init| !super::lower::is_const_dart_expr(init))
        {
            let _ = out.insert(format!("{}_{}", class.name, field.name));
        }
    }
    for method in class.methods.iter().filter(|m| m.is_static && m.is_getter) {
        let _ = out.insert(format!("{}_{}", class.name, method.name));
    }
}

/// Split a Dart import/export URI into `(package_name_if_any, file_stem)`.
pub(super) fn split_dart_uri(uri: &str) -> (Option<&str>, &str) {
    let (pkg, file_part) = if let Some(rest) = uri.strip_prefix("package:") {
        let mut parts = rest.splitn(2, '/');
        let pkg = parts.next().unwrap_or("");
        (Some(pkg), parts.next().unwrap_or(pkg))
    } else {
        (None, uri)
    };
    let stem = file_part
        .rsplit('/')
        .next()
        .unwrap_or(file_part)
        .strip_suffix(".dart")
        .unwrap_or(file_part);
    (pkg, stem)
}

impl Lowerer<'_> {
    pub(super) fn has_type_named(&self, target: &DartExpr, expected: &str) -> bool {
        self.expression_type_hint(target).is_some_and(|ty| {
            matches!(
                DartType::non_nullable(&ty),
                DartType::Named { name, .. } if name == expected
            )
        })
    }

    fn restore_binding(&mut self, name: &str, previous: Option<&Option<DartType>>) {
        match previous {
            Some(prev) => drop(self.bindings.insert(name.to_owned(), prev.clone())),
            None => drop(self.bindings.remove(name)),
        }
    }

    pub(super) fn first_arg_or(
        &mut self,
        args: &[super::ast::DartArg],
        default: impl FnOnce() -> Expr,
    ) -> Expr {
        args.first()
            .map_or_else(default, |a| self.lower_expr(&a.value))
    }

    pub(super) fn arg_str_or_empty(&mut self, args: &[super::ast::DartArg], idx: usize) -> Expr {
        args.get(idx)
            .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value))
    }

    pub(super) fn default_expr_for_type(
        &mut self,
        ty: Option<&DartType>,
        list_pos: Option<Position>,
        void_as_unit: bool,
        fallback: Expr,
    ) -> Expr {
        match ty {
            Some(DartType::Nullable(_)) => nullable::null_expr(),
            Some(DartType::Named { name, .. }) => match name.as_str() {
                "int" => Expr::Integer(0),
                "double" | "num" => Expr::Float(0.0),
                "bool" => Expr::Bool(false),
                "String" => Expr::Str(String::new()),
                "List" | "Iterable" | "Set" => Expr::List(Vec::new(), list_pos),
                "Map" => Expr::Map(Vec::new()),
                "void" if void_as_unit => Expr::Block {
                    statements: Vec::new(),
                    value: None,
                    position: None,
                },
                _ => {
                    self.raises_null_check = true;
                    unfilled_call()
                }
            },
            _ => fallback,
        }
    }

    pub(super) fn lower_class_static_members(
        &mut self,
        class: &super::ast::DartClass,
        out: &mut Vec<Stmt>,
    ) {
        for field in class.fields.iter().filter(|f| f.is_static) {
            self.lower_static_field(&class.name, field, out);
        }
        for method in class.methods.iter().filter(|m| m.is_static) {
            if let Some(mut stmt) = self.lower_function(method, None) {
                if let Stmt::Function { name, .. } = &mut stmt {
                    *name = format!("{}_{name}", class.name);
                }
                out.push(stmt);
            }
        }
    }
}

fn build_list_set_helper_fn(
    helper: &str,
    type_scope: &[String],
    list_ty: Option<osprey_ast::TypeExpr>,
    elem_ty: Option<osprey_ast::TypeExpr>,
    pos: Position,
) -> Stmt {
    let xs_param = Expr::Identifier("__dart#xs".to_owned());
    let idx_param = Expr::Identifier("__dart#idx".to_owned());
    let next_param = Expr::Identifier("__dart#next".to_owned());
    let i_ident = Expr::Identifier("__dart#i".to_owned());
    let acc_ident = Expr::Identifier("__dart#acc".to_owned());
    let i_plus_one = positional_call("wrapAdd", vec![i_ident.clone(), Expr::Integer(1)]);
    let keep_item = Expr::Match {
        value: Box::new(positional_call(
            "listGet",
            vec![xs_param.clone(), i_ident.clone()],
        )),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: positional_call(
                    helper,
                    vec![
                        xs_param.clone(),
                        idx_param.clone(),
                        next_param.clone(),
                        i_plus_one.clone(),
                        positional_call(
                            "listAppend",
                            vec![acc_ident.clone(), Expr::Identifier("value".to_owned())],
                        ),
                    ],
                ),
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Error".to_owned(),
                    fields: vec!["message".to_owned()],
                    sub_patterns: vec![Pattern::Wildcard],
                },
                body: acc_ident.clone(),
            },
        ],
    };
    let replace_item = positional_call(
        helper,
        vec![
            xs_param.clone(),
            idx_param.clone(),
            next_param.clone(),
            i_plus_one,
            positional_call("listAppend", vec![acc_ident.clone(), next_param]),
        ],
    );
    let step = crate::desugar::bool_match(
        Expr::Binary {
            op: "==".to_owned(),
            left: Box::new(i_ident.clone()),
            right: Box::new(idx_param),
            position: Some(pos),
        },
        replace_item,
        keep_item,
    );
    let loop_body = crate::desugar::bool_match(
        Expr::Binary {
            op: "==".to_owned(),
            left: Box::new(i_ident),
            right: Box::new(positional_call("listLength", vec![xs_param])),
            position: Some(pos),
        },
        acc_ident,
        step,
    );
    let p = |name: &str, ty| Parameter {
        name: name.to_owned(),
        ty,
        inline_constraint: false,
    };
    let int_ty = Some(osprey_ast::TypeExpr::named("int"));
    Stmt::Function {
        name: helper.to_owned(),
        type_params: super::lower::lower_type_params(type_scope),
        parameters: vec![
            p("__dart#xs", list_ty.clone()),
            p("__dart#idx", int_ty.clone()),
            p("__dart#next", elem_ty),
            p("__dart#i", int_ty),
            p("__dart#acc", list_ty.clone()),
        ],
        return_type: list_ty,
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body: loop_body,
        doc: None,
        position: Some(pos),
    }
}
