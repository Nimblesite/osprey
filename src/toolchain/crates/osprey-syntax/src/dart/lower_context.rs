//! Declared Dart types used to resolve contextual enum shorthand.
use super::ast::{DartExpr, DartField, DartParam, DartType};
use super::lower::{enum_variant_name, Lowerer};
use osprey_ast::{Expr, Position};
use std::collections::BTreeMap;

impl Lowerer<'_> {
    pub(super) fn install_field_types(
        &mut self,
        fields: &[DartField],
    ) -> BTreeMap<String, DartType> {
        let types = fields
            .iter()
            .filter(|field| !field.is_static)
            .filter_map(|field| {
                let ty = field.ty.clone().or_else(|| {
                    field
                        .init
                        .as_ref()
                        .and_then(|e| self.expression_type_hint(e))
                })?;
                Some((field.name.clone(), ty))
            })
            .collect();
        std::mem::replace(&mut self.field_types, types)
    }

    pub(super) fn install_parameter_types(
        &mut self,
        params: &[DartParam],
    ) -> BTreeMap<String, Option<DartType>> {
        let previous = self.bindings.clone();
        for param in params {
            self.drop_mirror(&param.name);
        }
        self.bindings.extend(
            params
                .iter()
                .map(|param| (param.name.clone(), param.ty.clone())),
        );
        previous
    }

    pub(super) fn enum_context(&self, expr: &DartExpr) -> Option<String> {
        let DartType::Named { name, .. } = self.declared_expression_type(expr)? else {
            return None;
        };
        Some(name.clone())
    }

    pub(super) fn declared_expression_type<'b>(
        &'b self,
        expr: &'b DartExpr,
    ) -> Option<&'b DartType> {
        match expr {
            DartExpr::Ident(name) if let Some(declared) = self.unset_type(name) => Some(declared),
            DartExpr::Ident(name) => match self.bindings.get(name) {
                Some(ty) => ty.as_ref(),
                None => self
                    .local_cell(name)
                    .map(|cell| &cell.ty)
                    .or_else(|| self.field_types.get(name))
                    .or_else(|| {
                        self.class_scope.and_then(|cls| {
                            cls.methods
                                .iter()
                                .find(|m| !m.is_static && m.is_getter && m.name == *name)
                                .and_then(|m| m.return_type.as_ref())
                                .or_else(|| {
                                    cls.fields
                                        .iter()
                                        .find(|f| f.is_static && f.name == *name)
                                        .and_then(|f| f.ty.as_ref())
                                })
                        })
                    })
                    .or_else(|| self.project.and_then(|p| p.top_var_types.get(name))),
            },
            DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(name) if name == "this") => {
                self.field_types.get(field)
            }
            DartExpr::List(_, _, Some(ty)) if has_arguments(ty) => Some(ty),
            DartExpr::CascadeReceiver(_) => {
                self.bindings.get(self.cascade_receiver.as_ref()?)?.as_ref()
            }
            DartExpr::Index { target, .. } => self.list_element_type(target),
            _ => None,
        }
    }

    pub(super) fn list_element_type<'b>(
        &'b self,
        expression: &'b DartExpr,
    ) -> Option<&'b DartType> {
        let DartType::Named { name, args, .. } = self.declared_expression_type(expression)? else {
            return None;
        };
        (name == "List").then_some(args.first()).flatten()
    }

    pub(super) fn expression_type_hint(&self, expression: &DartExpr) -> Option<DartType> {
        if self.math_constant(expression).is_some() {
            return Some(DartType::Named {
                name: "double".to_owned(),
                args: Vec::new(),
                pos: Position::default(),
            });
        }
        if let Some(ty) = self.declared_expression_type(expression) {
            return Some(ty.clone());
        }
        match expression {
            DartExpr::Ident(name) => self.ident_type_hint(name),
            DartExpr::Cast { ty, .. } => Some(ty.clone()),
            DartExpr::Assign {
                target, op, value, ..
            } => match op.as_deref() {
                None => self
                    .expression_type_hint(value)
                    .or_else(|| self.expression_type_hint(target)),
                Some("??") => {
                    let filled = self.expression_type_hint(value);
                    let nullable = matches!(filled, Some(DartType::Nullable(_)));
                    let ty = self.expression_type_hint(target)?;
                    Some(if nullable {
                        ty
                    } else {
                        ty.non_nullable().clone()
                    })
                }
                Some(_) => self.expression_type_hint(target),
            },
            DartExpr::Index { .. } | DartExpr::Map(..) | DartExpr::MapElements(..) => {
                self.map_type_hint(expression)
            }
            DartExpr::NullCheck(value, _) => match self.expression_type_hint(value)? {
                DartType::Nullable(inner) => Some(*inner),
                existing => Some(existing),
            },
            DartExpr::Field { target, field } => self.field_type_hint(target, field),
            DartExpr::Call {
                callee,
                type_args,
                pos,
                ..
            } => self.call_type_hint(callee, type_args, *pos, expression),
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => self.null_aware_type(target, binder, rest),
            DartExpr::List(items, super::constants::Written { pos, .. }, untyped) => {
                let element = self.literal_element(items);
                Some(match untyped {
                    Some(_) => super::collection_sets::set_of(element, *pos),
                    None => DartType::Named {
                        name: "List".to_owned(),
                        args: vec![element?],
                        pos: *pos,
                    },
                })
            }
            DartExpr::Int(_) => Some(literal_type("int")),
            DartExpr::Float(_) => Some(literal_type("double")),
            DartExpr::Bool(_) | DartExpr::Is { .. } => Some(literal_type("bool")),
            DartExpr::Str(_) | DartExpr::Interpolated(_) => Some(literal_type("String")),
            DartExpr::Cascade { target, .. } => self.expression_type_hint(target),
            // Unary minus and `~` keep their numeric operand's type.
            DartExpr::Unary { op, operand } if op == "-" || op == "~" => {
                self.expression_type_hint(operand)
            }
            DartExpr::Unary { op, .. } if op == "!" => Some(literal_type("bool")),
            DartExpr::Binary {
                op, left, right, ..
            } => self.binary_type_hint(op, left, right),
            DartExpr::Ternary {
                then_expr,
                else_expr,
                ..
            } => self.ternary_type_hint(then_expr, else_expr),
            DartExpr::SwitchExpr { arms, .. }
                if arms.iter().any(|arm| matches!(arm.body, DartExpr::Null)) =>
            {
                Some(self.nullable_switch_type(arms))
            }
            DartExpr::SwitchExpr { arms, .. } => {
                let hints = || arms.iter().map(|arm| self.expression_type_hint(&arm.body));
                let first = hints().flatten().next();
                first.map(|ty| super::iterables::among(ty, hints()))
            }
            _ => self.constructor_type(expression),
        }
    }

    /// A switch with a `null` arm is a `T?` of its first typed arm.
    fn nullable_switch_type(&self, arms: &[super::ast::DartSwitchArm]) -> DartType {
        let plain = arms
            .iter()
            .find_map(|arm| self.expression_type_hint(&arm.body));
        match plain {
            Some(nullable @ DartType::Nullable(_)) => nullable,
            plain => DartType::Nullable(Box::new(
                plain.unwrap_or_else(|| named_dart_type("dynamic", Position::default())),
            )),
        }
    }

    /// An identifier's type: an extension's `first`/`last`/`single` element,
    /// else a static field of the enclosing class.
    fn ident_type_hint(&self, name: &str) -> Option<DartType> {
        if self.class_scope.is_none()
            && matches!(name, "first" | "last" | "single")
            && let Some(Some(DartType::Named {
                name: on_name,
                args,
                ..
            })) = self.bindings.get("this")
            && matches!(on_name.as_str(), "List" | "Iterable" | "Set")
        {
            return args.first().cloned();
        }
        let cls = self.class_scope?;
        let field = cls.fields.iter().find(|f| f.is_static && f.name == name)?;
        if let Some(ty) = &field.ty {
            return Some(ty.clone());
        }
        if let Some(DartExpr::List(_, super::constants::Written { pos, .. }, _)) = &field.init {
            return Some(DartType::Named {
                name: "List".to_owned(),
                args: vec![DartType::Named {
                    name: cls.name.clone(),
                    args: Vec::new(),
                    pos: *pos,
                }],
                pos: *pos,
            });
        }
        None
    }

    /// `c ? a : b` is a `T?` when either branch is `null` or a `T?`
    /// ([FLAVOR-DART-NULLABLE]); otherwise the branches' shared type.
    fn ternary_type_hint(&self, then_expr: &DartExpr, else_expr: &DartExpr) -> Option<DartType> {
        let hints = [then_expr, else_expr].map(|branch| self.expression_type_hint(branch));
        let has_null = matches!(then_expr, DartExpr::Null) || matches!(else_expr, DartExpr::Null);
        let nullable = hints
            .iter()
            .flatten()
            .find(|ty| matches!(ty, DartType::Nullable(_)));
        let plain = hints.iter().flatten().next().cloned();
        let plain = plain.map(|ty| {
            if has_null {
                ty
            } else {
                super::iterables::among(ty, hints.iter().cloned())
            }
        });
        match (nullable, has_null) {
            (Some(ty), _) => Some(ty.clone()),
            (None, true) => {
                Some(DartType::Nullable(Box::new(plain.unwrap_or_else(|| {
                    named_dart_type("dynamic", Position::default())
                }))))
            }
            (None, false) => plain,
        }
    }

    /// Which branches of a `T?` conditional are plain and lift into `Some`.
    pub(super) fn ternary_lifts(&self, then_expr: &DartExpr, else_expr: &DartExpr) -> (bool, bool) {
        if !matches!(
            self.ternary_type_hint(then_expr, else_expr),
            Some(DartType::Nullable(_))
        ) {
            return (false, false);
        }
        let plain = |branch: &DartExpr| {
            !matches!(branch, DartExpr::Null)
                && !matches!(
                    self.expression_type_hint(branch),
                    Some(DartType::Nullable(_))
                )
        };
        (plain(then_expr), plain(else_expr))
    }

    fn binary_type_hint(&self, op: &str, left: &DartExpr, right: &DartExpr) -> Option<DartType> {
        let named = |name: &str| DartType::Named {
            name: name.to_owned(),
            args: Vec::new(),
            pos: Position { line: 1, column: 1 },
        };
        match op {
            "/" => Some(named("double")),
            "~/" | "&" | "|" | "^" | "<<" | ">>" | ">>>" => Some(named("int")),
            "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||" => Some(named("bool")),
            "??" => {
                let kept = self
                    .expression_type_hint(left)
                    .map(|ty| ty.non_nullable().clone());
                if self.is_never_null(left) || kept.as_ref().is_some_and(is_erased_type) {
                    return kept;
                }
                if self.is_open_fallback(left, right) {
                    return Some(named("double"));
                }
                self.expression_type_hint(right)
                    .map(|ty| super::iterables::among(ty, [kept]))
            }
            "+" | "-" | "*" | "%" => {
                let lh = self.expression_type_hint(left);
                let rh = self.expression_type_hint(right);
                let is = |h: &Option<DartType>, want: &str| matches!(h.as_ref().map(DartType::non_nullable), Some(DartType::Named { name, .. }) if name == want);
                if is(&lh, "double") || is(&rh, "double") {
                    Some(named("double"))
                } else if op == "+" && (is(&lh, "String") || is(&rh, "String")) {
                    Some(named("String"))
                } else if op == "+" && is(&lh, "List") {
                    lh
                } else if is(&lh, "int") || is(&rh, "int") {
                    Some(named("int"))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn field_type_hint(&self, target: &DartExpr, field: &str) -> Option<DartType> {
        if matches!(field, "sign" | "isEven" | "isOdd")
            && let Some(DartType::Named { name, .. }) = self
                .expression_type_hint(target)
                .as_ref()
                .map(DartType::non_nullable)
            && let Some(ret) = super::numbers::number_method_type(name, field)
        {
            return Some(named_dart_type(ret, Position::default()));
        }
        // `Enum.case` is a value of `Enum`, so `Enum.case.field` reads the enum's field getter.
        if let DartExpr::Ident(owner) = target
            && !self.is_local(owner)
            && (self
                .project
                .and_then(|p| p.enum_members.get(owner))
                .is_some_and(|cases| cases.contains(field))
                || self.enum_names.contains(owner))
        {
            return Some(DartType::Named {
                name: owner.clone(),
                args: Vec::new(),
                pos: Position::default(),
            });
        }
        if let DartExpr::Ident(owner) = target
            && let Some((_, cls)) = self.project.and_then(|p| p.classes.get(owner))
        {
            if let Some(ty) = cls
                .fields
                .iter()
                .find(|f| f.is_static && f.name == field)
                .and_then(|f| f.ty.as_ref())
            {
                return Some(ty.clone());
            }
            if let Some(ty) = cls
                .methods
                .iter()
                .find(|m| m.is_static && m.is_getter && m.name == field)
                .and_then(|m| m.return_type.as_ref())
            {
                return Some(ty.clone());
            }
        }
        let owner = self.expression_type_hint(target)?;
        if matches!(field, "first" | "last" | "single")
            && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
        {
            return Some(elem.clone());
        }
        if matches!(field, "firstOrNull" | "lastOrNull" | "singleOrNull")
            && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
        {
            let elem = elem.non_nullable().clone();
            return Some(DartType::Nullable(Box::new(elem)));
        }
        if field == "iterator"
            && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
        {
            return Some(DartType::Named {
                name: "Iterator".to_owned(),
                args: vec![elem.clone()],
                pos: Position::default(),
            });
        }
        if field == "reversed"
            && let Some(view) = Self::view_type(&owner, field)
        {
            return Some(view);
        }
        if let Some(core_ty) = core_member_type(&owner, field) {
            return Some(core_ty);
        }
        if let Some(ty) = self
            .project
            .and_then(|p| p.instance_member_type(&owner, field))
        {
            return Some(ty);
        }
        match DartType::non_nullable(&owner) {
            DartType::Named { name, .. } => self
                .local_member_types
                .get(&(name.clone(), field.to_owned()))
                .cloned(),
            _ => None,
        }
    }

    fn call_type_hint(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
        pos: Position,
        expression: &DartExpr,
    ) -> Option<DartType> {
        if let Some(init) = fold_initial(callee, expression) {
            return self.expression_type_hint(init);
        }
        if let DartExpr::Ident(name) = callee
            && !self.is_local(name)
        {
            if let Some(cls) = self.class_scope
                && let Some(ret) = cls
                    .methods
                    .iter()
                    .find(|m| m.name == *name)
                    .and_then(|m| m.return_type.as_ref())
            {
                return Some(ret.clone());
            }
            if let DartExpr::Call { args, .. } = expression
                && let Some(ret) = self.generic_fn_return_type(name, type_args, args)
            {
                return Some(ret);
            }
            if let Some(ret) = self.project.and_then(|p| p.top_fn_returns.get(name)) {
                return Some(ret.clone());
            }
            if matches!(
                name.as_str(),
                "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap"
            ) {
                return Some(DartType::Named {
                    name: name.clone(),
                    args: type_args.to_vec(),
                    pos,
                });
            }
        }
        if let Some(ty) = self.math_call_type(callee, pos) {
            return Some(ty);
        }
        if let Some(ty) = self.entry_call_type(expression) {
            return Some(ty);
        }
        if let DartExpr::Call { args, .. } = expression
            && let Some(made) = self.made_with_function(callee, type_args, args)
        {
            return Some(made);
        }
        if let DartExpr::Call { args, .. } = expression
            && let Some(copy) = self.copied_collection_type(callee, type_args, args)
        {
            return Some(copy);
        }
        if let DartExpr::Call { args, .. } = expression
            && let Some(ret) = self.generic_call_return_type(callee, type_args, args)
        {
            return Some(ret);
        }
        if let DartExpr::Field { target, field } = callee
            && let Some(ret) = self.method_call_type_hint(target, field, type_args, pos)
        {
            return Some(ret);
        }
        if let Some(callee_ty) = self.expression_type_hint(callee)
            && let Some((_, ret)) = self.resolve_fn_signature(&callee_ty)
        {
            return Some(ret);
        }
        self.constructor_type(expression)
    }

    /// What a call to a family's generic method answers: its return type at the
    /// type arguments the call fixes ([FLAVOR-DART-GENERIC-VTABLE-METHODS]).
    fn generic_call_return_type(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
        args: &[super::ast::DartArg],
    ) -> Option<DartType> {
        let DartExpr::Field { target, field } = callee else {
            return None;
        };
        let (_, method) = self.family_generic_method(target, field)?;
        self.instantiated_return_type(&method, type_args, args)
    }

    /// What a call to the generic function `name` answers, where the call
    /// fixes its type arguments.
    fn generic_fn_return_type(
        &self,
        name: &str,
        type_args: &[DartType],
        args: &[super::ast::DartArg],
    ) -> Option<DartType> {
        let function = self.project?.generic_fns.get(name)?;
        self.instantiated_return_type(function, type_args, args)
    }

    fn instantiated_return_type(
        &self,
        function: &super::ast::DartFn,
        type_args: &[DartType],
        args: &[super::ast::DartArg],
    ) -> Option<DartType> {
        let ret = function.return_type.as_ref()?;
        let fixed = self.generic_instantiation(function, type_args, args).ok()?;
        let params = function.type_params.iter().cloned();
        Some(substitute_type(ret, &params.zip(fixed).collect()))
    }

    /// Whether `ty` names a type parameter: one in scope, or one of a generic
    /// function that a call leaves open.
    pub(super) fn is_open(&self, ty: &DartType) -> bool {
        let declared = self.project.into_iter().flat_map(|project| {
            let params = project.generic_fns.values().flat_map(|f| &f.type_params);
            params.filter(|name| !project.classes.contains_key(*name))
        });
        let mut open = self.type_scope.iter().chain(declared);
        open.any(|name| super::local_slots::names_type(ty, name))
    }

    fn static_call_type_hint(&self, owner: &str, field: &str, pos: Position) -> Option<DartType> {
        match (owner, field) {
            ("Uri", "parse" | "https" | "http") => Some(named_dart_type("Uri", pos)),
            ("Uri", "tryParse") => Some(DartType::Nullable(Box::new(named_dart_type("Uri", pos)))),
            ("RangeError", "checkValidRange" | "checkNotNegative") | ("int", "parse") => {
                Some(named_dart_type("int", pos))
            }
            _ => self
                .project
                .and_then(|p| p.top_fn_returns.get(&format!("{owner}_{field}")))
                .cloned(),
        }
    }

    fn method_call_type_hint(
        &self,
        target: &DartExpr,
        field: &str,
        type_args: &[DartType],
        pos: Position,
    ) -> Option<DartType> {
        if let DartExpr::Ident(owner) = target
            && let Some(ret) = self.static_call_type_hint(owner, field, pos)
        {
            return Some(ret);
        }
        if let Some(found) = looked_up_type(field, type_args, pos) {
            return Some(found);
        }
        if self.declares_member(target, field) {
            return self.declared_member_type(target, field);
        }
        if let Some(DartType::Named { name, .. }) = self
            .expression_type_hint(target)
            .as_ref()
            .map(DartType::non_nullable)
            && let Some(ret) = super::numbers::number_method_type(name, field)
        {
            return Some(named_dart_type(ret, pos));
        }
        if let ("whereType", [element]) = (field, type_args) {
            return Some(super::iterables::iterable_of(element.clone()));
        }
        if field == "split" {
            return Some(DartType::Named {
                name: "List".to_owned(),
                args: vec![named_dart_type("String", pos)],
                pos,
            });
        }
        if field == "cast" && !type_args.is_empty() {
            if let Some(owner) = self.expression_type_hint(target)
                && let DartType::Named { name, .. } = DartType::non_nullable(&owner)
                && !matches!(name.as_str(), "Object" | "dynamic")
            {
                return Some(DartType::Named {
                    name: name.clone(),
                    args: type_args.to_vec(),
                    pos,
                });
            }
            if type_args.len() == 1 {
                return Some(DartType::Named {
                    name: "List".to_owned(),
                    args: type_args.to_vec(),
                    pos,
                });
            }
        }
        if matches!(
            field,
            "toString"
                | "trim"
                | "trimLeft"
                | "trimRight"
                | "toLowerCase"
                | "toUpperCase"
                | "substring"
                | "replaceAll"
                | "replaceFirst"
                | "replaceFirstMapped"
                | "join"
        ) {
            return Some(named_dart_type("String", pos));
        }
        let owner = self.expression_type_hint(target)?;
        if let Some(elem) = super::stdlib_methods::list_element_of(&owner) {
            if matches!(
                field,
                "firstWhere" | "lastWhere" | "singleWhere" | "elementAt"
            ) {
                return Some(elem.clone());
            }
            if let Some(view) = Self::view_type(&owner, field) {
                return Some(view);
            }
            if field == "toList" {
                return Some(super::built::list_of(elem.clone()));
            }
            if matches!(field, "toSet" | "union" | "intersection" | "difference") {
                return Some(super::collection_sets::set_of(Some(elem.clone()), pos));
            }
        }
        if let Some(ret) = core_method_return_type(&owner, field) {
            return Some(ret);
        }
        self.declared_member_type(target, field)
    }

    /// What calling the member `field` of `target`'s own class answers.
    fn declared_member_type(&self, target: &DartExpr, field: &str) -> Option<DartType> {
        let owner = self.expression_type_hint(target)?;
        let project = self.project?;
        // Calling a function-typed field or getter yields what the function
        // returns, not the function (#732).
        project.instance_method_return(&owner, field).or_else(|| {
            let member = project.instance_member_type(&owner, field)?;
            Some(
                self.resolve_fn_signature(&member)
                    .map_or(member, |(_, ret)| ret),
            )
        })
    }

    fn null_aware_type(
        &self,
        target: &DartExpr,
        binder: &str,
        rest: &DartExpr,
    ) -> Option<DartType> {
        let DartType::Nullable(owner) = self.expression_type_hint(target)? else {
            return None;
        };
        let present = DartExpr::Cast {
            expr: Box::new(target.clone()),
            ty: *owner,
            pos: Position::default(),
        };
        let mut rest = rest.clone();
        *chain_start(&mut rest, binder)? = present;
        match self.expression_type_hint(&rest)? {
            DartType::Named { name, .. } if name == "void" => None,
            nullable @ DartType::Nullable(_) => Some(nullable),
            ty => Some(DartType::Nullable(Box::new(ty))),
        }
    }

    pub(super) fn constructor_type(&self, expression: &DartExpr) -> Option<DartType> {
        let DartExpr::Call {
            callee,
            type_args,
            args,
            pos,
        } = expression
        else {
            return None;
        };
        let (owner, member) = constructor_target(callee)?;
        if self.is_local(owner) {
            return None;
        }
        let named = || DartType::Named {
            name: owner.to_owned(),
            args: type_args.clone(),
            pos: *pos,
        };
        let Some((_, class)) = self.project?.classes.get(owner) else {
            let core = super::core_errors::builds_core_error(owner, member)
                || (member.is_none() && super::core_refusals::is_known_class(owner));
            return core.then(named);
        };
        let declared = member.is_none()
            || class
                .constructors
                .iter()
                .any(|ctor| ctor.named.as_deref() == member);
        if type_args.is_empty() && !class.type_params.is_empty() {
            return self.inferred_instance(class, member, args, *pos);
        }
        (declared && class.type_params.len() == type_args.len()).then(named)
    }

    pub(super) fn enum_has_member(&self, class: &str, member: &str) -> bool {
        self.project
            .and_then(|index| index.enum_members.get(class))
            .is_some_and(|members| members.contains(member))
    }

    /// What `owner.member` is called: a case of an enum, or a static member.
    pub(super) fn static_name(&self, owner: &str, member: &str) -> String {
        let case = match self.project {
            Some(_) => self.enum_has_member(owner, member),
            None => self.enum_names.contains(owner),
        };
        if case {
            enum_variant_name(owner, member)
        } else {
            format!("{owner}_{member}")
        }
    }

    pub(super) fn lower_typed_value(&mut self, value: &DartExpr, ty: Option<&DartType>) -> Expr {
        let typed = ty.and_then(|ty| typed_literal(value, ty.non_nullable()));
        let value = typed.as_ref().unwrap_or(value);
        if let Some(expr) = ty.and_then(|ty| self.contextual_witness_constructor(value, ty)) {
            return expr;
        }
        if let (DartExpr::DotShorthand { member, .. }, Some(DartType::Named { name, .. })) =
            (value, ty)
            && self.enum_has_member(name, member)
        {
            return Expr::Identifier(enum_variant_name(name, member));
        }
        if let (DartExpr::Lambda { params, body, pos }, Some(expected)) = (value, ty)
            && let Some(expr) = self.lower_typed_lambda(params, body, *pos, expected)
        {
            return match expected {
                DartType::Nullable(_) => super::nullable::some_expr(expr),
                _ => expr,
            };
        }
        if let Some(expr) = self.lower_fallback_at(value, ty) {
            return match ty {
                Some(DartType::Nullable(_)) => super::nullable::some_expr(expr),
                _ => expr,
            };
        }
        let expected_nullable = matches!(ty, Some(DartType::Nullable(_)));
        let expected_inner = ty.map(DartType::non_nullable);
        let expects_int = matches!(
            expected_inner,
            Some(DartType::Named { name, .. }) if name == "int"
        );
        let value_hint = self.expression_type_hint(value);
        let mut lowered = if super::numbers::takes_double(ty) {
            self.lower_numeric_arg(value, true)
        } else {
            self.lower_expr(value)
        };
        if ty.is_some_and(super::nullable::is_dynamic) && self.project.is_some() {
            return super::nullable::as_dynamic(lowered, value_hint.as_ref());
        }
        if expects_int
            && !matches!(value, DartExpr::Null)
            && value_hint.as_ref().is_some_and(|actual| {
                matches!(DartType::non_nullable(actual), DartType::Named { name, .. } if name == "Color")
            })
        {
            let src_nullable = matches!(value_hint, Some(DartType::Nullable(_)));
            if src_nullable {
                return color_value_from_nullable(lowered, expected_nullable);
            }
            lowered = Expr::FieldAccess {
                target: Box::new(lowered),
                field: "value".to_owned(),
            };
        }
        if !expected_nullable
            && let Some(expected_ty) = expected_inner
            && !matches!(value, DartExpr::Null)
            && value_hint
                .as_ref()
                .is_some_and(|actual| is_erased_type(DartType::non_nullable(actual)))
            && !matches!(
                expected_ty,
                DartType::Named { name, args, .. }
                    if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic" | "void")
            )
            && !mentions_any_type_param(expected_ty, &self.type_scope)
            && !matches!(expected_ty, DartType::Function { .. })
        {
            let src_nullable = matches!(value_hint, Some(DartType::Nullable(_)));
            let target_te = self.lower_type(expected_ty);
            let fallback = self.ctor_default_for_type(Some(expected_ty), Position::default());
            let typed_pat = osprey_ast::Pattern::TypeAnnotated {
                name: "__dart#dyn".to_owned(),
                ty: target_te,
            };
            return super::nullable::match_maybe_some(
                src_nullable,
                lowered,
                typed_pat,
                Expr::Identifier("__dart#dyn".to_owned()),
                fallback,
            );
        }
        let expected_erased = expected_inner.is_some_and(is_erased_type);
        if expected_nullable && !matches!(value, DartExpr::Null) {
            return coerce_nullable_typed(lowered, value_hint.as_ref(), expected_erased);
        }
        lowered
    }

    fn lower_typed_lambda(
        &mut self,
        params: &[DartParam],
        body: &super::ast::DartFnBody,
        pos: Position,
        expected: &DartType,
    ) -> Option<Expr> {
        let (expected_params, expected_ret) = self.resolve_fn_signature(expected)?;
        let typed_params: Vec<DartParam> = params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if p.ty.is_some() {
                    p.clone()
                } else {
                    let mut p = p.clone();
                    // A class's type parameter is not the argument a
                    // construction gives it (`Matcher<bool>`): inference
                    // types that parameter from the field instead.
                    p.ty = expected_params
                        .get(i)
                        .filter(|ty| !self.is_class_type_parameter(ty))
                        .cloned();
                    p
                }
            })
            .collect();
        let awaited_ret = super::lower::awaited(&expected_ret);
        let is_void_ret = matches!(awaited_ret, DartType::Named { name, .. } if name == "void");
        let expr = if is_void_ret && let Some(discarded) = discarded_arrow(body, pos) {
            self.lower_lambda(&typed_params, &discarded, None, pos)
        } else {
            self.lower_lambda(&typed_params, body, Some(awaited_ret), pos)
        };
        Some(mark_synthesized_lambda_params(
            expr,
            params,
            &expected_params,
        ))
    }

    /// Whether `ty` is a bare name some class declares as a type parameter
    /// and nothing declares as a type.
    fn is_class_type_parameter(&self, ty: &DartType) -> bool {
        let DartType::Named { name, args, .. } = ty else {
            return false;
        };
        args.is_empty()
            && self.project.is_some_and(|project| {
                !project.classes.contains_key(name)
                    && !project.typedefs.contains_key(name)
                    && !project.enum_members.contains_key(name)
                    && project
                        .classes
                        .values()
                        .any(|(_, class)| class.type_params.contains(name))
            })
    }

    pub(super) fn resolve_fn_signature(&self, ty: &DartType) -> Option<(Vec<DartType>, DartType)> {
        let mut cur = DartType::non_nullable(ty).clone();
        let mut depth = 0;
        while depth < 4 {
            match cur {
                DartType::Function { params, ret, .. } => return Some((params, *ret)),
                DartType::Named { name, args, .. } => {
                    let (tparams, target) = self.project?.typedefs.get(&name)?;
                    let mut sub = target.clone();
                    if !tparams.is_empty() && !args.is_empty() {
                        let map: BTreeMap<String, DartType> =
                            tparams.iter().cloned().zip(args.iter().cloned()).collect();
                        sub = substitute_type(&sub, &map);
                    }
                    cur = DartType::non_nullable(&sub).clone();
                    depth += 1;
                }
                DartType::Nullable(inner) => cur = *inner,
            }
        }
        None
    }
}

pub(super) fn substitute_type(ty: &DartType, map: &BTreeMap<String, DartType>) -> DartType {
    match ty {
        DartType::Named { name, args, pos } => {
            if args.is_empty()
                && let Some(bound) = map.get(name)
            {
                return bound.clone();
            }
            DartType::Named {
                name: name.clone(),
                args: args.iter().map(|a| substitute_type(a, map)).collect(),
                pos: *pos,
            }
        }
        DartType::Nullable(inner) => DartType::Nullable(Box::new(substitute_type(inner, map))),
        DartType::Function { params, ret, pos } => DartType::Function {
            params: params.iter().map(|p| substitute_type(p, map)).collect(),
            ret: Box::new(substitute_type(ret, map)),
            pos: *pos,
        },
    }
}

fn core_member_type(owner: &DartType, field: &str) -> Option<DartType> {
    let pos = Position::default();
    let named = |n: &str| DartType::Named {
        name: n.to_owned(),
        args: Vec::new(),
        pos,
    };
    let DartType::Named { name, args, .. } = DartType::non_nullable(owner) else {
        return None;
    };
    if is_counted(name) {
        match field {
            "length" => return Some(named("int")),
            "isEmpty" | "isNotEmpty" => return Some(named("bool")),
            _ => {}
        }
    }
    if let Some(message) = super::core_errors::message_type(name, field) {
        return Some(message);
    }
    match (name.as_str(), field) {
        ("Uri", "scheme" | "host" | "path" | "query" | "fragment" | "origin") => {
            Some(named("String"))
        }
        ("Uri", "port") | ("DateTime", "millisecondsSinceEpoch" | "microsecondsSinceEpoch") => {
            Some(named("int"))
        }
        ("Uri", "hasScheme" | "hasAuthority" | "hasEmptyPath" | "hasQuery" | "hasFragment") => {
            Some(named("bool"))
        }
        ("Uri", "pathSegments") => Some(DartType::Named {
            name: "List".to_owned(),
            args: vec![named("String")],
            pos,
        }),
        ("Uri", "queryParameters") => Some(DartType::Named {
            name: "Map".to_owned(),
            args: vec![named("String"), named("String")],
            pos,
        }),
        ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "keys" | "values") => {
            let elem = if field == "keys" {
                args.first()
            } else {
                args.get(1)
            };
            Some(DartType::Named {
                name: "Iterable".to_owned(),
                args: elem.cloned().into_iter().collect(),
                pos,
            })
        }
        ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "entries") => {
            Some(super::iterables::iterable_of(DartType::Named {
                name: "MapEntry".to_owned(),
                args: args.clone(),
                pos,
            }))
        }
        ("Iterator", "current") | ("MapEntry", "key") => args.first().cloned(),
        ("MapEntry", "value") => args.get(1).cloned(),
        _ => None,
    }
}

