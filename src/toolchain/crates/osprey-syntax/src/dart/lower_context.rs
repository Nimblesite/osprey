//! Declared Dart types used to resolve contextual enum shorthand.
use super::ast::{DartExpr, DartField, DartParam, DartType};
use super::lower::{enum_variant_name, Lowerer};
use osprey_ast::Expr;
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
                let ty = field
                    .ty
                    .clone()
                    .or_else(|| field.init.as_ref().and_then(|e| self.expression_type_hint(e)))?;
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
            DartExpr::Ident(name) => match self.bindings.get(name) {
                Some(ty) => ty.as_ref(),
                None => self
                    .field_types
                    .get(name)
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
            DartExpr::List(_, _, ty) => ty.as_ref(),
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
        if let Some(ty) = self.declared_expression_type(expression) {
            return Some(ty.clone());
        }
        match expression {
            DartExpr::Ident(name) => {
                if self.class_scope.is_none()
                    && matches!(name.as_str(), "first" | "last" | "single")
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
                let field = cls.fields.iter().find(|f| f.is_static && f.name == *name)?;
                if let Some(ty) = &field.ty {
                    return Some(ty.clone());
                }
                if let Some(DartExpr::List(_, pos, _)) = &field.init {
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
            DartExpr::Cast { ty, .. } => Some(ty.clone()),
            DartExpr::Index { .. } | DartExpr::Map(_) | DartExpr::MapElements(..) => {
                self.map_type_hint(expression)
            }
            DartExpr::NullCheck(value, _) => match self.expression_type_hint(value)? {
                DartType::Nullable(inner) => Some(*inner),
                existing => Some(existing),
            },
            DartExpr::Field { target, field } => {
                if let DartExpr::Ident(owner) = target.as_ref()
                    && let Some((_, cls)) = self.project.and_then(|p| p.classes.get(owner))
                {
                    if let Some(ty) = cls
                        .fields
                        .iter()
                        .find(|f| f.is_static && f.name == *field)
                        .and_then(|f| f.ty.as_ref())
                    {
                        return Some(ty.clone());
                    }
                    if let Some(ty) = cls
                        .methods
                        .iter()
                        .find(|m| m.is_static && m.is_getter && m.name == *field)
                        .and_then(|m| m.return_type.as_ref())
                    {
                        return Some(ty.clone());
                    }
                }
                let owner = self.expression_type_hint(target)?;
                if matches!(field.as_str(), "first" | "last")
                    && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
                {
                    return Some(elem.clone());
                }
                if field == "iterator"
                    && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
                {
                    return Some(DartType::Named {
                        name: "Iterator".to_owned(),
                        args: vec![elem.clone()],
                        pos: osprey_ast::Position::default(),
                    });
                }
                if let Some(core_ty) = core_member_type(&owner, field) {
                    return Some(core_ty);
                }
                self.project?.instance_member_type(&owner, field)
            }
            DartExpr::Call {
                callee,
                type_args,
                pos,
                ..
            } => {
                if let DartExpr::Ident(name) = callee.as_ref() {
                    if let Some(cls) = self.class_scope
                        && let Some(ret) = cls
                            .methods
                            .iter()
                            .find(|m| m.name == *name)
                            .and_then(|m| m.return_type.as_ref())
                    {
                        return Some(ret.clone());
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
                            args: type_args.clone(),
                            pos: *pos,
                        });
                    }
                }
                if let DartExpr::Field { target, field } = callee.as_ref() {
                    if let DartExpr::Ident(owner) = target.as_ref()
                        && owner == "Uri"
                    {
                        match field.as_str() {
                            "parse" | "https" | "http" => {
                                return Some(DartType::Named {
                                    name: "Uri".to_owned(),
                                    args: Vec::new(),
                                    pos: *pos,
                                });
                            }
                            "tryParse" => {
                                return Some(DartType::Nullable(Box::new(DartType::Named {
                                    name: "Uri".to_owned(),
                                    args: Vec::new(),
                                    pos: *pos,
                                })));
                            }
                            _ => {}
                        }
                    }
                    if let DartExpr::Ident(owner) = target.as_ref()
                        && owner == "RangeError"
                        && matches!(field.as_str(), "checkValidRange" | "checkNotNegative")
                    {
                        return Some(DartType::Named {
                            name: "int".to_owned(),
                            args: Vec::new(),
                            pos: *pos,
                        });
                    }
                    if let DartExpr::Ident(owner) = target.as_ref()
                        && let Some(ret) = self
                            .project
                            .and_then(|p| p.top_fn_returns.get(&format!("{owner}_{field}")))
                    {
                        return Some(ret.clone());
                    }
                    if matches!(
                        field.as_str(),
                        "dependOnInheritedWidgetOfExactType" | "findAncestorWidgetOfExactType"
                    ) && let Some(first_ty) = type_args.first()
                    {
                        return Some(DartType::Nullable(Box::new(first_ty.clone())));
                    }
                    if matches!(field.as_str(), "invokeMethod" | "invokeListMethod" | "invokeMapMethod") {
                        let inner = type_args.first().cloned().unwrap_or_else(|| DartType::Named {
                            name: "Object".to_owned(),
                            args: Vec::new(),
                            pos: *pos,
                        });
                        return Some(DartType::Nullable(Box::new(inner)));
                    }
                    if field == "split" {
                        return Some(DartType::Named {
                            name: "List".to_owned(),
                            args: vec![DartType::Named {
                                name: "String".to_owned(),
                                args: Vec::new(),
                                pos: *pos,
                            }],
                            pos: *pos,
                        });
                    }
                    if field == "cast" && !type_args.is_empty() {
                        if let Some(owner) = self.expression_type_hint(target)
                            && let DartType::Named { name, .. } = DartType::non_nullable(&owner)
                            && !matches!(name.as_str(), "Object" | "dynamic")
                        {
                            return Some(DartType::Named {
                                name: name.clone(),
                                args: type_args.clone(),
                                pos: *pos,
                            });
                        }
                        if type_args.len() == 1 {
                            return Some(DartType::Named {
                                name: "List".to_owned(),
                                args: type_args.clone(),
                                pos: *pos,
                            });
                        }
                    }
                    if matches!(
                        field.as_str(),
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
                        return Some(DartType::Named {
                            name: "String".to_owned(),
                            args: Vec::new(),
                            pos: *pos,
                        });
                    }
                    if let Some(owner) = self.expression_type_hint(target)
                        && let Some(elem) = super::stdlib_methods::list_element_of(&owner)
                    {
                        if matches!(
                            field.as_str(),
                            "firstWhere"
                                | "lastWhere"
                                | "singleWhere"
                                | "removeLast"
                                | "removeAt"
                                | "elementAt"
                        ) {
                            return Some(elem.clone());
                        }
                        if matches!(field.as_str(), "where" | "toList") {
                            return Some(owner);
                        }
                    }
                    if let Some(owner) = self.expression_type_hint(target)
                        && let Some(ret) = core_method_return_type(&owner, field)
                    {
                        return Some(ret);
                    }
                    if let Some(owner) = self.expression_type_hint(target)
                        && let Some(ret) = self
                            .project
                            .and_then(|p| p.instance_member_type(&owner, field))
                    {
                        return Some(ret);
                    }
                }
                if let Some(callee_ty) = self.expression_type_hint(callee)
                    && let Some((_, ret)) = self.resolve_fn_signature(&callee_ty)
                {
                    return Some(ret);
                }
                self.constructor_type(expression)
            }
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => self.null_aware_member_type(target, binder, rest),
            DartExpr::List(_, pos, Some(elem)) => Some(DartType::Named {
                name: "List".to_owned(),
                args: vec![elem.clone()],
                pos: *pos,
            }),
            DartExpr::List(items, pos, None) => items.first().and_then(|first| match first {
                DartExpr::Spread { value, .. } => self.expression_type_hint(value),
                other => self
                    .expression_type_hint(other)
                    .map(|elem| DartType::Named {
                        name: "List".to_owned(),
                        args: vec![elem],
                        pos: *pos,
                    }),
            }),
            DartExpr::Int(_) => Some(DartType::Named {
                name: "int".to_owned(),
                args: Vec::new(),
                pos: osprey_ast::Position { line: 1, column: 1 },
            }),
            DartExpr::Float(_) => Some(DartType::Named {
                name: "double".to_owned(),
                args: Vec::new(),
                pos: osprey_ast::Position { line: 1, column: 1 },
            }),
            DartExpr::Bool(_) => Some(DartType::Named {
                name: "bool".to_owned(),
                args: Vec::new(),
                pos: osprey_ast::Position { line: 1, column: 1 },
            }),
            DartExpr::Str(_) | DartExpr::Interpolated(_) => Some(DartType::Named {
                name: "String".to_owned(),
                args: Vec::new(),
                pos: osprey_ast::Position { line: 1, column: 1 },
            }),
            DartExpr::Cascade { target, .. } => self.expression_type_hint(target),
            // Unary minus and `~` keep their numeric operand's type.
            DartExpr::Unary { op, operand } if op == "-" || op == "~" => {
                self.expression_type_hint(operand)
            }
            _ => self.constructor_type(expression),
        }
    }

    fn null_aware_member_type(
        &self,
        target: &DartExpr,
        binder: &str,
        rest: &DartExpr,
    ) -> Option<DartType> {
        let DartExpr::Field {
            target: bound,
            field,
        } = rest
        else {
            return None;
        };
        if !matches!(bound.as_ref(), DartExpr::Ident(name) if name == binder) {
            return None;
        }
        let DartType::Nullable(owner) = self.expression_type_hint(target)? else {
            return None;
        };
        let ty = self.project?.instance_member_type(&owner, field)?;
        Some(match ty {
            DartType::Nullable(_) => ty,
            ty => DartType::Nullable(Box::new(ty)),
        })
    }

    fn constructor_type(&self, expression: &DartExpr) -> Option<DartType> {
        let DartExpr::Call {
            callee,
            type_args,
            pos,
            ..
        } = expression
        else {
            return None;
        };
        let (owner, member) = constructor_target(callee)?;
        if self.bindings.contains_key(owner) {
            return None;
        }
        let (_, class) = self.project?.classes.get(owner)?;
        let declared = member.is_none()
            || class
                .constructors
                .iter()
                .any(|ctor| ctor.named.as_deref() == member);
        (declared && class.type_params.len() == type_args.len()).then(|| DartType::Named {
            name: owner.to_owned(),
            args: type_args.clone(),
            pos: *pos,
        })
    }

    pub(super) fn enum_has_member(&self, class: &str, member: &str) -> bool {
        self.project
            .and_then(|index| index.enum_members.get(class))
            .is_some_and(|members| members.contains(member))
    }

    pub(super) fn lower_typed_value(&mut self, value: &DartExpr, ty: Option<&DartType>) -> Expr {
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
            && let Some((expected_params, expected_ret)) = self.resolve_fn_signature(expected)
        {
            let typed_params: Vec<DartParam> = params
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if p.ty.is_some() {
                        p.clone()
                    } else {
                        let mut p = p.clone();
                        p.ty = expected_params.get(i).cloned();
                        p
                    }
                })
                .collect();
            let awaited_ret = super::lower::awaited(&expected_ret);
            let is_void_ret = matches!(awaited_ret, DartType::Named { name, .. } if name == "void");
            let is_nullable_ret = matches!(awaited_ret, DartType::Nullable(_));
            if is_void_ret && let super::ast::DartFnBody::Expr(expr) = body.as_ref() {
                let discarded = super::ast::DartFnBody::Block(
                    vec![super::ast::DartStmt::Expr(expr.clone(), *pos)],
                    *pos,
                );
                return self.lower_lambda_expr(&typed_params, &discarded, false, *pos);
            }
            return self.lower_lambda_expr(&typed_params, body, is_nullable_ret, *pos);
        }
        let expected_nullable = matches!(ty, Some(DartType::Nullable(_)));
        let expected_inner = ty.map(DartType::non_nullable);
        let expects_double = matches!(
            expected_inner,
            Some(DartType::Named { name, .. }) if matches!(name.as_str(), "double" | "num")
        );
        let expects_int = matches!(
            expected_inner,
            Some(DartType::Named { name, .. }) if name == "int"
        );
        let value_hint = self.expression_type_hint(value);
        let mut lowered = if expects_double {
            self.lower_numeric_arg(value, true)
        } else {
            self.lower_expr(value)
        };
        if expects_int
            && !matches!(value, DartExpr::Null)
            && value_hint.as_ref().is_some_and(|actual| {
                matches!(DartType::non_nullable(actual), DartType::Named { name, .. } if name == "Color")
            })
        {
            if matches!(value_hint, Some(DartType::Nullable(_))) {
                let inner = Expr::FieldAccess {
                    target: Box::new(Expr::Identifier("__dart#c".to_owned())),
                    field: "value".to_owned(),
                };
                lowered = Expr::Match {
                    value: Box::new(lowered),
                    arms: vec![
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Constructor {
                                name: "Success".to_owned(),
                                fields: vec!["__dart#c".to_owned()],
                                sub_patterns: Vec::new(),
                            },
                            body: if expected_nullable {
                                super::imperative::returned(inner)
                            } else {
                                inner
                            },
                        },
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Wildcard,
                            body: if expected_nullable {
                                super::nullable::null_expr()
                            } else {
                                Expr::Integer(0)
                            },
                        },
                    ],
                };
                return lowered;
            }
            lowered = Expr::FieldAccess {
                target: Box::new(lowered),
                field: "value".to_owned(),
            };
        }
        if !expected_nullable
            && let Some(expected_ty) = expected_inner
            && !matches!(value, DartExpr::Null)
            && value_hint.as_ref().is_some_and(|actual| {
                matches!(
                    DartType::non_nullable(actual),
                    DartType::Named { name, args, .. }
                        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
                )
            })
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
            let fallback = self.ctor_default_for_type(Some(expected_ty), osprey_ast::Position::default());
            let typed_pat = osprey_ast::Pattern::TypeAnnotated {
                name: "__dart#dyn".to_owned(),
                ty: target_te,
            };
            let pat = if src_nullable {
                osprey_ast::Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: vec![typed_pat],
                }
            } else {
                typed_pat
            };
            return Expr::Match {
                value: Box::new(lowered),
                arms: vec![
                    osprey_ast::MatchArm {
                        pattern: pat,
                        body: Expr::Identifier("__dart#dyn".to_owned()),
                    },
                    osprey_ast::MatchArm {
                        pattern: osprey_ast::Pattern::Wildcard,
                        body: fallback,
                    },
                ],
            };
        }
        let expected_erased = matches!(
            expected_inner,
            Some(DartType::Named { name, args, .. })
                if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
        );
        if expected_nullable && !matches!(value, DartExpr::Null) {
            if expected_erased
                && let Some(DartType::Nullable(inner_actual)) = value_hint.as_ref()
                && !matches!(
                    inner_actual.as_ref(),
                    DartType::Named { name, args, .. }
                        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
                )
            {
                return Expr::Match {
                    value: Box::new(lowered),
                    arms: vec![
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Constructor {
                                name: "Success".to_owned(),
                                fields: vec!["value".to_owned()],
                                sub_patterns: vec![osprey_ast::Pattern::Binding(
                                    "__dart#ev".to_owned(),
                                )],
                            },
                            body: Expr::Block {
                                statements: vec![osprey_ast::Stmt::Let {
                                    name: "__dart#ea".to_owned(),
                                    mutable: false,
                                    ty: Some(osprey_ast::TypeExpr::named("any")),
                                    value: Expr::Identifier("__dart#ev".to_owned()),
                                    doc: None,
                                    position: None,
                                }],
                                value: Some(Box::new(super::imperative::returned(
                                    Expr::Identifier("__dart#ea".to_owned()),
                                ))),
                                position: None,
                            },
                        },
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Wildcard,
                            body: super::nullable::null_expr(),
                        },
                    ],
                };
            }
            if matches!(value, DartExpr::Int(_) | DartExpr::Float(_))
                || value_hint
                    .as_ref()
                    .is_some_and(|actual| !matches!(actual, DartType::Nullable(_)))
            {
                if expected_erased
                    && !value_hint.as_ref().is_some_and(|actual| {
                        matches!(
                            actual,
                            DartType::Named { name, args, .. }
                                if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
                        )
                    })
                {
                    let up = Expr::Block {
                        statements: vec![osprey_ast::Stmt::Let {
                            name: "__dart#ea".to_owned(),
                            mutable: false,
                            ty: Some(osprey_ast::TypeExpr::named("any")),
                            value: lowered,
                            doc: None,
                            position: None,
                        }],
                        value: Some(Box::new(super::imperative::returned(Expr::Identifier(
                            "__dart#ea".to_owned(),
                        )))),
                        position: None,
                    };
                    return up;
                }
                return super::imperative::returned(lowered);
            }
        }
        lowered
    }

    fn resolve_fn_signature(&self, ty: &DartType) -> Option<(Vec<DartType>, DartType)> {
        let mut cur = DartType::non_nullable(ty).clone();
        let mut depth = 0;
        while depth < 4 {
            match cur {
                DartType::Function { params, ret, .. } => return Some((params, *ret)),
                DartType::Named { name, args, .. } => {
                    let (tparams, target) = self.project?.typedefs.get(&name)?;
                    let mut sub = target.clone();
                    if !tparams.is_empty() && !args.is_empty() {
                        let map: BTreeMap<String, DartType> = tparams
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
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
    let pos = osprey_ast::Position::default();
    let named = |n: &str| DartType::Named {
        name: n.to_owned(),
        args: Vec::new(),
        pos,
    };
    let DartType::Named { name, args, .. } = DartType::non_nullable(owner) else {
        return None;
    };
    match (name.as_str(), field) {
        ("Uri", "scheme" | "host" | "path" | "query" | "fragment" | "origin") => {
            Some(named("String"))
        }
        ("Uri", "port") => Some(named("int")),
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
        ("Iterator", "current") => args.first().cloned(),
        ("MapEntry", "key") => args.first().cloned(),
        ("MapEntry", "value") => args.get(1).cloned(),
        ("RegExpMatch", "input") => Some(named("String")),
        ("RegExpMatch", "start" | "end" | "groupCount") => Some(named("int")),
        ("StringBuffer", "content") => Some(named("String")),
        ("DateTime", "millisecondsSinceEpoch" | "microsecondsSinceEpoch") => Some(named("int")),
        _ => None,
    }
}

fn core_method_return_type(owner: &DartType, method: &str) -> Option<DartType> {
    let pos = osprey_ast::Position::default();
    let named = |n: &str| DartType::Named {
        name: n.to_owned(),
        args: Vec::new(),
        pos,
    };
    let DartType::Named { name, .. } = DartType::non_nullable(owner) else {
        return None;
    };
    match (name.as_str(), method) {
        ("Uri", "removeFragment" | "resolve" | "resolveUri" | "replace") => Some(named("Uri")),
        ("RegExpMatch", "group" | "namedGroup") => Some(DartType::Nullable(Box::new(named("String")))),
        _ => None,
    }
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

fn mentions_any_type_param(ty: &DartType, scope: &[String]) -> bool {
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
