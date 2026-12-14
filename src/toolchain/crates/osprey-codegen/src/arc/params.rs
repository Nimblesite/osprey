//! Owned parameters [GC-ARC-PERCEUS] (Perceus TR §2.2; the calling rule is
//! [MEM-OWNERSHIP-STATIC-PARAMETERS] in docs/specs/compiler/0018-MemoryManagement.md).
//!
//! A parameter is normally a borrow: the caller keeps the value alive for the
//! call. A function whose result can be one of its parameters would have to
//! count a reference to hand it back, so it takes ownership of that parameter
//! instead: the caller gives its reference up at the call, and the function
//! returns it or releases it.
use super::{Codegen, Entry, Need};
use crate::llty::{LType, Value};
use osprey_ast::{AstNode, Expr, Program, Stmt};
use std::collections::{BTreeMap, BTreeSet};

/// For each function that owns any, which of its parameters it owns.
pub(crate) type OwnedParameters = BTreeMap<String, Vec<bool>>;

/// Whether some expression `e` can evaluate to, through blocks and the arms
/// of a `match`, satisfies `found`.
fn yields_some(e: &Expr, found: &dyn Fn(&Expr) -> bool) -> bool {
    match e {
        Expr::Block {
            value: Some(tail), ..
        } => yields_some(tail, found),
        Expr::Match { arms, .. } => arms.iter().any(|arm| yields_some(&arm.body, found)),
        _ => found(e),
    }
}

/// Whether `e` can evaluate to the binding `name` itself.
fn yields(e: &Expr, name: &str) -> bool {
    yields_some(e, &|tail| is_named(tail, name))
}

/// Whether `e` can evaluate to a closure that captures the binding `name`: the
/// closure leaves the function, so it must own what it captured and the
/// parameter is taken by move [MEM-OWNERSHIP-STATIC-CLOSURES].
fn yields_closure_over(e: &Expr, name: &str) -> bool {
    yields_some(e, &|tail| {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(tail, &mut free);
        matches!(tail, Expr::Lambda { .. }) && free.contains(name)
    })
}

/// The collection builtins whose first argument is the source of a new version
/// [MEM-OWNERSHIP-STATIC-SHARING].
const DERIVING: [&str; 9] = [
    "listAppend",
    "listDrop",
    "listPrepend",
    "listReverse",
    "listSort",
    "listConcat",
    "mapSet",
    "mapRemove",
    "mapMerge",
];

/// Whether `e` is the binding `name` itself.
fn is_named(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Identifier(found) if found == name)
}

/// Whether the function body under `node` hands the binding `name` itself to a
/// value it builds: a field of a record or object, or the source, element, key
/// or value of a derived collection. Like a parameter it returns, such a parameter is taken by move
/// [MEM-OWNERSHIP-STATIC-PARAMETERS]. A nested closure is a function of its own.
fn stores(node: AstNode<'_>, name: &str) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        AstNode::Expression(Expr::TypeConstructor { fields, .. } | Expr::Object(fields)) => {
            fields.iter().any(|field| is_named(&field.value, name))
        }
        // An updated copy takes the fields it keeps out of its base.
        AstNode::Expression(Expr::Update { record, fields }) => {
            record == name || fields.iter().any(|field| is_named(&field.value, name))
        }
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            ..
        }) => {
            // Every argument is kept by the new version but a removed key.
            let kept = match named_callee(function) {
                Some(Expr::Identifier(callee)) if callee == "mapRemove" => 1,
                Some(Expr::Identifier(callee)) if DERIVING.contains(&callee.as_str()) => {
                    arguments.len()
                }
                _ => 0,
            };
            arguments
                .iter()
                .take(kept)
                .any(|argument| is_named(argument, name))
        }
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || stores(child, name));
    here || below
}

/// Whether `e` is the binding `name` or a field read out of it.
fn rooted(e: &Expr, name: &str) -> bool {
    match e {
        Expr::FieldAccess { target, .. } => rooted(target, name),
        _ => is_named(e, name),
    }
}

