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

#[path = "params/propagate.rs"]
mod propagate;

/// For each function that owns any, which of its parameters it owns.
pub(crate) type OwnedParameters = BTreeMap<String, Vec<bool>>;

/// Whether `e` can evaluate to the binding `name` itself.
fn yields(e: &Expr, name: &str) -> bool {
    propagate::yields_some(e, &|tail| is_named(tail, name))
}

/// Whether `e` can evaluate to a closure that captures the binding `name`: the
/// closure leaves the function, so it must own what it captured and the
/// parameter is taken by move [MEM-OWNERSHIP-STATIC-CLOSURES].
fn yields_closure_over(e: &Expr, name: &str) -> bool {
    propagate::yields_some(e, &|tail| {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(tail, &mut free);
        matches!(tail, Expr::Lambda { .. }) && free.contains(name)
    })
}

/// The collection builtins whose first argument is the source of a new version
/// [MEM-OWNERSHIP-STATIC-SHARING].
const DERIVING: [&str; 11] = [
    "listAppend",
    "listDrop",
    "listTake",
    "listSlice",
    "listPrepend",
    "listReverse",
    "listSort",
    "listConcat",
    "mapSet",
    "mapRemove",
    "mapMerge",
];

/// The builtins a loop reads a kept list or text with, through a cursor.
const READING: [&str; 2] = ["listGet", "byteAt"];

/// Whether `body` makes a new version out of the binding `name` and never reads
/// it by position. A loop that passes such an owned parameter on moves it from
/// round to round, so that the last round can write into it in place. One that
/// is read by position stays where it is, for the reads' cursor.
pub(crate) fn only_derived_from(body: &Expr, name: &str) -> bool {
    given_first_to(AstNode::Expression(body), name, &DERIVING)
        && !given_first_to(AstNode::Expression(body), name, &READING)
}

/// Whether a call under `node` gives the binding `name` first to one of `builtins`.
fn given_first_to(node: AstNode<'_>, name: &str, builtins: &[&str]) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            ..
        }) => {
            matches!(named_callee(function), Some(Expr::Identifier(callee)) if builtins.contains(&callee.as_str()))
                && arguments.first().is_some_and(|first| is_named(first, name))
        }
        _ => false,
    };
    let mut found = here;
    node.for_each_child(|child| found = found || given_first_to(child, name, builtins));
    found
}

/// Whether `e` is the binding `name` itself.
fn is_named(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Identifier(found) if found == name)
}

/// Whether a call of `function` derives a collection that keeps `name`, one of
/// its `arguments`.
fn derives(function: &Expr, arguments: &[Expr], name: &str) -> bool {
    // Every argument is kept by the new version but a removed key.
    let kept = match named_callee(function) {
        Some(Expr::Identifier(callee)) if callee == "mapRemove" => 1,
        Some(Expr::Identifier(callee)) if DERIVING.contains(&callee.as_str()) => arguments.len(),
        _ => 0,
    };
    let mut kept = arguments.iter().take(kept);
    kept.any(|argument| is_named(argument, name))
}

/// Whether the function body under `node` hands the binding `name` itself to a
/// value it builds: a field of a record or object, or the source, element, key
/// or value of a derived collection, or awaits it. Like a parameter it returns, such a parameter is taken by move
/// [MEM-OWNERSHIP-STATIC-PARAMETERS]. A nested closure is a function of its own.
/// With `parts`, the base of an updated copy counts too: see [`infer`].
fn stores(node: AstNode<'_>, name: &str, parts: bool) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        AstNode::Expression(Expr::TypeConstructor { fields, .. } | Expr::Object(fields)) => {
            fields.iter().any(|field| is_named(&field.value, name))
        }
        // Under ownership an `await` takes the fiber's managed result, so it
        // takes the fiber [MEM-OWNERSHIP-STATIC-FIBERS].
        AstNode::Expression(Expr::Await(fiber)) => parts && is_named(fiber, name),
        // An updated copy takes the fields it keeps out of its base.
        AstNode::Expression(Expr::Update { record, fields }) => {
            (parts && record == name) || fields.iter().any(|field| is_named(&field.value, name))
        }
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            ..
        }) => derives(function, arguments, name),
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || stores(child, name, parts));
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
/// [MEM-OWNERSHIP-STATIC-PATHS].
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
            let scrutinee_ty = rooted_expr_type(cg, value, name, param_ty);
            arms.iter().any(|arm| {
                managed_pattern_binders(cg, &arm.pattern, scrutinee_ty.as_ref())
                    .into_iter()
                    .any(|part| {
                        stores(AstNode::Expression(&arm.body), &part, true)
                            && !rebinds(AstNode::Expression(&arm.body), &part)
                    })
            })
        }
        AstNode::Expression(
            Expr::TypeConstructor { fields, .. }
            | Expr::Object(fields)
            | Expr::Update { fields, .. },
        ) => fields.iter().any(|f| {
            matches!(f.value, Expr::FieldAccess { .. })
                && rooted_expr_type(cg, &f.value, name, param_ty)
                    .is_some_and(|ty| crate::types::is_managed(&ty))
        }),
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
    scrutinee_ty: Option<&osprey_types::Type>,
) -> Vec<String> {
    if let osprey_ast::Pattern::Or(alts) = pattern {
        return alts
            .iter()
            .flat_map(|alt| managed_pattern_binders(cg, alt, scrutinee_ty))
            .collect();
    }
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
    let labels: Vec<&str> = if fields.is_empty() {
        ctor.fields.iter().map(|(f, _)| f.as_str()).collect()
    } else {
        fields.iter().map(String::as_str).collect()
    };
    let pairs: Vec<(&str, &str)> = if sub_patterns.is_empty() {
        labels.into_iter().map(|f| (f, f)).collect()
    } else {
        labels
            .into_iter()
            .zip(sub_patterns)
            .filter_map(|(f, sub)| Some((f, pattern_binder_name(sub)?)))
            .collect()
    };
    pairs
        .into_iter()
        .filter(|(field, _)| {
            crate::aggregate::variant_field_type_on(cg, scrutinee_ty, variant, field)
                .or_else(|| cg.ctor_field_ty(variant, field).cloned())
                .is_some_and(|ty| crate::types::is_managed(&ty))
        })
        .map(|(_, binder)| binder.to_owned())
        .collect()
}

