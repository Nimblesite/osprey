//! Conservative compile-time initializer purity and hoisting classification.

use crate::collect_support::Diagnostics;
use crate::model::{DeclKind, ProjectGraph, SymbolKey};
use crate::resolve::{Context, Locals, Resolver};
use osprey_ast::{Expr, InterpolatedPart, NamedArgument, Stmt};
use std::collections::BTreeSet;

/// How a resolved module constant is referenced at use sites (#509).
pub(crate) enum ResolvedConstant {
    Inline(Expr),
    Hoisted(String),
}

/// Built-in union constructors whose type always leaves a sibling type
/// parameter unconstrained without an explicit annotation.
const GENERIC_BUILTIN_CTORS: [&str; 3] = ["Success", "Error", "None"];

/// [MODULES-INIT]: a reference to a declared function, or to a builtin one
/// ([BUILTIN-VALUES]), executes no initializer.
pub(crate) fn is_function_reference(expression: &Expr, graph: &ProjectGraph) -> bool {
    let Expr::Identifier(name) = expression else {
        return false;
    };
    let builtin = osprey_types::builtin_function_type(name);
    matches!(builtin, Some(osprey_types::Type::Fun { .. }))
        || graph.declarations.iter().any(|(key, declaration)| {
            declaration.kind == DeclKind::Function && key.mangled() == name.as_str()
        })
}

/// The link name of every union constructor. Naming or applying one builds
/// data and executes nothing, so it is as constant as what it carries
/// ([MODULES-INIT]).
pub(crate) fn constructors(graph: &ProjectGraph) -> BTreeSet<String> {
    let declared = graph
        .declarations
        .iter()
        .filter(|(_, declaration)| declaration.kind == DeclKind::Constructor)
        .map(|(key, _)| key.mangled());
    let builtin = GENERIC_BUILTIN_CTORS.iter().map(ToString::to_string);
    declared.chain(builtin).collect()
}

/// Mangled constructor names belonging to generic types (which may leave a
/// type parameter unconstrained when constructed without an annotation).
pub(crate) fn generic_constructors(graph: &ProjectGraph) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = GENERIC_BUILTIN_CTORS
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    for (key, stmt) in &graph.implementations {
        let Stmt::Type {
            name,
            type_params,
            variants,
            ..
        } = stmt
        else {
            continue;
        };
        if type_params.is_empty() {
            continue;
        }
        let _ = out.insert(key.mangled());
        for variant in variants {
            if variant.name != *name {
                let mut path = key.parent_path().to_vec();
                path.push(variant.name.clone());
                let _ = out.insert(SymbolKey::new(key.namespace.clone(), path).mangled());
            }
        }
    }
    out
}

/// The top-level constants among `statements`: immutable bindings whose initializers only build
/// data from literals and earlier constants. Skipping one nothing reads changes nothing a program
/// does, as the module constants hoisted to globals are (#509) [MODULES-INIT].
#[must_use]
pub fn constant_bindings(statements: &[Stmt]) -> BTreeSet<String> {
    let mut constants = BTreeSet::new();
    for statement in statements {
        if let Stmt::Let {
            name,
            mutable: false,
            value,
            ..
        } = statement
            && is_pure_with(value, &constants)
        {
            let _ = constants.insert(name.clone());
        }
    }
    constants
}

pub(crate) fn is_pure_with(expression: &Expr, hoisted: &BTreeSet<String>) -> bool {
    match expression {
        Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => true,
        Expr::Identifier(name) => hoisted.contains(name),
        Expr::InterpolatedStr(parts) => parts.iter().all(|part| match part {
            InterpolatedPart::Text(_) => true,
            InterpolatedPart::Expr(value) => is_pure_with(value, hoisted),
        }),
        Expr::List(items, _) => items.iter().all(|item| is_pure_with(item, hoisted)),
        Expr::Block {
            statements, value, ..
        } => is_pure_block(statements, value.as_deref(), hoisted),
        Expr::Map(entries) => entries
            .iter()
            .all(|entry| is_pure_with(&entry.key, hoisted) && is_pure_with(&entry.value, hoisted)),
        // An update builds a fresh record from pure parts exactly as a
        // construction does; its base is another binding, resolved like any
        // name the initializer mentions.
        Expr::Object(fields)
        | Expr::TypeConstructor { fields, .. }
        | Expr::Update { fields, .. } => fields
            .iter()
            .all(|field| is_pure_with(&field.value, hoisted)),
        // Only a constructor is both callable and constant.
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => {
            matches!(function.as_ref(), Expr::Identifier(name) if hoisted.contains(name))
                && call_values(arguments, named_arguments).all(|value| is_pure_with(value, hoisted))
        }
        Expr::Binary { left, right, .. } => {
            is_pure_with(left, hoisted) && is_pure_with(right, hoisted)
        }
        Expr::Unary { operand, .. }
        | Expr::FieldAccess {
            target: operand, ..
        } => is_pure_with(operand, hoisted),
        Expr::Index { target, index } => {
            is_pure_with(target, hoisted) && is_pure_with(index, hoisted)
        }
        _ => false,
    }
}

