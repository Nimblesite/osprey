//! List accumulators a loop owns outright [BUILTIN-LIST-APPEND]
//! [GC-ARC-PERCEUS].
//!
//! `build(i + 1, listAppend(out, x))` and `fold(xs, [], |out, x| =>
//! listAppend(out, x))` give up each version of `out` for the next. When the
//! loop does nothing else with a version that could outlive the step, every
//! list the loop itself made has the loop as its only holder, so the next
//! insert writes it in place: no copy under the tracing collector, which
//! counts no owners, and no ownership check under the others. The loop
//! remembers the last list it made in a stack slot; any other list, such as
//! the one it started from, is copied once. A frame runs once: the runtime
//! refuses to resume a continuation twice ([EFFECTS-RESUME]).
//!
//! The proof is syntactic. An accumulator, or a `let` that names its next
//! version, may only be inserted into, read by [`READS`], handed to the next
//! step or, where a recursive loop ends, used freely.

pub(crate) mod record;
pub(crate) mod write_cursor;
use super::unwrap_block;
use crate::{builder::Codegen, error::Result, iter::Callback};
use osprey_ast::{AstNode, Expr, MatchArm, Parameter, Stmt};
use std::collections::{BTreeSet, HashMap};

/// Builtins that read a list, keep no part of its spine and take no owner.
const READS: [&str; 4] = ["listGet", "length", "listLength", "isEmpty"];

/// The builtins that make a list's next version, and their runtime operation.
const INSERTS: [(&str, &str); 4] = [
    ("listAppend", "append"),
    ("listPrepend", "prepend"),
    ("listDrop", "drop"),
    ("listConcat", "concat"),
];

/// Whether `name` reads the list it is given first and only reads it.
pub(crate) fn reads_list(name: &str) -> bool {
    READS.contains(&name)
}

/// Whether `name` makes the next version of the list it is given first.
pub(crate) fn inserts(name: &str) -> bool {
    INSERTS.iter().any(|(builtin, _)| *builtin == name)
}

/// Whether the program gives `name` a meaning of its own here.
fn redefined(cg: &Codegen, name: &str) -> bool {
    crate::builtin_values::shadowed(cg, name) || cg.inline_lambdas.contains_key(name)
}

/// Whether [`reads_list`] and [`inserts`] name the builtins here.
pub(crate) fn builtins_stand(cg: &Codegen) -> bool {
    let inserts = INSERTS.iter().map(|(builtin, _)| builtin);
    !READS.iter().chain(inserts).any(|name| redefined(cg, name))
}

/// Whether binding `name` would change what the proof's builtins mean.
pub(crate) fn rebinds_builtin(name: &str) -> bool {
    reads_list(name) || inserts(name)
}

/// Whether the list builtins keep their meaning inside `arm`.
pub(crate) fn keeps_builtins(arm: &MatchArm) -> bool {
    let bound = osprey_ast::freevars::pattern_bindings(&arm.pattern);
    !bound.iter().any(|name| rebinds_builtin(name))
}

/// Whether `statement` gives a list builtin's name another meaning after it.
pub(crate) fn rebinds(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Let { name, .. } | Stmt::Function { name, .. } if rebinds_builtin(name))
}

/// Whether part of `expr` may run later, keep what it captures, or read a list
/// builtin's name as something else: it may then mention no version at all.
fn opaque(expr: &Expr) -> bool {
    match expr {
        Expr::Lambda { .. } | Expr::Spawn { .. } | Expr::Handler { .. } | Expr::Select { .. } => {
            true
        }
        Expr::Block { statements, .. } => statements.iter().any(rebinds),
        Expr::Match { arms, .. } => !arms.iter().all(keeps_builtins),
        _ => false,
    }
}

/// The slot holding the last list the loop made, paired with an optional
/// register-promoted scalar write cursor for flat append loops (#619).
#[derive(Clone)]
pub(crate) struct OwnedSlot {
    made: String,
    cursor: Option<write_cursor::WriteCursor>,
}

/// Owned insert slots indexed by the address of the insert's source expression.
/// The loop's body outlives its lowering.
pub(crate) type OwnedInserts = HashMap<usize, OwnedSlot>;

/// Active single-append `fold` loop whose accumulator reads can safely use a
/// chunk cursor invalidated whenever the header pointer changes (#619).
#[derive(Default)]
pub(crate) struct AppendFold {
    pub(crate) acc_operand: Option<String>,
    pub(crate) cursors: Vec<crate::list_cursor::ReadCursor>,
}

