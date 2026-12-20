//! Nominal runtime identity on Dart vtable instances with closed type arguments.
use super::ast::{DartExpr, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::{dart_type_string, Lowerer};
use super::nullable;
use osprey_ast::{
    Expr, FieldAssignment, InterpolatedPart, MatchArm, Pattern, Position, Stmt, TypeField,
};

// '#' cannot occur in a Dart identifier.
pub(super) const TYPE_NAME: &str = "__dart#typeName";

impl ProjectIndex {
    pub(super) fn vtable_cast_members(
        &self,
        source: Option<&DartType>,
        target: &DartType,
        shadowed: &[&String],
    ) -> Result<Option<Vec<String>>, &'static str> {
        let DartType::Named {
            name: target_name, ..
        } = DartType::non_nullable(target)
        else {
            return Ok(None);
        };
        let Some(root) = self.vtable_family(target_name) else {
            return Ok(None);
        };
        let Some(
            source @ DartType::Named {
                name: source_name, ..
            },
        ) = source
        else {
            return Err("vtable casts without a known non-nullable source type");
        };
        if !self.shared_cast_layout(source, target, &root, shadowed) {
            return Err("vtable casts across different or unresolved receiver layouts");
        }
        if !self.same_family_view(source, target, &root) {
            // A sibling instantiation (`Named` is `Animation<String>`): the
            // cast always throws, as in Dart (#755).
            // A raw target (`Animation`) holds every view, so that cast passes.
            return match closed_subtype(self, source, target) {
                Some(false) => Ok(Some(Vec::new())),
                Some(true) => Ok(None),
                None => Err("vtable casts across different or unresolved receiver layouts"),
            };
        }
        if closed_subtype(self, source, target) == Some(true) {
            return Ok(None);
        }
        if !self.has_nominal_runtime_type(source_name) {
            return Err("vtable casts without a runtime type witness");
        }
        self.nominal_runtime_members(target)
            .or_else(|| {
                top_or_shadowed_generic(self, target, shadowed).then(|| {
                    let erased = DartType::Named {
                        name: target_name.clone(),
                        args: Vec::new(),
                        pos: Position::default(),
                    };
                    self.nominal_runtime_members(&erased)
                })?
            })
            .map(Some)
            .ok_or("vtable casts without a runtime type witness")
    }

    fn shared_cast_layout(
        &self,
        source: &DartType,
        target: &DartType,
        root: &str,
        shadowed: &[&String],
    ) -> bool {
        let DartType::Named { name, .. } = source else {
            return false;
        };
        if !matches!(target, DartType::Named { .. })
            || self.vtable_family(name).as_deref() != Some(root)
        {
            return false;
        }
        // Both views are the family root: one record layout, whatever type
        // arguments each instantiates it with. Only the views must resolve:
        // a generic subclass's own type arguments (`Box<T>` extends
        // `Animation<double>`) never reach the record (#755).
        let (Some(source_view), Some(target_view)) = (
            self.instantiated_supertype(source, root),
            self.instantiated_supertype(target, root),
        ) else {
            return false;
        };
        closed_avoiding(self, &source_view, shadowed)
            && (closed_avoiding(self, &target_view, shadowed)
                || top_or_shadowed_generic(self, target, shadowed))
    }

    /// Whether `source` and `target` instantiate the family root alike.
    fn same_family_view(&self, source: &DartType, target: &DartType, root: &str) -> bool {
        let source_view = self.instantiated_supertype(source, root);
        let target_view = self.instantiated_supertype(target, root);
        matches!((source_view, target_view), (Some(source), Some(target))
            if dart_type_string(&source) == dart_type_string(&target))
    }

    pub(super) fn specialized_receiver_matches(
        &self,
        receiver: &DartType,
        expected: &DartType,
    ) -> Option<bool> {
        let (view, closed) = self.specialized_receiver_view(receiver, expected)?;
        closed
            .then(|| closed_subtype(self, &view, expected))
            .flatten()
    }

    pub(super) fn specialized_receiver_view(
        &self,
        receiver: &DartType,
        expected: &DartType,
    ) -> Option<(DartType, bool)> {
        let DartType::Named {
            name: receiver_name,
            ..
        } = receiver
        else {
            return None;
        };
        let DartType::Named { name: target, .. } = expected else {
            return None;
        };
        // Inherited bodies can mention type parameters from their original declaration.
        let shadowed: Vec<_> = self
            .instantiated_ancestors(receiver_name)
            .into_iter()
            .flat_map(|(class, _)| {
                class
                    .type_params
                    .iter()
                    .chain(class.methods.iter().flat_map(|method| &method.type_params))
            })
            .collect();
        let view = self.instantiated_supertype(receiver, target)?;
        let closed = closed_avoiding(self, &view, &shadowed);
        closed_avoiding(self, expected, &shadowed).then_some((view, closed))
    }

    pub(super) fn nominal_runtime_members(&self, expected: &DartType) -> Option<Vec<String>> {
        let key = super::receiver_witness::witness_key(expected)?;
        if let Some(cached) = self.nominal_members.borrow().get(&key) {
            return cached.clone();
        }
        let members = self.compute_nominal_members(expected);
        drop(
            self.nominal_members
                .borrow_mut()
                .insert(key, members.clone()),
        );
        members
    }

    fn compute_nominal_members(&self, expected: &DartType) -> Option<Vec<String>> {
        let DartType::Named { name, args, .. } = expected else {
            return None;
        };
        let (_, target_cls) = self.classes.get(name)?;
        let raw_or_top = (args.is_empty() && !target_cls.type_params.is_empty())
            || (!args.is_empty() && args.iter().all(is_top_type));
        if !raw_or_top && !is_closed(self, expected) {
            return None;
        }
        let mut has_projection = self.has_nominal_runtime_type(name);
        let mut members = Vec::new();
        for (_, class) in self.classes.values().filter(|(_, class)| {
            !class.is_abstract && !class.is_sealed && self.has_nominal_runtime_type(&class.name)
        }) {
            let Some(actual) = self.instantiated_supertype(&declared_instance(class), name) else {
                continue;
            };
            has_projection = true;
            if raw_or_top {
                members.push(class.name.clone());
                continue;
            }
            if !is_closed(self, &actual) {
                return None;
            }
            if closed_subtype(self, &actual, expected)? {
                members.push(class.name.clone());
            }
        }
        has_projection.then_some(members)
    }
}