/// Every value a call passes, positional ones first.
fn call_values<'a>(
    arguments: &'a [Expr],
    named: &'a [NamedArgument],
) -> impl Iterator<Item = &'a Expr> {
    arguments
        .iter()
        .chain(named.iter().map(|argument| &argument.value))
}

/// The innermost constructor argument in `expression` that is not constant:
/// its field name in backticks, or its position.
fn impure_argument(expression: &Expr, constants: &BTreeSet<String>) -> Option<String> {
    let arguments: Vec<(String, &Expr)> = match expression {
        Expr::List(items, _) => {
            return items
                .iter()
                .find_map(|item| impure_argument(item, constants));
        }
        Expr::TypeConstructor { fields, .. } => fields
            .iter()
            .map(|field| (format!("`{}`", field.name), &field.value))
            .collect(),
        Expr::Call {
            function,
            arguments,
            ..
        } if is_pure_with(function, constants) => (1..)
            .map(|position: usize| position.to_string())
            .zip(arguments)
            .collect(),
        _ => Vec::new(),
    };
    let (label, value) = arguments
        .into_iter()
        .find(|(_, value)| !is_pure_with(value, constants))?;
    impure_argument(value, constants).or(Some(label))
}

fn is_pure_block(statements: &[Stmt], value: Option<&Expr>, hoisted: &BTreeSet<String>) -> bool {
    let mut scoped = hoisted.clone();
    for statement in statements {
        let Stmt::Let {
            name,
            mutable: false,
            value,
            ..
        } = statement
        else {
            return false;
        };
        if !is_pure_with(value, &scoped) {
            return false;
        }
        let _ = scoped.insert(name.clone());
    }
    value.is_some_and(|tail| is_pure_with(tail, &scoped))
}

/// Whether evaluating `expression` allocates a heap structure (list, map,
/// record, or formatted string) that should be hoisted once to a module global
/// rather than rebuilt at every call site (#509).
pub(crate) fn allocates_heap(expression: &Expr) -> bool {
    match expression {
        Expr::List(items, _) => !items.is_empty(),
        Expr::Map(entries) => !entries.is_empty(),
        Expr::Object(fields) | Expr::TypeConstructor { fields, .. } => !fields.is_empty(),
        Expr::Call { .. } | Expr::Update { .. } => true,
        Expr::InterpolatedStr(parts) => parts
            .iter()
            .any(|part| matches!(part, InterpolatedPart::Expr(_))),
        Expr::Block {
            statements, value, ..
        } => {
            statements.iter().any(
                |statement| matches!(statement, Stmt::Let { value, .. } if allocates_heap(value)),
            ) || value.as_deref().is_some_and(allocates_heap)
        }
        Expr::Binary {
            op, left, right, ..
        } => {
            (op == "+" && (is_str_expr(left) || is_str_expr(right)))
                || allocates_heap(left)
                || allocates_heap(right)
        }
        Expr::Index {
            target: left,
            index: right,
        } => allocates_heap(left) || allocates_heap(right),
        Expr::Unary { operand, .. }
        | Expr::FieldAccess {
            target: operand, ..
        } => allocates_heap(operand),
        _ => false,
    }
}

fn is_str_expr(expression: &Expr) -> bool {
    matches!(expression, Expr::Str(_) | Expr::InterpolatedStr(_))
}

