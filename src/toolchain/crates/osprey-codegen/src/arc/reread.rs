//! Arguments an inlined body reads more than once [GC-ARC-PERCEUS]
//! (docs/specs/compiler/0018-MemoryManagement.md).
//!
//! `after(make(1), next => read(shared(next)) + read(next))` lowers `after` and
//! its lambda into the caller, so `next` is another name for a value the
//! caller's statement made. That value has no name in the ledger, which reads
//! as "nothing uses it again": the first call to take ownership took it, and
//! the later read followed a freed record. While such a body is lowered the
//! ledger entry carries the parameter's name, so a taker counts a reference of
//! its own and the statement keeps the one it made.
use super::reads::Reads;
use super::Codegen;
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
    if made.is_empty() || !Reads::of(body, Some(cg)).shares(parameter) {
        return Reread::default();
    }
    let mut held = Reread::default();
    for entry in cg.arc.frames.iter_mut().flatten() {
        if entry.name.is_none() && !entry.lent && made.contains(&entry.operand) {
            entry.name = Some(parameter.to_owned());
            held.0.push(entry.slot.clone());
        }
    }
    held
}

/// The body is lowered: what it held belongs to the statement alone again.
pub(crate) fn let_go(cg: &mut Codegen, held: &Reread) {
    for entry in cg.arc.frames.iter_mut().flatten() {
        if held.0.contains(&entry.slot) {
            entry.name = None;
        }
    }
}