fn is_top_type(ty: &DartType) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            args.is_empty() && matches!(name.as_str(), "dynamic" | "void")
        }
        DartType::Nullable(inner) => {
            matches!(inner.as_ref(), DartType::Named { name, args, .. } if args.is_empty() && name == "Object")
        }
        DartType::Function { .. } => false,
    }
}

fn top_or_shadowed_generic(index: &ProjectIndex, ty: &DartType, shadowed: &[&String]) -> bool {
    let DartType::Named { name, args, .. } = DartType::non_nullable(ty) else {
        return false;
    };
    let Some((_, cls)) = index.classes.get(name) else {
        return false;
    };
    if cls.type_params.is_empty() {
        return false;
    }
    args.is_empty()
        || (args.len() == cls.type_params.len()
            && args.iter().all(|arg| {
                is_top_type(arg)
                    || matches!(arg, DartType::Named { name: p, args: a, .. } if a.is_empty() && shadowed.contains(&p))
            }))
}

pub(super) fn is_closed(index: &ProjectIndex, ty: &DartType) -> bool {
    closed_avoiding(index, ty, &[])
}

pub(super) fn closed_avoiding(index: &ProjectIndex, ty: &DartType, shadowed: &[&String]) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            !shadowed.contains(&name)
                && type_arity(index, name) == Some(args.len())
                && args.iter().all(|arg| closed_avoiding(index, arg, shadowed))
        }
        DartType::Nullable(inner) => closed_avoiding(index, inner, shadowed),
        DartType::Function { .. } => false,
    }
}

fn type_arity(index: &ProjectIndex, name: &str) -> Option<usize> {
    if let Some((_, class)) = index.classes.get(name) {
        return Some(class.type_params.len());
    }
    match name {
        "Object" | "dynamic" | "void" | "Never" | "Null" | "bool" | "int" | "double" | "num"
        | "String" => Some(0),
        "List" | "Set" | "Iterable" | "Future" | "Stream" => Some(1),
        "Map" => Some(2),
        _ => None,
    }
}