fn color_value_from_nullable(lowered: Expr, expected_nullable: bool) -> Expr {
    let inner = Expr::FieldAccess {
        target: Box::new(Expr::Identifier("__dart#c".to_owned())),
        field: "value".to_owned(),
    };
    let on_some = if expected_nullable {
        super::nullable::some_expr(inner)
    } else {
        inner
    };
    let on_none = if expected_nullable {
        super::nullable::null_expr()
    } else {
        Expr::Integer(0)
    };
    super::nullable::match_present(
        lowered,
        Some(osprey_ast::Pattern::Binding("__dart#c".to_owned())),
        on_some,
        on_none,
    )
}

/// Whether `ty` says nothing of the value: `Object` or `dynamic`.
pub(super) fn is_erased_type(ty: &DartType) -> bool {
    matches!(
        ty,
        DartType::Named { name, args, .. }
            if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
    )
}

fn coerce_nullable_typed(
    lowered: Expr,
    value_hint: Option<&DartType>,
    expected_erased: bool,
) -> Expr {
    if expected_erased
        && let Some(DartType::Nullable(inner_actual)) = value_hint
        && !is_erased_type(inner_actual)
    {
        return super::nullable::match_present(
            lowered,
            Some(osprey_ast::Pattern::Binding("__dart#ev".to_owned())),
            super::nullable::erased_some(Expr::Identifier("__dart#ev".to_owned())),
            super::nullable::null_expr(),
        );
    }
    if matches!(value_hint, Some(DartType::Nullable(_))) {
        return lowered;
    }
    if expected_erased && value_hint.is_none_or(|actual| !is_erased_type(actual)) {
        return super::nullable::erased_some(lowered);
    }
    // A `dynamic` may hold `null`, as the values of an untyped map do.
    if expected_erased
        && matches!(value_hint, Some(DartType::Named { name, .. }) if name == "dynamic")
    {
        return super::lower_forms::positional_call("dartHeld", vec![lowered]);
    }
    super::nullable::lift(lowered, value_hint)
}