/// Whether `e` can evaluate to a part of the binding `name`: a field of it, or
/// what a pattern binds out of it. A function that returns part of a parameter
/// takes that part out of it, so it owns the parameter and frees the rest
/// [MEM-OWNERSHIP-STATIC-PATHS]; `part_outlives_holder` proves the part
/// survives that free [MEM-OWNERSHIP-STATIC-MODEL].
fn yields_part(e: &Expr, name: &str) -> bool {
    match e {
        Expr::FieldAccess { target, .. } => rooted(target, name),
        Expr::Block {
            value: Some(tail), ..
        } => yields_part(tail, name),
        Expr::Match { value, arms } => arms.iter().any(|arm| {
            let bound = osprey_ast::freevars::pattern_bindings(&arm.pattern);
            let of_bound = |part: &String| yields(&arm.body, part) || yields_part(&arm.body, part);
            (rooted(value, name) && bound.iter().any(of_bound)) || yields_part(&arm.body, name)
        }),
        _ => false,
    }
}

/// Whether `node` stores a managed field or pattern-bound managed part of
/// parameter `name` (at type `param_ty`) into a new value, requiring `name` to
/// be passed owned so the part can be taken out of it (#521).
fn stores_managed_part(
    cg: &Codegen,
    node: AstNode<'_>,
    name: &str,
    param_ty: Option<&osprey_types::Type>,
) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        AstNode::Expression(Expr::Match { value, arms }) if rooted(value, name) => {
            arms.iter().any(|arm| {
                managed_pattern_binders(cg, &arm.pattern, param_ty)
                    .into_iter()
                    .any(|part| {
                        stores(AstNode::Expression(&arm.body), &part)
                            && !rebinds(AstNode::Expression(&arm.body), &part)
                    })
            })
        }
        AstNode::Expression(
            Expr::TypeConstructor { fields, .. }
            | Expr::Object(fields)
            | Expr::Update { fields, .. },
        ) => fields
            .iter()
            .any(|f| field_access_is_managed_part(cg, &f.value, name, param_ty)),
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || stores_managed_part(cg, child, name, param_ty));
    here || below
}

fn pattern_binder_name(pattern: &osprey_ast::Pattern) -> Option<&str> {
    match pattern {
        osprey_ast::Pattern::Binding(name) | osprey_ast::Pattern::TypeAnnotated { name, .. } => {
            Some(name.as_str())
        }
        _ => None,
    }
}

fn managed_pattern_binders(
    cg: &Codegen,
    pattern: &osprey_ast::Pattern,
    param_ty: Option<&osprey_types::Type>,
) -> Vec<String> {
    let osprey_ast::Pattern::Constructor {
        name: variant,
        fields,
        sub_patterns,
    } = pattern
    else {
        return Vec::new();
    };
    let Some(ctor) = cg.prog.ctors.get(variant) else {
        return Vec::new();
    };
    let pairs: Vec<(&str, &str)> = if fields.is_empty() {
        ctor.fields
            .iter()
            .zip(sub_patterns)
            .filter_map(|((f, _), sub)| Some((f.as_str(), pattern_binder_name(sub)?)))
            .collect()
    } else if !sub_patterns.is_empty() {
        fields
            .iter()
            .zip(sub_patterns)
            .filter_map(|(f, sub)| Some((f.as_str(), pattern_binder_name(sub)?)))
            .collect()
    } else {
        fields.iter().map(|f| (f.as_str(), f.as_str())).collect()
    };
    pairs
        .into_iter()
        .filter(|(field, _)| variant_field_is_managed(cg, param_ty, variant, field))
        .map(|(_, binder)| binder.to_owned())
        .collect()
}

fn variant_field_is_managed(
    cg: &Codegen,
    param_ty: Option<&osprey_types::Type>,
    variant: &str,
    field: &str,
) -> bool {
    crate::aggregate::variant_field_type_on(cg, param_ty, variant, field)
        .or_else(|| param_ty.and_then(|ty| cg.prog.field_type(ty, field)))
        .or_else(|| cg.ctor_field_ty(variant, field).cloned())
        .is_some_and(|ty| crate::types::ltype_of(&ty).is_managed_ptr())
}

fn field_access_is_managed_part(
    cg: &Codegen,
    expr: &Expr,
    name: &str,
    param_ty: Option<&osprey_types::Type>,
) -> bool {
    let Expr::FieldAccess { target, field } = expr else {
        return false;
    };
    let mut chain = vec![field.as_str()];
    let mut cur = target.as_ref();
    while let Expr::FieldAccess { target, field } = cur {
        chain.push(field.as_str());
        cur = target.as_ref();
    }
    if !is_named(cur, name) {
        return false;
    }
    let mut ty = param_ty.cloned();
    for step in chain.into_iter().rev() {
        ty = ty.and_then(|owner| cg.prog.field_type(&owner, step));
    }
    ty.is_some_and(|ty| crate::types::ltype_of(&ty).is_managed_ptr())
}

