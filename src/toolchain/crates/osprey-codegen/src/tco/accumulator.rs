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

use super::unwrap_block;
use crate::builder::Codegen;
use crate::error::Result;
use crate::iter::Callback;
use osprey_ast::{AstNode, Expr, MatchArm, Parameter, Stmt};
use std::collections::{BTreeSet, HashMap};

/// Builtins that read a list, keep no part of its spine and take no owner.
const READS: [&str; 4] = ["listGet", "length", "listLength", "isEmpty"];

/// The builtins that make a list's next version, and their runtime operation.
const INSERTS: [(&str, &str); 2] = [("listAppend", "append"), ("listPrepend", "prepend")];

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

/// The slot that holds the last list the loop made, by the address of the
/// insert's source expression. The loop's body outlives its lowering.
pub(crate) type OwnedInserts = HashMap<usize, String>;

fn site(source: &Expr) -> usize {
    std::ptr::from_ref(source).addr()
}

/// The names of one accumulator's versions and the inserts that make them.
struct Versions<'a> {
    cg: &'a Codegen,
    names: BTreeSet<String>,
    sites: Vec<usize>,
    inserts: BTreeSet<&'static str>,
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
    fn only_reads(&self, expr: &Expr) -> bool {
        let reader = match expr {
            Expr::Lambda { .. } | Expr::Spawn { .. } => return !self.mentions(expr),
            Expr::Identifier(name) => return !self.names.contains(name),
            Expr::Call {
                function,
                arguments,
                ..
            } => {
                self.builtin(function).is_some_and(reads_list)
                    && arguments.first().is_some_and(|list| self.is_version(list))
            }
            _ => false,
        };
        let mut sound = true;
        let mut first = reader;
        AstNode::Expression(expr).for_each_child(|child| match child {
            AstNode::Expression(inner) if first && self.is_version(inner) => first = false,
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

    /// Whether `expr` evaluates to a version: one of the names, or an insert
    /// into a version. Records the inserts it holds.
    fn next_version(&mut self, expr: &Expr) -> bool {
        match unwrap_block(expr) {
            Expr::Identifier(name) => self.names.contains(name),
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
                    && self.next_version(source)
                    && self.only_reads(element);
                self.sites.push(site(source));
                let _ = self.inserts.insert(insert);
                made
            }
            Expr::Match { value, arms } => {
                self.only_reads(value) && self.each_arm(arms, Self::next_version)
            }
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.in_block(statements, tail, Self::next_version),
            _ => false,
        }
    }

    /// Whether every path of a recursive loop's body through `expr` passes a
    /// version to the next step or ends the loop.
    fn step(&mut self, expr: &Expr) -> bool {
        let Some((name, arity, index)) = self.recursion else {
            return self.next_version(expr);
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
            body => match super::as_self_call(body, name, arity) {
                Some(arguments) => arguments.iter().enumerate().all(|(at, argument)| {
                    if at == index {
                        self.next_version(argument)
                    } else {
                        self.only_reads(argument)
                    }
                }),
                None => !super::references_name(body, name),
            },
        }
    }

    /// Whether binding `name` again would mislead the proof.
    fn reserves(&self, name: &str) -> bool {
        self.names.contains(name) || rebinds_builtin(name)
    }

    fn each_arm(&mut self, arms: &[MatchArm], follow: fn(&mut Self, &Expr) -> bool) -> bool {
        arms.iter().all(|arm| {
            let bound = osprey_ast::freevars::pattern_bindings(&arm.pattern);
            !bound.iter().any(|name| self.reserves(name)) && follow(self, &arm.body)
        })
    }

    /// A block's `let`s may name the next version; nothing else in it may hold
    /// one, nor bind a version's name again. The names end with the block.
    fn in_block(
        &mut self,
        statements: &[Stmt],
        tail: &Expr,
        follow: fn(&mut Self, &Expr) -> bool,
    ) -> bool {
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
        let made = !mutable && self.next_version(value);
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
) -> Vec<usize> {
    let mut versions = Versions {
        cg,
        names: BTreeSet::from([accumulator.to_owned()]),
        sites: Vec::new(),
        inserts: BTreeSet::new(),
        recursion,
    };
    if !versions.step(body) || versions.inserts.len() != 1 {
        return Vec::new();
    }
    let sites = versions.sites;
    let slot = cg.hoist_slot("i8*");
    cg.emit(format!("store i8* {NOTHING_MADE}, i8** {slot}"));
    cg.tail
        .owned_inserts
        .extend(sites.iter().map(|at| (*at, slot.clone())));
    sites
}

/// No list has this address, not even the null one.
const NOTHING_MADE: &str = "inttoptr (i64 1 to i8*)";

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
        drop(own(cg, &parameter.name, body, recursion));
    }
}