/// Whether `ty` says what it is made of, as `List<int>` does and `Set` does not.
fn has_arguments(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { args, .. } if !args.is_empty())
}

fn core_method_return_type(owner: &DartType, method: &str) -> Option<DartType> {
    let pos = Position::default();
    let kind = super::collection_ops::Kind::of(owner);
    if let Some(answer) = kind.and_then(|kind| kind.answer_type(method, owner)) {
        return Some(answer);
    }
    let named = |n: &str| DartType::Named {
        name: n.to_owned(),
        args: Vec::new(),
        pos,
    };
    let DartType::Named { name, args, .. } = DartType::non_nullable(owner) else {
        return None;
    };
    if is_counted(name) {
        match method {
            "indexOf" | "lastIndexOf" | "compareTo" | "codeUnitAt" => return Some(named("int")),
            "contains" | "containsKey" | "containsValue" | "startsWith" | "endsWith" | "any"
            | "every" => return Some(named("bool")),
            "sublist" => return Some(owner.clone()),
            _ => {}
        }
    }
    match (name.as_str(), method) {
        // `xs.asMap()` is Dart's `Map<int, T>` (#733).
        ("List", "asMap") => Some(DartType::Named {
            name: "Map".to_owned(),
            args: vec![
                named("int"),
                args.first().cloned().unwrap_or_else(|| named("dynamic")),
            ],
            pos,
        }),
        ("Uri", "removeFragment" | "resolve" | "resolveUri" | "replace") => Some(named("Uri")),
        _ => None,
    }
}