fn rooted_expr_type(
    cg: &Codegen,
    expr: &Expr,
    name: &str,
    param_ty: Option<&osprey_types::Type>,
) -> Option<osprey_types::Type> {
    let mut chain = Vec::new();
    let mut cur = expr;
    while let Expr::FieldAccess { target, field } = cur {
        chain.push(field.as_str());
        cur = target.as_ref();
    }
    if !is_named(cur, name) {
        return None;
    }
    chain
        .into_iter()
        .rev()
        .try_fold(param_ty.cloned()?, |owner, step| {
            cg.prog.field_type(&owner, step)
        })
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
        // Only `--memory=ownership` takes a part out of what holds it. Reference
        // counting retains the part either way, so owning the whole would add a
        // retain and a release to every call and save none (#868).
        let parts = cg.ownership.on;
        // An update of a parameter the function owns keeps its block [MEM-REUSE-WHEN].
        let reuses = super::reuses(cg);
        // A part that is a plain number is copied out, not taken.
        let takes = parts && cg.fn_ret_ltype(name).is_some_and(LType::is_managed_ptr);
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
                    || (takes && yields_part(body, &p.name))
                    || (takes
                        && stores_managed_part(cg, AstNode::Expression(body), &p.name, param_ty))
                    || stores(AstNode::Expression(body), &p.name, parts || reuses)
                    || rebuilds(cg, body, &p.name, param_ty))
                    && !rebinds(AstNode::Expression(body), &p.name)
            })
            .collect();
        if owned.contains(&true) {
            drop(cg.ownership.owned_parameters.insert(name.clone(), owned));
        }
    }
    propagate::propagate(cg, program, &values);
}

/// Whether `body` builds its record parameter `name` again from its own fields.
fn rebuilds(cg: &Codegen, body: &Expr, name: &str, ty: Option<&osprey_types::Type>) -> bool {
    let owner = ty.and_then(|ty| crate::types::owner_name(&cg.prog, ty));
    owner.is_some_and(|owner| {
        crate::aggregate::rebuilds(cg, AstNode::Expression(body), name, &owner)
    })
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
    let entry = Entry::fill(cg, v).named(cg, name);
    cg.arc.unscoped_parameters.push(name.to_owned());
    super::push_parent(cg, entry);
}

/// Remove an owned parameter's frame-0 ledger entry and null its initial slot,
/// returning `true` when the caller transferred ownership of `name` (#507). An
/// inlined argument held under that name is no parameter ([`super::reread`]).
pub(crate) fn take_parameter_entry(cg: &mut Codegen, name: &str) -> bool {
    let Some(frame) = cg.arc.frames.first_mut() else {
        return false;
    };
    let Some(at) = frame
        .iter()
        .rposition(|e| e.name.as_deref() == Some(name) && !e.lent && e.binding_scope.is_some())
    else {
        return false;
    };
    let slot = frame.remove(at).slot;
    cg.arc.unscoped_parameters.retain(|param| param != name);
    super::clear(cg, &slot);
    true
}

/// Register a loop-reloaded managed parameter as an owned named binding in the
/// current iteration frame so last-use moves take it in place (#507).
pub(crate) fn own_named_in_current_frame(cg: &mut Codegen, name: &str, v: &Value) {
    if !super::managed(cg, v) {
        return;
    }
    let entry = Entry::fill(cg, v).named(cg, name);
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
/// else needs a reference of its own to give. The giver can't use it
/// again [MEM-OWNERSHIP-STATIC-PARAMETERS].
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