pub(super) fn closed_subtype(
    index: &ProjectIndex,
    actual: &DartType,
    expected: &DartType,
) -> Option<bool> {
    if named(actual, "Never") || named(expected, "dynamic") || named(expected, "void") {
        return Some(true);
    }
    if let DartType::Nullable(inner) = expected {
        if named(inner, "Object") || named(actual, "Null") {
            return Some(true);
        }
        return closed_subtype(index, DartType::non_nullable(actual), inner);
    }
    let DartType::Named {
        name: actual_name, ..
    } = actual
    else {
        return Some(false);
    };
    let DartType::Named {
        name: expected_name,
        args: expected_args,
        ..
    } = expected
    else {
        return None;
    };
    if expected_name == "Object" {
        return Some(!matches!(actual_name.as_str(), "Null" | "dynamic" | "void"));
    }
    if expected_name == "num" && matches!(actual_name.as_str(), "int" | "double") {
        return Some(true);
    }
    matched_arguments(index, actual, actual_name, expected_name, expected_args)
}

fn matched_arguments(
    index: &ProjectIndex,
    actual: &DartType,
    actual_name: &str,
    expected: &str,
    expected_args: &[DartType],
) -> Option<bool> {
    let actual_view = if expected == "Iterable" && matches!(actual_name, "List" | "Set") {
        actual.clone()
    } else if let Some(view) = index.instantiated_supertype(actual, expected) {
        view
    } else {
        return Some(false);
    };
    // A raw target (`x as Anim`) is the family at `dynamic`: every view is one.
    if expected_args.is_empty() {
        return Some(true);
    }
    if !is_closed(index, &actual_view) {
        return None;
    }
    let DartType::Named { args, .. } = actual_view else {
        return None;
    };
    for (actual, expected) in args.iter().zip(expected_args) {
        if !closed_subtype(index, actual, expected)? {
            return Some(false);
        }
    }
    Some(args.len() == expected_args.len())
}

fn is_erased_any(ty: &DartType) -> bool {
    matches!(
        DartType::non_nullable(ty),
        DartType::Named { name, args, .. } if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic")
    )
}

fn named(ty: &DartType, expected: &str) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if name == expected && args.is_empty())
}

pub(super) fn runtime_type_field() -> TypeField {
    TypeField {
        name: TYPE_NAME.to_owned(),
        ty: "string".to_owned(),
        constraint: None,
        effects: None,
    }
}

pub(super) fn runtime_type_assignment(name: &str) -> FieldAssignment {
    FieldAssignment {
        name: TYPE_NAME.to_owned(),
        value: Expr::Str(name.to_owned()),
    }
}

pub(super) fn runtime_type_of(value: Expr) -> Expr {
    Expr::FieldAccess {
        target: Box::new(value),
        field: TYPE_NAME.to_owned(),
    }
}

pub(super) fn matches_runtime_type(value: Expr, members: Vec<String>, negated: bool) -> Expr {
    match_tag(runtime_type_of(value), members, negated)
}

/// `match tag { "C" => !negated, …, _ => negated }` over each member's name.
pub(super) fn match_tag(tag: Expr, members: Vec<String>, negated: bool) -> Expr {
    let arms: Vec<_> = members
        .into_iter()
        .map(|name| MatchArm {
            pattern: Pattern::Literal(Box::new(Expr::Str(name))),
            body: Expr::Bool(!negated),
        })
        .collect();
    finish_bool_match(tag, arms, negated)
}

fn finish_bool_match(value: Expr, mut arms: Vec<MatchArm>, negated: bool) -> Expr {
    arms.push(MatchArm {
        pattern: Pattern::Wildcard,
        body: Expr::Bool(negated),
    });
    Expr::Match {
        value: Box::new(value),
        arms,
    }
}

impl Lowerer<'_> {
    /// `e.runtimeType`: the tag, when it names the whole runtime type.
    pub(super) fn lower_runtime_type(&mut self, target: &DartExpr, pos: Position) -> Expr {
        if let Some(ty) = self.expression_type_hint(target)
            && matches!(DartType::non_nullable(&ty), DartType::Function { .. })
        {
            drop(self.lower_expr(target));
            return Expr::Str("Function".to_owned());
        }
        let generic = self.expression_type_hint(target).is_none_or(|ty| {
            let DartType::Named { name, .. } = ty.non_nullable() else {
                return true;
            };
            self.project.is_none_or(|index| {
                index
                    .vtable_family(name)
                    .and_then(|root| index.vtable_bases.get(&root))
                    .is_some_and(|base| base.generic_members)
            })
        });
        if generic {
            let construct = "`runtimeType` of a value whose class may be generic \
                (needs [FLAVOR-DART-RUNTIME-TYPE])";
            return self.unlowered(construct, pos);
        }
        runtime_type_of(self.lower_expr(target))
    }
}