pub(crate) fn site(source: &Expr) -> usize {
    std::ptr::from_ref(source).addr()
}

/// The names of one accumulator's versions and the inserts that make them.
struct Versions<'a> {
    cg: &'a Codegen,
    names: BTreeSet<String>,
    sites: Vec<usize>,
    inserts: BTreeSet<&'static str>,
    /// True while no loop-body read, `let` alias, or non-identity exit observes
    /// `list->length`, so the write cursor may defer updating `length` to exit.
    deferred_ok: bool,
    /// The recursive loop's function and the accumulator's parameter index.
    recursion: Option<(&'a str, usize, usize)>,
}

impl Versions<'_> {
    fn mentions(&self, expr: &Expr) -> bool {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(expr, &mut free);
        !free.is_disjoint(&self.names)
    }

    fn is_version(&self, expr: &Expr) -> bool {
        matches!(unwrap_block(expr), Expr::Identifier(name) if self.names.contains(name))
    }

    /// The builtin `function` names, unless the program defines its own.
    fn builtin<'e>(&self, function: &'e Expr) -> Option<&'e str> {
        let name = super::scan::callee_ident(function)?;
        (!redefined(self.cg, name)).then_some(name)
    }

    /// Whether evaluating `expr` leaves every version with no new holder.
    fn only_reads(&mut self, expr: &Expr) -> bool {
        if self.mentions(expr) {
            self.deferred_ok = false;
        }
        if opaque(expr) {
            return !self.mentions(expr);
        }
        if let Expr::Identifier(name) = expr {
            return !self.names.contains(name);
        }
        if let Expr::Call {
            function,
            arguments,
            named_arguments,
        } = expr
        {
            let plain = named_arguments
                .is_empty()
                .then(|| super::scan::callee_ident(function))
                .flatten();
            let builtin = plain.filter(|name| !redefined(self.cg, name));
            return !self.mentions(function)
                && arguments.iter().enumerate().all(|(i, arg)| {
                    (self.is_version(arg)
                        && ((i == 0 && builtin.is_some_and(reads_list))
                            || plain.is_some_and(|c| borrows_arg(self.cg, c, i))))
                        || self.only_reads(arg)
                })
                && named_arguments.iter().all(|na| self.only_reads(&na.value));
        }
        let mut sound = true;
        AstNode::Expression(expr).for_each_child(|child| match child {
            AstNode::Expression(inner) => sound &= self.only_reads(inner),
            AstNode::Statement(statement) => sound &= !self.statement_mentions(statement),
        });
        sound
    }

    fn statement_mentions(&self, statement: &Stmt) -> bool {
        let mut found =
            matches!(statement, Stmt::Assignment { name, .. } if self.names.contains(name));
        AstNode::Statement(statement).for_each_child(|child| match child {
            AstNode::Expression(inner) => found |= self.mentions(inner),
            AstNode::Statement(inner) => found |= self.statement_mentions(inner),
        });
        found
    }

    /// Whether `expr` evaluates to a version: one of the names (only when
    /// `!must_insert`), or an insert into a version. Records the inserts it
    /// holds. Binding a `let` requires `must_insert` so no two in-scope names
    /// can ever alias the same `OspreyList*` (#804).
    fn next_version(&mut self, expr: &Expr, must_insert: bool) -> bool {
        match unwrap_block(expr) {
            Expr::Identifier(name) => !must_insert && self.names.contains(name),
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => {
                let callee = self.builtin(function);
                let Some((_, insert)) = INSERTS.iter().find(|(name, _)| callee == Some(name))
                else {
                    return false;
                };
                let [source, element] = arguments.as_slice() else {
                    return false;
                };
                let made = named_arguments.is_empty()
                    && self.next_version(source, false)
                    && self.only_reads(element);
                self.sites.push(site(source));
                let _ = self.inserts.insert(insert);
                made
            }
            Expr::Match { value, arms } => {
                self.only_reads(value)
                    && self.each_arm(arms, |this, arm| this.next_version(arm, must_insert))
            }
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.in_block(statements, tail, |this, e| {
                this.next_version(e, must_insert)
            }),
            _ => false,
        }
    }

    /// Whether every path of a recursive loop's body through `expr` passes a
    /// version to the next step or ends the loop.
    fn step(&mut self, expr: &Expr) -> bool {
        let Some((name, arity, index)) = self.recursion else {
            return self.next_version(expr, false);
        };
        match unwrap_block(expr) {
            Expr::Match { value, arms } => {
                self.only_reads(value) && self.each_arm(arms, Self::step)
            }
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.in_block(statements, tail, Self::step),
            body => {
                if let Some(arguments) = super::as_self_call(body, name, arity) {
                    arguments.iter().enumerate().all(|(at, argument)| {
                        if at == index {
                            self.next_version(argument, false)
                        } else {
                            self.only_reads(argument)
                        }
                    })
                } else {
                    if !self.is_version(body) {
                        self.deferred_ok = false;
                    }
                    !super::references_name(body, name)
                }
            }
        }
    }

    /// Whether binding `name` again would mislead the proof.
    fn reserves(&self, name: &str) -> bool {
        self.names.contains(name) || rebinds_builtin(name)
    }

    fn each_arm<F>(&mut self, arms: &[MatchArm], mut follow: F) -> bool
    where
        F: FnMut(&mut Self, &Expr) -> bool,
    {
        arms.iter().all(|arm| {
            let bound = osprey_ast::freevars::pattern_bindings(&arm.pattern);
            !bound.iter().any(|name| self.reserves(name)) && follow(self, &arm.body)
        })
    }

    /// A block's `let`s may name the next version; nothing else in it may hold
    /// one, nor bind a version's name again. The names end with the block.
    fn in_block<F>(&mut self, statements: &[Stmt], tail: &Expr, mut follow: F) -> bool
    where
        F: FnMut(&mut Self, &Expr) -> bool,
    {
        let outer = self.names.clone();
        let sound = statements.iter().all(|statement| match statement {
            Stmt::Let {
                name,
                mutable,
                value,
                ..
            } => self.binds(name, *mutable, value),
            Stmt::Function { name, .. } if self.reserves(name) => false,
            other => !self.statement_mentions(other),
        }) && follow(self, tail);
        self.names = outer;
        sound
    }

    fn binds(&mut self, name: &str, mutable: bool, value: &Expr) -> bool {
        if self.reserves(name) {
            return false;
        }
        if self.only_reads(value) {
            return true;
        }
        let made = !mutable && self.next_version(value, true);
        self.deferred_ok = false;
        made && self.names.insert(name.to_owned())
    }
}