/// Whether anything under `node` binds `name` again, hiding the parameter.
fn rebinds(node: AstNode<'_>, name: &str) -> bool {
    let here = match node {
        AstNode::Statement(Stmt::Let { name: bound, .. }) => bound == name,
        AstNode::Expression(Expr::Lambda { parameters, .. }) => {
            parameters.iter().any(|parameter| parameter.name == name)
        }
        AstNode::Expression(Expr::Match { arms, .. }) => arms.iter().any(|arm| {
            osprey_ast::freevars::pattern_bindings(&arm.pattern)
                .iter()
                .any(|bound| bound == name)
        }),
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || rebinds(child, name));
    here || below
}

/// Collect every name used as a value rather than called: a function passed
/// around is called through a pointer that cannot say which parameters it owns.
fn value_uses(node: AstNode<'_>, out: &mut BTreeSet<String>) {
    let called = match node {
        AstNode::Expression(Expr::Call { function, .. }) => named_callee(function),
        _ => None,
    };
    match node {
        AstNode::Expression(Expr::Identifier(name)) => {
            let _ = out.insert(name.clone());
        }
        AstNode::Expression(Expr::Path(path)) => {
            let _ = out.insert(path.to_string());
        }
        _ => {}
    }
    node.for_each_child(|child| value_uses_except(child, called, out));
}

/// [`value_uses`] of `node`, apart from the identifier `called`: a callee, which
/// an explicit type application may wrap.
fn value_uses_except(node: AstNode<'_>, called: Option<&Expr>, out: &mut BTreeSet<String>) {
    match (node, called) {
        (AstNode::Expression(e), Some(name)) if std::ptr::eq(e, name) => {}
        (AstNode::Expression(Expr::TypeApply { .. }), Some(_)) => {
            node.for_each_child(|child| value_uses_except(child, called, out));
        }
        _ => value_uses(node, out),
    }
}

/// The identifier a call's callee names, through any explicit type application.
pub(super) fn named_callee(function: &Expr) -> Option<&Expr> {
    match function {
        Expr::Identifier(_) => Some(function),
        Expr::TypeApply { function, .. } => named_callee(function),
        _ => None,
    }
}

/// Decide which parameters each function of `program` owns. Only a plain
/// function of an executable qualifies: one that is emitted once, called only
/// by name, and that no host calls.
pub(crate) fn infer(cg: &mut Codegen, program: &Program) {
    if !cg.only_entry_is_external() {
        return;
    }
    let mut values = BTreeSet::new();
    for statement in &program.statements {
        value_uses(AstNode::Statement(statement), &mut values);
    }
    for statement in &program.statements {
        let Stmt::Function {
            name,
            parameters,
            body,
            ..
        } = statement
        else {
            continue;
        };
        if name == "main" || values.contains(name) {
            continue;
        }
        // A part that is a plain number is copied out, not taken.
        let managed = cg.fn_ret_ltype(name).is_some_and(LType::is_managed_ptr);
        let param_types = cg
            .prog
            .functions
            .get(name)
            .map(|(params, _)| params.as_slice());
        let owned: Vec<bool> = parameters
            .iter()
            .enumerate()
            .map(|(index, p)| {
                let param_ty = param_types.and_then(|types| types.get(index));
                (yields(body, &p.name)
                    || yields_closure_over(body, &p.name)
                    || (managed && yields_part(body, &p.name))
                    || (managed
                        && stores_managed_part(cg, AstNode::Expression(body), &p.name, param_ty))
                    || stores(AstNode::Expression(body), &p.name))
                    && !rebinds(AstNode::Expression(body), &p.name)
            })
            .collect();
        if owned.contains(&true) {
            drop(cg.ownership.owned_parameters.insert(name.clone(), owned));
        }
    }
}

/// The parameters `function` owns: an instantiation of a generic function owns
/// what the function it was made from owns.
fn owned_by<'a>(cg: &'a Codegen, function: &str) -> Option<&'a Vec<bool>> {
    let written = crate::monofn::source_name(function);
    cg.ownership.owned_parameters.get(written)
}

/// Whether `function` owns any of its parameters.
pub(crate) fn owns_a_parameter(cg: &Codegen, function: &str) -> bool {
    owned_by(cg, function).is_some()
}