/// The binder a cast's value is checked at its target type in.
const CAST_BINDER: &str = "__dart#cast";

impl Lowerer<'_> {
    /// [FLAVOR-DART-CHECKED-CAST] Preserve the receiver and check its nominal tag when needed.
    pub(super) fn lower_cast(&mut self, expr: &DartExpr, ty: &DartType, pos: Position) -> Expr {
        // In a vtable method specialized for a concrete class, `this` is that
        // class, as `this is T` already reads it.
        let source = match (expr, &self.vtable_receiver_type) {
            (DartExpr::Ident(name), Some(receiver)) if name == "this" => Some(receiver.clone()),
            _ => self.expression_type_hint(expr),
        };
        if let Some(DartType::Nullable(inner)) = &source
            && !matches!(ty, DartType::Nullable(_))
            && dart_type_string(inner) == dart_type_string(ty)
        {
            self.raises_null_check = true;
            let value = self.lower_expr(expr);
            return nullable::match_present(
                value,
                None,
                Expr::Identifier("value".to_owned()),
                nullable::raise_error("Null check operator used on a null value"),
            );
        }
        if let Some(ref src) = source
            && is_erased_any(src)
            && !is_erased_any(ty)
        {
            return self.lower_erased_cast(expr, src, ty);
        }
        let shadowed: Vec<_> = self.type_scope.iter().collect();
        let members = match self.project.map_or(Ok(None), |project| {
            project.vtable_cast_members(source.as_ref(), ty, &shadowed)
        }) {
            Ok(members) => members,
            Err(construct) => return self.unlowered(construct, pos),
        };
        // A raw generic target that always passes keeps the value's own view:
        // binding it at the raw type would erase every type argument to `any`.
        let raw = self.project.is_some_and(|project| {
            dart_type_string(&project.pad_raw_generics(ty)) != dart_type_string(ty)
        });
        if members.is_none() && raw {
            return self.lower_expr(expr);
        }
        let value = self.lower_expr(expr);
        if members.as_ref().is_some_and(Vec::is_empty) {
            self.raises_null_check = true;
            return cast_failure(value, ty);
        }
        let bind = Stmt::Let {
            name: CAST_BINDER.to_owned(),
            mutable: false,
            ty: Some(super::synthetic_type(self.lower_type(ty))),
            value,
            doc: None,
            position: Some(pos),
        };
        let bound = Expr::Identifier(CAST_BINDER.to_owned());
        let mut statements = vec![bind];
        if let Some(members) = members {
            self.raises_null_check = true;
            statements.push(cast_guard(bound.clone(), members, ty, pos));
        }
        Expr::Block {
            statements,
            value: Some(Box::new(bound)),
            position: Some(pos),
        }
    }

    fn lower_erased_cast(&mut self, expr: &DartExpr, src: &DartType, ty: &DartType) -> Expr {
        let src_nullable = matches!(src, DartType::Nullable(_));
        let tgt_nullable = matches!(ty, DartType::Nullable(_));
        let tgt_inner = DartType::non_nullable(ty);
        let target_te = self.lower_type(tgt_inner);
        let value = self.lower_expr(expr);
        let typed_pat = Pattern::TypeAnnotated {
            name: CAST_BINDER.to_owned(),
            ty: target_te,
        };
        let matched = if tgt_nullable {
            nullable::some_expr(Expr::Identifier(CAST_BINDER.to_owned()))
        } else {
            Expr::Identifier(CAST_BINDER.to_owned())
        };
        let fallback = if tgt_nullable {
            nullable::null_expr()
        } else {
            self.raises_null_check = true;
            nullable::raise_error("type cast failed")
        };
        nullable::match_maybe_some(src_nullable, value, typed_pat, matched, fallback)
    }

    /// Sound `e is T` / `e is! T` lowering when `e`'s static type is closed:
    /// covers `T <: U`, `T? is T`, `T? is Null`, and disjoint leaf primitives.
    pub(super) fn lower_static_type_test(
        &mut self,
        expr: &DartExpr,
        negated: bool,
        ty: &DartType,
    ) -> Option<Expr> {
        let ty = super::lower::awaited(ty);
        if let DartType::Named {
            name: tgt_n,
            args: tgt_args,
            ..
        } = ty
            && tgt_args.is_empty()
            && matches!(tgt_n.as_str(), "List" | "Iterable" | "Set")
            && let Some(src) = self.expression_type_hint(expr)
            && let DartType::Named { name: src_n, .. } = DartType::non_nullable(&src)
            && matches!(src_n.as_str(), "List" | "Iterable" | "Set")
        {
            let value = self.lower_expr(expr);
            return Some(if matches!(src, DartType::Nullable(_)) {
                nullable::presence(value, !negated)
            } else {
                discard_and_bool(value, !negated)
            });
        }
        let fallback = ProjectIndex::default();
        let index = self.project.unwrap_or(&fallback);
        let shadowed: Vec<_> = self.type_scope.iter().collect();
        if !closed_avoiding(index, ty, &shadowed) {
            return None;
        }
        if let Some(source) = self
            .expression_type_hint(expr)
            .map(|hint| super::lower::awaited(&hint).clone())
            && closed_avoiding(index, &source, &shadowed)
        {
            if let Some(outcome) = static_type_test_outcome(index, &source, ty) {
                let value = self.lower_expr(expr);
                return Some(match outcome {
                    StaticTestOutcome::Always(answer) => discard_and_bool(value, answer ^ negated),
                    StaticTestOutcome::PresentIfNotNull => nullable::presence(value, !negated),
                    StaticTestOutcome::PresentIfNull => nullable::presence(value, negated),
                });
            }
            if let Some((variants, source_nullable)) = same_file_sum_variants(index, &source, ty) {
                let value = self.lower_expr(expr);
                return Some(match_sum_variants(
                    value,
                    variants,
                    source_nullable,
                    negated,
                ));
            }
        }
        let variants = target_sum_variants(index, ty)?;
        let value = self.lower_expr(expr);
        Some(match_sum_variants(value, variants, false, negated))
    }
}