/// Whether `name` is a string or collection, which has a length.
fn is_counted(name: &str) -> bool {
    matches!(
        name,
        "String"
            | "List"
            | "Iterable"
            | "Set"
            | "Map"
            | "HashMap"
            | "LinkedHashMap"
            | "SplayTreeMap"
    )
}

fn constructor_target(callee: &DartExpr) -> Option<(&str, Option<&str>)> {
    match callee {
        DartExpr::Ident(owner) => Some((owner, None)),
        DartExpr::Field { target, field } => {
            let DartExpr::Ident(owner) = target.as_ref() else {
                return None;
            };
            Some((owner, Some(field)))
        }
        _ => None,
    }
}

pub(super) fn named_dart_type(name: &str, pos: Position) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: Vec::new(),
        pos,
    }
}

pub(super) fn mentions_any_type_param(ty: &DartType, scope: &[String]) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            (args.is_empty() && scope.iter().any(|p| p == name))
                || args.iter().any(|a| mentions_any_type_param(a, scope))
        }
        DartType::Nullable(inner) => mentions_any_type_param(inner, scope),
        DartType::Function { params, ret, .. } => {
            params.iter().any(|p| mentions_any_type_param(p, scope))
                || mentions_any_type_param(ret, scope)
        }
    }
}

/// The initial value of a fold, whose type the fold returns: `foldList(xs,
/// init, f)` or `xs.fold(init, f)`.
fn fold_initial<'e>(callee: &DartExpr, call: &'e DartExpr) -> Option<&'e DartExpr> {
    let DartExpr::Call { args, .. } = call else {
        return None;
    };
    let index = match callee {
        DartExpr::Ident(name) if name == "foldList" => 1,
        DartExpr::Field { field, .. } if field == "fold" => 0,
        _ => return None,
    };
    args.get(index).map(|arg| &arg.value)
}