pub(crate) fn owns(cg: &Codegen, function: &str, index: usize) -> bool {
    let owned = owned_by(cg, function);
    owned
        .and_then(|owned| owned.get(index))
        .copied()
        .unwrap_or(false)
}

/// `function` begins with its parameter `index`, named `name`, bound to `v`:
/// when it owns that parameter, the ledger holds the reference the caller gave.
pub(crate) fn own_parameter(cg: &mut Codegen, function: &str, index: usize, name: &str, v: &Value) {
    if !owns(cg, function, index) || !super::managed(cg, v) {
        return;
    }
    let pointer = super::as_i8ptr(cg, v);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {pointer}, i8** {slot}"));
    let entry = Entry {
        operand: v.operand.clone(),
        name: Some(name.to_owned()),
        binding_scope: cg.scope_id(),
        slot,
        pure_scalar: false,
        lent: false,
    };
    cg.arc.unscoped_parameters.push(name.to_owned());
    super::push_parent(cg, entry);
}

/// Remove an owned parameter's frame-0 ledger entry and null its initial slot,
/// returning `true` when the caller transferred ownership of `name` (#507).
pub(crate) fn take_parameter_entry(cg: &mut Codegen, name: &str) -> bool {
    let Some(frame) = cg.arc.frames.first_mut() else {
        return false;
    };
    let Some(at) = frame
        .iter()
        .rposition(|e| e.name.as_deref() == Some(name) && !e.lent)
    else {
        return false;
    };
    let slot = frame.remove(at).slot;
    cg.arc.unscoped_parameters.retain(|param| param != name);
    cg.emit(format!("store i8* null, i8** {slot}"));
    true
}

/// Register a loop-reloaded managed parameter as an owned named binding in the
/// current iteration frame so last-use moves take it in place (#507).
pub(crate) fn own_named_in_current_frame(cg: &mut Codegen, name: &str, v: &Value) {
    if !super::managed(cg, v) {
        return;
    }
    let pointer = super::as_i8ptr(cg, v);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {pointer}, i8** {slot}"));
    let entry = Entry {
        operand: v.operand.clone(),
        name: Some(name.to_owned()),
        binding_scope: cg.scope_id(),
        slot,
        pure_scalar: false,
        lent: false,
    };
    cg.arc.unscoped_parameters.push(name.to_owned());
    if let Some(frame) = cg.arc.frames.last_mut() {
        frame.push(entry);
    }
}

/// Run `body` with a fresh unscoped-parameter set so an inline fold step scopes
/// only its own owned accumulator without disturbing enclosing parameters.
pub(crate) fn with_unscoped_parameters<T>(
    cg: &mut Codegen,
    body: impl FnOnce(&mut Codegen) -> T,
) -> T {
    let saved = std::mem::take(&mut cg.arc.unscoped_parameters);
    let out = body(cg);
    cg.arc.unscoped_parameters = saved;
    out
}

/// The function body's own block has opened: its owned parameters live in that
/// block's scope, like bindings made there, so last-use release and moves see
/// them.
pub(crate) fn scope_parameters(cg: &mut Codegen) {
    if cg.arc.unscoped_parameters.is_empty() {
        return;
    }
    let scope = cg.scope_id();
    let parameters = std::mem::take(&mut cg.arc.unscoped_parameters);
    for entry in cg.arc.frames.iter_mut().flatten() {
        if entry
            .name
            .as_ref()
            .is_some_and(|name| parameters.contains(name))
        {
            entry.binding_scope = scope;
        }
    }
}

/// Hand one managed argument to a callee that owns its parameter.
pub(crate) fn give_one_argument(cg: &mut Codegen, argument: &Value) {
    if super::managed(cg, argument) && !super::consume_into_store(cg, &argument.operand) {
        super::second_owner_of(cg, argument, None, Need::Given);
        super::retain_val(cg, argument);
    }
}

/// `function` is about to be called with `arguments`: each one it owns is
/// handed over. A fresh value or a binding at its last use moves; anything
/// else needs a reference of its own to give. In the ledger model the gift is
/// a `move`, and `given_is_gone` proves the giver can't use it again
/// [MEM-OWNERSHIP-STATIC-MODEL].
pub(crate) fn give_arguments(cg: &mut Codegen, function: &str, arguments: &[Value]) {
    if !owns_a_parameter(cg, function) {
        return;
    }
    for (index, argument) in arguments.iter().enumerate() {
        if owns(cg, function, index) {
            give_one_argument(cg, argument);
        }
    }
}