/// Own the inserts `accumulator` takes through `body`, when the loop is proved
/// its only holder; the caller has not opened the loop yet. Appends leave a
/// fresh last chunk and prepends a fresh first one, so a loop that does both
/// keeps the checked path.
fn own(
    cg: &mut Codegen,
    accumulator: &str,
    body: &Expr,
    recursion: Option<(&str, usize, usize)>,
) -> (Vec<usize>, bool, Option<write_cursor::WriteCursor>) {
    let mut versions = Versions {
        cg,
        names: BTreeSet::from([accumulator.to_owned()]),
        sites: Vec::new(),
        inserts: BTreeSet::new(),
        deferred_ok: true,
        recursion,
    };
    if !versions.step(body)
        || versions.inserts.is_empty()
        || (versions.inserts.len() > 1 && versions.inserts.contains("prepend"))
    {
        return (Vec::new(), false, None);
    }
    let append_only = versions.inserts.len() == 1 && versions.inserts.contains("append");
    let deferred = append_only && versions.deferred_ok && versions.sites.len() == 1;
    let (sites, cur) = remember(cg, versions.sites, append_only, deferred);
    (sites, append_only, cur)
}

fn remember(
    cg: &mut Codegen,
    sites: Vec<usize>,
    with_cursor: bool,
    deferred: bool,
) -> (Vec<usize>, Option<write_cursor::WriteCursor>) {
    let made = cg.hoist_slot("i8*");
    cg.emit(format!("store i8* null, i8** {made}"));
    let cursor = with_cursor.then(|| write_cursor::WriteCursor::alloc(cg, deferred));
    let flushed = deferred.then(|| cursor.clone()).flatten();
    let entry = OwnedSlot { made, cursor };
    cg.tail
        .owned_inserts
        .extend(sites.iter().map(|at| (*at, entry.clone())));
    (sites, flushed)
}

/// [`own`] for parameter `index` of a self-recursive loop over `body`, whose
/// [`super::TailState`] ends with the loop.
pub(super) fn own_parameter(
    cg: &mut Codegen,
    function: &str,
    parameters: &[Parameter],
    index: usize,
    body: &Expr,
) {
    if let Some(parameter) = parameters.get(index) {
        let recursion = Some((function, parameters.len(), index));
        let (_, _, deferred) = own(cg, &parameter.name, body, recursion);
        if let Some(cur) = deferred {
            cg.tail.deferred_cursors.push(cur);
        }
    }
}