/// The static type of a literal of the Dart type `name`.
fn literal_type(name: &str) -> DartType {
    named_dart_type(name, Position { line: 1, column: 1 })
}

/// Mark parameter types inferred from a Dart callback's expected function type
/// as synthetic when the source lambda wrote no type annotation (#687). A closure
/// that types every parameter is ordinary Dart and none of those is redundant
/// either (#861); one that types only some shows that the rest are inferred, so
/// there a type is needed only where the callback's own type is erased.
fn mark_synthesized_lambda_params(
    expr: Expr,
    original: &[DartParam],
    expected: &[DartType],
) -> Expr {
    if original.iter().all(|param| param.ty.is_some()) {
        return needed_lambda_types(expr);
    }
    synthetic_lambda_params(expr, |index| {
        original.get(index).is_some_and(|param| param.ty.is_none())
            || expected.get(index).is_some_and(is_erased_type)
    })
}

/// A closure whose parameter types the program needs, so that no lint asks for
/// their removal.
pub(super) fn needed_lambda_types(expr: Expr) -> Expr {
    synthetic_lambda_params(expr, |_| true)
}

fn synthetic_lambda_params(mut expr: Expr, chosen: impl Fn(usize) -> bool) -> Expr {
    if let Expr::Lambda { parameters, .. } = &mut expr {
        for (index, param) in parameters.iter_mut().enumerate() {
            if chosen(index) {
                param.ty = param.ty.take().map(super::synthetic_type);
            }
        }
    }
    expr
}