/// Concrete variants for `target` when `target` belongs to a same-file
/// abstract/sealed sum type (even if the receiver's static type is unannotated,
/// e.g. an untyped lambda parameter like `(tester) async { if (tester.binding is Sub) ... }`).
fn target_sum_variants(index: &ProjectIndex, target: &DartType) -> Option<Vec<String>> {
    let target_inner = DartType::non_nullable(target);
    let DartType::Named { name: tgt_name, .. } = target_inner else {
        return None;
    };
    let (tgt_file, tgt_cls) = index.classes.get(tgt_name)?;
    let parent_name = super::lower::superclass_name(tgt_cls)?;
    let (parent_file, parent_cls) = index.classes.get(&parent_name)?;
    if parent_file != tgt_file
        || (!parent_cls.is_abstract && !parent_cls.is_sealed)
        || index.vtable_family(&parent_name).is_some()
        || index.vtable_family(tgt_name).is_some()
    {
        return None;
    }
    let variants = concrete_subtypes_in_file(index, *tgt_file, target_inner);
    (!variants.is_empty()).then_some(variants)
}

fn concrete_subtypes_in_file(
    index: &ProjectIndex,
    file: usize,
    target_inner: &DartType,
) -> Vec<String> {
    index
        .classes
        .values()
        .filter(|(f, cls)| {
            *f == file
                && !cls.is_abstract
                && !cls.is_sealed
                && closed_subtype(index, &declared_instance(cls), target_inner) == Some(true)
        })
        .map(|(_, cls)| cls.name.clone())
        .collect()
}

fn same_file_sum_variants(
    index: &ProjectIndex,
    source: &DartType,
    target: &DartType,
) -> Option<(Vec<String>, bool)> {
    let (source_inner, source_nullable) = match source {
        DartType::Nullable(inner) => (inner.as_ref(), true),
        other => (other, false),
    };
    let target_inner = DartType::non_nullable(target);
    let DartType::Named { name: src_name, .. } = source_inner else {
        return None;
    };
    let DartType::Named { name: tgt_name, .. } = target_inner else {
        return None;
    };
    let (src_file, src_cls) = index.classes.get(src_name)?;
    if (!src_cls.is_abstract && !src_cls.is_sealed) || index.vtable_family(src_name).is_some() {
        return None;
    }
    let (tgt_file, _) = index.classes.get(tgt_name)?;
    if tgt_file != src_file || closed_subtype(index, target_inner, source_inner) != Some(true) {
        return None;
    }
    let variants = concrete_subtypes_in_file(index, *src_file, target_inner);
    (!variants.is_empty()).then_some((variants, source_nullable))
}

