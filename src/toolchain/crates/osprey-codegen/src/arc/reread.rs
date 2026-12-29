//! Values that a body names and reads more than once [GC-ARC-PERCEUS]
//! (docs/specs/compiler/0018-MemoryManagement.md).
//!
//! `after(make(1), next => read(shared(next)) + read(next))` lowers `after` and
//! its lambda into the caller, so `next` is another name for a value the
//! caller's statement made. That value has no name in the ledger, which reads
//! as "nothing uses it again": the first call to take ownership took it, and
//! the later read followed a freed record. While such a body is lowered the
//! ledger entry carries the parameter's name, so a taker counts a reference of
//! its own and the statement keeps the one it made.
//!
//! What a `match` arm binds is the same case ([`holding`]): the arm makes the list
//! that `...rest` names, so in `walk(rest, count(rest))` the call to `count` took it
//! and `walk` followed a freed list (#967).
//!
//! A held entry has a name and, on purpose, no `binding_scope`. Everything that
//! gives a named owner away or drops it early (a move at the last use, the drain
//! after a statement, the hand-over of a parameter) asks for the scope that
//! bound it, so a held entry is freed only by the frame of the statement that
//! made it. Giving it a scope would let the first read take it again.
use super::reads::Reads;
use super::{Codegen, Entry};
use crate::llty::Value;
use osprey_ast::Expr;

/// The ledger slots given a parameter's name, for [`let_go`] to put back.
#[derive(Default)]
pub(crate) struct Reread(Vec<String>);

impl Reread {
    /// Both of these are held.
    pub(crate) fn and(mut self, other: Reread) -> Reread {
        self.0.extend(other.0);
        self
    }
}

/// `body` is about to be lowered with `parameter` standing for `values`: the
/// argument itself, or what an inline lambda argument captured. When a path
/// through `body` reads `parameter` more than once, no single read may take a
/// value the caller's statement made.
pub(crate) fn hold_argument<'v>(
    cg: &mut Codegen,
    body: &Expr,
    parameter: &str,
    values: impl IntoIterator<Item = &'v Value>,
) -> Reread {
    let made: Vec<String> = values
        .into_iter()
        .filter(|value| super::managed(cg, value))
        .map(|value| super::aliases::root(cg, &value.operand).to_owned())
        .collect();
    let holds =
        |entry: &Entry| entry.name.is_none() && !entry.lent && made.contains(&entry.operand);
    if !cg.arc.frames.iter().flatten().any(holds) || !Reads::of(body, Some(cg)).shares(parameter) {
        return Reread::default();
    }
    let mut held = Reread::default();
    for entry in cg.arc.frames.iter_mut().flatten() {
        if holds(entry) {
            entry.binding_scope = None;
            entry.name = Some(parameter.to_owned());
            held.0.push(entry.slot.clone());
        }
    }
    held
}

/// Lower `body`, whose `names` were just bound, with each value among them that it
/// reads more than once held.
pub(crate) fn holding<T>(
    cg: &mut Codegen,
    body: &Expr,
    names: &[String],
    lower: impl FnOnce(&mut Codegen) -> T,
) -> T {
    let mut held = Reread::default();
    for name in names {
        if let Some(value) = cg.lookup(name) {
            held = held.and(hold_argument(cg, body, name, [&value]));
        }
    }
    let lowered = lower(cg);
    let_go(cg, &held);
    lowered
}

/// The body is lowered: what it held belongs to the statement alone again.
pub(crate) fn let_go(cg: &mut Codegen, held: &Reread) {
    for entry in cg.arc.frames.iter_mut().flatten() {
        if held.0.contains(&entry.slot) {
            entry.name = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arc::{constructors, last_use, own, params};
    use crate::llty::LType;
    use osprey_ast::Stmt;

    /// The value of the one `let` in `source`.
    fn body_of(source: &str) -> Expr {
        let parsed = osprey_syntax::parse_program(source);
        let mut values = parsed.program.statements.into_iter();
        values
            .find_map(|stmt| match stmt {
                Stmt::Let { value, .. } => Some(value),
                _ => None,
            })
            .unwrap_or(Expr::Bool(false))
    }

    fn entries(cg: &Codegen) -> usize {
        cg.arc.frames.iter().flatten().count()
    }

    /// A fresh value held as `next` for the `let` body in `source`.
    fn held_as_next(source: &str) -> (Codegen, Value, Reread) {
        let mut cg = Codegen::new();
        cg.begin_function("held", None);
        let made = Value::new("%made", LType::Ptr);
        own(&mut cg, &made);
        let held = hold_argument(&mut cg, &body_of(source), "next", [&made]);
        (cg, made, held)
    }

    /// Ask each way of giving a named owner away to take a held value, then
    /// let it go.
    #[test]
    fn a_held_entry_is_never_moved_dropped_or_handed_over() {
        let (mut cg, made, held) = held_as_next("let r = f(next, next)\n");
        assert_eq!(held.0.len(), 1, "a body with two reads holds its argument");

        assert!(!constructors::consume_into_store(&mut cg, &made.operand));
        assert!(!params::take_parameter_entry(&mut cg, "next"));
        last_use::release_dead(&mut cg, &std::collections::BTreeSet::new());
        assert_eq!(entries(&cg), 1, "the statement still owns its value");

        let_go(&mut cg, &held);
        assert!(constructors::consume_into_store(&mut cg, &made.operand));
        assert_eq!(entries(&cg), 0, "let go, it may be given away");
    }

    #[test]
    fn a_body_with_one_read_holds_nothing() {
        let (mut cg, made, held) = held_as_next("let r = f(next)\n");
        assert_eq!(held.0.len(), 0, "one read may take the value");
        assert!(constructors::consume_into_store(&mut cg, &made.operand));
    }
}
