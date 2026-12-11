//! Effect operations and module signature items.

use crate::EffectOperation;
use crate::Multiplicity;
use crate::Stage;
use crate::CONTROL_KEYWORD;
use crate::STATIC_STAGE_KEYWORD;
impl EffectOperation {
    /// How many times a handler may answer this operation's request: the
    /// keyword when one was written, otherwise [`Multiplicity::Once`] — which
    /// is what the runtime already enforces, so no existing program changes
    /// meaning. Implements [MULTI-COMPAT].
    #[must_use]
    pub fn multiplicity(&self) -> Multiplicity {
        self.declared_multiplicity.unwrap_or_default()
    }

    /// The defect in this operation's written modifiers under `stage`, if any.
    ///
    /// Multiplicity counts resumptions of a captured continuation, so it says
    /// nothing about a value operation — whose normal return supplies the one
    /// answer. And a static interpretation computes its answer at compile time,
    /// where there is no continuation to hand over, so `control` and `static`
    /// are a contradiction rather than a narrowing.
    /// Implements [MULTI-DECL], [MULTI-AXIS-STATIC].
    #[must_use]
    pub fn modifier_error(&self, effect: &str, stage: Stage) -> Option<String> {
        let name = &self.name;
        // Multishot is a non-goal: its two keywords are rejected in every
        // flavor, and bare `control` means `once`. Implements [MULTI-DEFERRED].
        if self.declared_multiplicity == Some(Multiplicity::Many) {
            return Some(format!(
                "Operation `{effect}.{name}` is declared `many`, but multishot continuations are not supported. Declare it `{CONTROL_KEYWORD}` instead."
            ));
        }
        if self.replayable {
            return Some(format!(
                "Operation `{effect}.{name}` is marked `replayable`, but replay applies only to multishot continuations, which are not supported. Remove `replayable`."
            ));
        }
        if self.mode.is_control() && stage.is_compile_time() {
            return Some(format!(
                "`{CONTROL_KEYWORD}` on operation `{effect}.{name}` of a `{STATIC_STAGE_KEYWORD} effect`; a static interpretation answers at compile time and has no continuation to give away, so neither `{CONTROL_KEYWORD}` nor a multiplicity applies"
            ));
        }
        let declared = self
            .declared_multiplicity
            .filter(|_| !self.mode.is_control())?;
        Some(format!(
            "`{}` on value operation `{name}`; multiplicity counts resumptions, so it is legal only on a `{CONTROL_KEYWORD}` operation",
            declared.as_str()
        ))
    }
}