/// Flush any deferred self-TCO write cursors once at the loop's exit join.
pub(crate) fn flush_self_tco_deferred(cg: &mut Codegen) {
    for cur in std::mem::take(&mut cg.tail.deferred_cursors) {
        write_cursor::flush(cg, &cur);
    }
}

/// Emit a fold's loop with `emit`, [`own`]ing its accumulator when `combine` is
/// a lambda that proves it. Its inserts are forgotten with the loop.
pub(crate) fn owning_fold<T>(
    cg: &mut Codegen,
    seed: &Expr,
    combine: &Callback,
    emit: impl FnOnce(&mut Codegen) -> Result<T>,
) -> Result<T> {
    let (sites, append_only, deferred) = match combine {
        Callback::Lambda(parameters, body, ..) => own_fold(cg, seed, parameters, body),
        Callback::Closed(env, parameters, body, ..) => {
            crate::closure::within_env(cg, env, body, |cg| {
                Ok(own_fold(cg, seed, parameters, body))
            })?
        }
        _ => (Vec::new(), false, None),
    };
    let prev_fold = if append_only && sites.len() == 1 {
        cg.tail.append_fold.replace(AppendFold::default())
    } else {
        cg.tail.append_fold.take()
    };
    let emitted = emit(cg);
    if emitted.is_ok()
        && let Some(cur) = &deferred
    {
        write_cursor::flush(cg, cur);
    }
    cg.tail.append_fold = prev_fold;
    for at in sites {
        drop(cg.tail.owned_inserts.remove(&at));
    }
    emitted
}

/// A direct fold insert may also read its input through helper functions
/// whose parameters the view analysis proved cannot escape (#619).
fn borrowing_insert(cg: &Codegen, params: &[Parameter], body: &Expr) -> Option<(usize, bool)> {
    let call = unwrap_block(body);
    let Expr::Call {
        arguments,
        named_arguments,
        ..
    } = call
    else {
        return None;
    };
    let [source @ Expr::Identifier(name), element] = arguments.as_slice() else {
        return None;
    };
    let callee = crate::expr::callee_name(call)?;
    if name != &params.first()?.name
        || !named_arguments.is_empty()
        || !matches!(callee, "listAppend" | "listPrepend")
        || !builtins_stand(cg)
    {
        return None;
    }
    crate::arc::fold_element_borrows(cg, element, name, params)
        .then(|| (site(source), callee == "listAppend"))
}

fn own_fold(
    cg: &mut Codegen,
    seed: &Expr,
    parameters: &[Parameter],
    body: &Expr,
) -> (Vec<usize>, bool, Option<write_cursor::WriteCursor>) {
    let names: BTreeSet<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
    match parameters {
        [accumulator, ..]
            if names.len() == parameters.len() && !names.iter().any(|n| rebinds_builtin(n)) =>
        {
            if let Some(at) = record::source(cg, seed, parameters, body) {
                let (sites, _) = remember(cg, vec![at], false, false);
                return (sites, false, None);
            }
            let (sites, append_only, deferred) = own(cg, &accumulator.name, body, None);
            if sites.is_empty()
                && let Some((at, is_append)) = borrowing_insert(cg, parameters, body)
            {
                let (sites, _) = remember(cg, vec![at], is_append, false);
                return (sites, is_append, None);
            }
            (sites, append_only, deferred)
        }
        _ => (Vec::new(), false, None),
    }
}

pub(crate) use write_cursor::{borrows_arg, owned_made};

/// Call the consuming insert `op` with `operands` (list, word, element kind)
/// for `source`, the list argument as written: in place when its loop owns it.
pub(crate) fn insert(cg: &mut Codegen, op: &str, source: &Expr, operands: &[&str; 3]) -> String {
    let name = format!("osprey_list_{op}_take");
    let Some(entry) = cg.tail.owned_inserts.get(&site(source)).cloned() else {
        return cg.call("i8*", &name, "i8*, i64, i32", operands);
    };
    let [list, word, managed] = *operands;
    if op == "append"
        && managed == "0"
        && let Some(cur) = &entry.cursor
    {
        return write_cursor::append_scalar(cg, list, word, &entry.made, cur);
    }
    cg.call(
        "i8*",
        &format!("{name}_owned"),
        "i8*, i64, i32, i8**",
        &[list, word, managed, &entry.made],
    )
}