/// An arrow body run for its effect: `=> e` as `{ e; }`. A callback whose
/// declared result is `void` discards what its expression gives, so
/// `(x) => total = total + x` is a statement there. `None` for a block body,
/// which already ends without a value.
fn discarded_arrow(body: &super::ast::DartFnBody, pos: Position) -> Option<super::ast::DartFnBody> {
    let super::ast::DartFnBody::Expr(expr) = body else {
        return None;
    };
    Some(super::ast::DartFnBody::Block(
        vec![super::parser_stmt::expr_stmt(expr.clone(), pos)],
        pos,
    ))
}

/// The callback of a `forEach`, whose result Dart discards: an arrow closure
/// with its body as a statement, and anything else as written.
pub(super) fn void_callback(callback: &DartExpr) -> std::borrow::Cow<'_, DartExpr> {
    let DartExpr::Lambda { params, body, pos } = callback else {
        return std::borrow::Cow::Borrowed(callback);
    };
    discarded_arrow(body, *pos).map_or(std::borrow::Cow::Borrowed(callback), |body| {
        std::borrow::Cow::Owned(DartExpr::Lambda {
            params: params.clone(),
            body: Box::new(body),
            pos: *pos,
        })
    })
}

/// The collection literal `value`, or the one a cascade starts from, with the
/// type declared for it, `ty`, when it names none of its own (#725).
pub(super) fn typed_literal(value: &DartExpr, ty: &DartType) -> Option<DartExpr> {
    let DartType::Named { name, args, .. } = ty else {
        return None;
    };
    match value {
        DartExpr::Cascade {
            target,
            section,
            pos,
        } => Some(DartExpr::Cascade {
            target: Box::new(typed_literal(target, ty)?),
            section: section.clone(),
            pos: *pos,
        }),
        DartExpr::List(items, pos, None) if name == "List" => {
            Some(DartExpr::List(items.clone(), *pos, Some(ty.clone())))
        }
        DartExpr::List(items, pos, Some(set))
            if !has_arguments(set) && matches!(name.as_str(), "Set" | "Iterable") =>
        {
            let set = super::collection_sets::set_of(args.first().cloned(), pos.pos);
            Some(DartExpr::List(items.clone(), *pos, Some(set)))
        }
        DartExpr::Map(entries, at, None) if entries.is_empty() && name == "Set" => {
            Some(DartExpr::List(Vec::new(), *at, Some(ty.clone())))
        }
        DartExpr::Map(entries, at, None) if super::map_keys::key_type(ty).is_some() => {
            Some(DartExpr::Map(entries.clone(), *at, Some(ty.clone())))
        }
        DartExpr::MapElements(items, pos, None) if super::map_keys::key_type(ty).is_some() => {
            let ty = Some(ty.clone());
            Some(DartExpr::MapElements(items.clone(), *pos, ty))
        }
        _ => None,
    }
}

/// What a Flutter method that looks something up by its type argument answers.
fn looked_up_type(method: &str, type_args: &[DartType], pos: Position) -> Option<DartType> {
    let named = type_args.first().cloned();
    let found = match method {
        "dependOnInheritedWidgetOfExactType" | "findAncestorWidgetOfExactType" => named?,
        "invokeMethod" | "invokeListMethod" | "invokeMapMethod" => {
            named.unwrap_or_else(|| named_dart_type("Object", pos))
        }
        _ => return None,
    };
    Some(DartType::Nullable(Box::new(found)))
}

/// The `binder` that a chain of members, calls and indexes starts from.
fn chain_start<'e>(chain: &'e mut DartExpr, binder: &str) -> Option<&'e mut DartExpr> {
    if matches!(chain, DartExpr::Ident(name) if name == binder) {
        return Some(chain);
    }
    match chain {
        DartExpr::Field { target, .. }
        | DartExpr::Index { target, .. }
        | DartExpr::NullCheck(target, _)
        | DartExpr::NullAware { target, .. }
        | DartExpr::Call { callee: target, .. } => chain_start(target, binder),
        _ => None,
    }
}