/// Emit a fold's loop with `emit`, [`own`]ing its accumulator when `combine` is
/// a lambda that proves it. Its inserts are forgotten with the loop.
pub(crate) fn owning_fold<T>(
    cg: &mut Codegen,
    combine: &Callback,
    emit: impl FnOnce(&mut Codegen) -> Result<T>,
) -> Result<T> {
    let sites = match combine {
        Callback::Lambda(parameters, body, ..) => own_fold(cg, parameters, body),
        Callback::Closed(env, parameters, body, ..) => {
            crate::closure::within_env(cg, env, body, |cg| Ok(own_fold(cg, parameters, body)))?
        }
        _ => Vec::new(),
    };
    let emitted = emit(cg);
    for at in sites {
        drop(cg.tail.owned_inserts.remove(&at));
    }
    emitted
}

fn own_fold(cg: &mut Codegen, parameters: &[Parameter], body: &Expr) -> Vec<usize> {
    let names: BTreeSet<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
    match parameters {
        [accumulator, ..]
            if names.len() == parameters.len() && !names.iter().any(|n| rebinds_builtin(n)) =>
        {
            own(cg, &accumulator.name, body, None)
        }
        _ => Vec::new(),
    }
}

/// The helper for `op` (`append` or `prepend`) on a list its loop may have
/// made, emitted into the module once. It keeps the runtime entry's name as a
/// prefix: the loop's own list is written here, any other goes there.
fn helper(cg: &mut Codegen, op: &str) -> String {
    let name = format!("osprey_list_{op}_take");
    let owned = format!("{name}.owned");
    cg.add_extern(format!("declare i8* @{name}(i8*, i64, i32)"));
    if !cg.abort_mod.take_owned_insert(op == "append") {
        return owned;
    }
    let fast = if op == "append" {
        APPEND_IN_PLACE
    } else {
        cg.add_extern("declare i8* @osprey_list_prepend_owned(i8*, i64, i32)");
        PREPEND_IN_PLACE
    };
    cg.add_global(format!(
        "define internal i8* @{owned}(i8* %l, i64 %v, i32 %managed, i8** %made) alwaysinline #0 {{\n\
         entry:\n  %last = load i8*, i8** %made\n  %mine = icmp eq i8* %l, %last\n  \
         br i1 %mine, label %own, label %other\n{fast}\
         other:\n  %grown = call i8* @{name}(i8* %l, i64 %v, i32 %managed)\n  \
         store i8* %grown, i8** %made\n  ret i8* %grown\n}}"
    ));
    owned
}

/// Write the slot after the last element of `struct OspreyList`
/// (`list_runtime.c` asserts this layout), while its last chunk has room.
const APPEND_IN_PLACE: &str = "\
own:
  %h = bitcast i8* %l to { i64, i32, i32, i8*, i64*, i8*, i64, i32 }*
  %count_at = getelementptr inbounds { i64, i32, i32, i8*, i64*, i8*, i64, i32 }, { i64, i32, i32, i8*, i64*, i8*, i64, i32 }* %h, i32 0, i32 2
  %count = load i32, i32* %count_at
  %room = icmp ult i32 %count, 32
  %kind_at = getelementptr inbounds { i64, i32, i32, i8*, i64*, i8*, i64, i32 }, { i64, i32, i32, i8*, i64*, i8*, i64, i32 }* %h, i32 0, i32 7
  %kind = load i32, i32* %kind_at
  %same = icmp eq i32 %kind, %managed
  %fits = and i1 %room, %same
  br i1 %fits, label %fill, label %other
fill:
  %tail_at = getelementptr inbounds { i64, i32, i32, i8*, i64*, i8*, i64, i32 }, { i64, i32, i32, i8*, i64*, i8*, i64, i32 }* %h, i32 0, i32 4
  %tail = load i64*, i64** %tail_at
  %at = zext i32 %count to i64
  %slot = getelementptr inbounds i64, i64* %tail, i64 %at
  store i64 %v, i64* %slot
  %counted = add nuw nsw i32 %count, 1
  store i32 %counted, i32* %count_at
  %length_at = getelementptr inbounds { i64, i32, i32, i8*, i64*, i8*, i64, i32 }, { i64, i32, i32, i8*, i64*, i8*, i64, i32 }* %h, i32 0, i32 0
  %length = load i64, i64* %length_at
  %longer = add nuw nsw i64 %length, 1
  store i64 %longer, i64* %length_at
  ret i8* %l
";

const PREPEND_IN_PLACE: &str = "\
own:
  %kept = call i8* @osprey_list_prepend_owned(i8* %l, i64 %v, i32 %managed)
  store i8* %kept, i8** %made
  ret i8* %kept
";

/// Call the consuming insert `op` with `operands` (list, word, element kind)
/// for `source`, the list argument as written: in place when its loop owns it.
pub(crate) fn insert(cg: &mut Codegen, op: &str, source: &Expr, operands: &[&str; 3]) -> String {
    let Some(made) = cg.tail.owned_inserts.get(&site(source)).cloned() else {
        let name = format!("osprey_list_{op}_take");
        return cg.call("i8*", &name, "i8*, i64, i32", operands);
    };
    let helper = helper(cg, op);
    let [list, word, managed] = operands;
    cg.emit_reg(format!(
        "call i8* @{helper}(i8* {list}, i64 {word}, i32 {managed}, i8** {made})"
    ))
}
