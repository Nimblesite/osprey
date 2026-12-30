//! Where an expression stands in the function being lowered.

use crate::builder::Codegen;

/// Where an expression stands in what is being lowered.
#[derive(Clone, Copy, Default)]
pub(crate) struct TailPosition {
    /// The function returns its value, so a call here may be a jump.
    pub(crate) own: bool,
    /// Nothing is left to do after it. If the function was itself called so by a
    /// timed worker, its value is committed before a `finally` [ERR-DEADLINE].
    pub(crate) last: bool,
}

impl TailPosition {
    /// The position of the body of the function being lowered.
    pub(crate) fn body(cg: &Codegen) -> Self {
        TailPosition {
            own: true,
            last: cg.abort.answers.is_some(),
        }
    }

    /// The same place in time, where the function still has work of its own.
    pub(crate) const fn inside(self) -> Self {
        TailPosition {
            own: false,
            last: self.last,
        }
    }
}

impl Codegen {
    /// The builder, about to lower what stands at `position`.
    pub(crate) fn placed(&mut self, position: TailPosition) -> &mut Self {
        self.tail.position = position;
        self
    }
}