/// Whether `expression` has a concrete monomorphic type without requiring an
/// explicit annotation (excludes empty collections and generic constructors
/// that stay AST-inlined so polymorphic callers keep fresh instantiations).
pub(crate) fn is_monomorphic(
    expression: &Expr,
    hoisted: &BTreeSet<String>,
    generic_ctors: &BTreeSet<String>,
) -> bool {
    match expression {
        Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => true,
        Expr::Identifier(name) => hoisted.contains(name) && !generic_ctors.contains(name),
        Expr::InterpolatedStr(parts) => parts.iter().all(|part| match part {
            InterpolatedPart::Text(_) => true,
            InterpolatedPart::Expr(value) => is_monomorphic(value, hoisted, generic_ctors),
        }),
        Expr::List(items, _) => {
            !items.is_empty()
                && items
                    .iter()
                    .all(|item| is_monomorphic(item, hoisted, generic_ctors))
        }
        Expr::Map(entries) => {
            !entries.is_empty()
                && entries.iter().all(|entry| {
                    is_monomorphic(&entry.key, hoisted, generic_ctors)
                        && is_monomorphic(&entry.value, hoisted, generic_ctors)
                })
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => {
            is_monomorphic(function, hoisted, generic_ctors)
                && call_values(arguments, named_arguments)
                    .all(|value| is_monomorphic(value, hoisted, generic_ctors))
        }
        Expr::Object(fields) => fields
            .iter()
            .all(|field| is_monomorphic(&field.value, hoisted, generic_ctors)),
        Expr::TypeConstructor { name, fields, .. } => {
            !generic_ctors.contains(name)
                && fields
                    .iter()
                    .all(|field| is_monomorphic(&field.value, hoisted, generic_ctors))
        }
        Expr::Update { record, fields } => {
            hoisted.contains(record)
                && fields
                    .iter()
                    .all(|field| is_monomorphic(&field.value, hoisted, generic_ctors))
        }
        Expr::Block {
            statements, value, ..
        } => is_monomorphic_block(statements, value.as_deref(), hoisted, generic_ctors),
        Expr::Binary { left, right, .. }
        | Expr::Index {
            target: left,
            index: right,
        } => {
            is_monomorphic(left, hoisted, generic_ctors)
                && is_monomorphic(right, hoisted, generic_ctors)
        }
        Expr::Unary { operand, .. }
        | Expr::FieldAccess {
            target: operand, ..
        } => is_monomorphic(operand, hoisted, generic_ctors),
        _ => false,
    }
}

fn is_monomorphic_block(
    statements: &[Stmt],
    value: Option<&Expr>,
    hoisted: &BTreeSet<String>,
    generic_ctors: &BTreeSet<String>,
) -> bool {
    let mut scoped = hoisted.clone();
    for statement in statements {
        let Stmt::Let {
            name,
            mutable: false,
            value,
            ..
        } = statement
        else {
            return false;
        };
        if !is_monomorphic(value, &scoped, generic_ctors) {
            return false;
        }
        let _ = scoped.insert(name.clone());
    }
    value.is_some_and(|tail| is_monomorphic(tail, &scoped, generic_ctors))
}

impl Resolver<'_> {
    /// Resolves a constant initializer and rejects active-path recursion.
    /// Implements [MODULES-CYCLES] and hoists concrete heap-allocating module
    /// constants once (#509).
    pub(crate) fn constant_value(&mut self, key: &SymbolKey) -> Option<ResolvedConstant> {
        if let Some(value) = self.constant_cache.get(key) {
            return Some(ResolvedConstant::Inline(value.clone()));
        }
        if self.hoisted_constants.contains_key(key) {
            return Some(ResolvedConstant::Hoisted(self.link_name(key, false)));
        }
        if self.invalid_constants.contains(key) {
            return None;
        }
        if !self.constant_active.insert(key.clone()) {
            self.record_constant_cycle(key);
            return None;
        }
        let Some(constant) = self.graph.constants.get(key).cloned() else {
            let _ = self.constant_active.remove(key);
            return None;
        };
        let context = Context {
            contribution: constant.contribution,
            source: constant.source,
            namespace: key.namespace.clone(),
            module: constant.module,
        };
        let mut value = constant.value;
        self.rewrite_expr(&mut value, &context, &mut Locals::default());
        let _ = self.constant_active.remove(key);
        let pure = is_pure_with(&value, &self.constant_names);
        if let Some(argument) = impure_argument(&value, &self.constant_names) {
            drop(self.impure_arguments.insert(key.clone(), argument));
        }
        if !(pure || is_function_reference(&value, self.graph))
            || self.invalid_constants.contains(key)
        {
            return None;
        }
        if pure
            && allocates_heap(&value)
            && let Some(link) = self.try_hoist_constant(key, &value, &context)
        {
            return Some(ResolvedConstant::Hoisted(link));
        }
        drop(self.constant_cache.insert(key.clone(), value.clone()));
        Some(ResolvedConstant::Inline(value))
    }

    /// Why `key`'s initializer is refused, naming the argument at fault.
    pub(crate) fn not_constant(&self, key: &SymbolKey) -> String {
        let argument = self
            .impure_arguments
            .get(key)
            .map_or_default(|argument| format!(", and its argument {argument} is not"));
        format!(
            "initializer for `{}` must be a compile-time constant{argument}",
            key.source_name()
        )
    }

    fn record_constant_cycle(&mut self, key: &SymbolKey) {
        let info = self.graph.constants.get(key);
        self.error(
            info.map_or(0, |constant| constant.source),
            info.and_then(|constant| constant.position),
            format!(
                "constant initializer cycle involving `{}`",
                key.source_name()
            ),
        );
        let _ = self.invalid_constants.insert(key.clone());
    }

    fn try_hoist_constant(
        &mut self,
        key: &SymbolKey,
        resolved: &Expr,
        context: &Context,
    ) -> Option<String> {
        let mut binding = self.graph.implementations.get(key)?.clone();
        if let Some(annotation) = self.graph.annotations.get(key).cloned() {
            self.apply_annotation(&mut binding, &annotation, context);
        }
        let Stmt::Let {
            name, ty, value, ..
        } = &mut binding
        else {
            return None;
        };
        if ty.is_none() && !is_monomorphic(resolved, &self.constant_names, &self.generic_ctors) {
            return None;
        }
        if let Some(ty) = ty {
            self.rewrite_type(ty, context, &mut Locals::default());
        }
        let link = self.link_name(key, false);
        name.clone_from(&link);
        *value = resolved.clone();
        let _ = self.constant_names.insert(link.clone());
        drop(self.hoisted_constants.insert(key.clone(), binding));
        self.hoisted_order.push(key.clone());
        Some(link)
    }
}