fn match_sum_variants(
    value: Expr,
    variants: Vec<String>,
    source_nullable: bool,
    negated: bool,
) -> Expr {
    let inner_match = |scrutinee: Expr| {
        let arms: Vec<_> = variants
            .into_iter()
            .map(|name| MatchArm {
                pattern: Pattern::Constructor {
                    name,
                    fields: Vec::new(),
                    sub_patterns: Vec::new(),
                },
                body: Expr::Bool(!negated),
            })
            .collect();
        finish_bool_match(scrutinee, arms, negated)
    };
    if !source_nullable {
        return inner_match(value);
    }
    nullable::match_present(
        value,
        None,
        inner_match(Expr::Identifier("value".to_owned())),
        Expr::Bool(negated),
    )
}

enum StaticTestOutcome {
    Always(bool),
    PresentIfNotNull,
    PresentIfNull,
}

fn static_type_test_outcome(
    index: &ProjectIndex,
    source: &DartType,
    target: &DartType,
) -> Option<StaticTestOutcome> {
    if closed_subtype(index, source, target) == Some(true) {
        return Some(StaticTestOutcome::Always(true));
    }
    if let (
        DartType::Named { name: src_n, .. },
        DartType::Named {
            name: tgt_n,
            args: tgt_args,
            ..
        },
    ) = (source, target)
        && tgt_args.is_empty()
        && matches!(src_n.as_str(), "List" | "Iterable" | "Set")
        && matches!(tgt_n.as_str(), "List" | "Iterable" | "Set")
    {
        return Some(StaticTestOutcome::Always(true));
    }
    if let DartType::Nullable(inner) = source {
        if named(target, "Null") {
            return Some(StaticTestOutcome::PresentIfNull);
        }
        if !matches!(target, DartType::Nullable(_)) {
            if closed_subtype(index, inner, target) == Some(true) {
                return Some(StaticTestOutcome::PresentIfNotNull);
            }
            if is_disjoint_leaf(index, inner, target) {
                return Some(StaticTestOutcome::Always(false));
            }
        }
        return None;
    }
    if is_disjoint_leaf(index, source, target) {
        return Some(StaticTestOutcome::Always(false));
    }
    None
}

fn is_disjoint_leaf(index: &ProjectIndex, actual: &DartType, target: &DartType) -> bool {
    let DartType::Named { name, args, .. } = actual else {
        return false;
    };
    args.is_empty()
        && matches!(name.as_str(), "bool" | "int" | "double" | "String" | "Null")
        && closed_subtype(index, actual, target) == Some(false)
        && closed_subtype(index, target, actual) == Some(false)
}

pub(super) fn discard_and_bool(value: Expr, answer: bool) -> Expr {
    if matches!(value, Expr::Identifier(_)) {
        return Expr::Bool(answer);
    }
    Expr::Match {
        value: Box::new(value),
        arms: vec![MatchArm {
            pattern: Pattern::Wildcard,
            body: Expr::Bool(answer),
        }],
    }
}

/// Dart's failed-cast error for `value` at `ty`.
fn cast_failure(value: Expr, ty: &DartType) -> Expr {
    let target = super::receiver_witness::witness_key(ty).unwrap_or_else(|| dart_type_string(ty));
    nullable::raise_string(Expr::InterpolatedStr(vec![
        InterpolatedPart::Text("type '".to_owned()),
        InterpolatedPart::Expr(runtime_type_of(value)),
        InterpolatedPart::Text(format!(
            "' is not a subtype of type '{target}' in type cast"
        )),
    ]))
}

fn cast_guard(value: Expr, members: Vec<String>, ty: &DartType, pos: Position) -> Stmt {
    let failure = cast_failure(value.clone(), ty);
    let guard = crate::desugar::bool_match(
        matches_runtime_type(value, members, false),
        super::lower_expr::unit_expr(),
        failure,
    );
    Stmt::Expr {
        value: guard,
        doc: None,
        position: Some(pos),
    }
}
