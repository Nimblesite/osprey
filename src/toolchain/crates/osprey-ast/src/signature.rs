//! Effect operations and module signature items.

use crate::EffectOperation;
use crate::Multiplicity;
use crate::OperationMode;
use crate::Stage;
use crate::CONTROL_KEYWORD;
use crate::STATIC_STAGE_KEYWORD;
use rules::{Defect, Mode, Written};

/// Which modifiers an operation may be declared with, written by the build from
/// `modifier_rules.lean` ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]).
mod rules {
    include!(concat!(env!("OUT_DIR"), "/modifier_rules.rs"));
}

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
    /// are a contradiction rather than a narrowing. Multishot is a non-goal: its
    /// two keywords are rejected in every flavor, and bare `control` means
    /// `once`. Which defect it is comes from `modifier_rules.lean`; here it gets
    /// its words. Implements [MULTI-DECL], [MULTI-DEFERRED], [MULTI-AXIS-STATIC].
    #[must_use]
    pub fn modifier_error(&self, effect: &str, stage: Stage) -> Option<String> {
        let name = &self.name;
        Some(match self.modifier_defect(stage)? {
            Defect::Many => format!(
                "Operation `{effect}.{name}` is declared `many`, but multishot continuations are not supported. Declare it `{CONTROL_KEYWORD}` instead."
            ),
            Defect::Replayable => format!(
                "Operation `{effect}.{name}` is marked `replayable`, but replay applies only to multishot continuations, which are not supported. Remove `replayable`."
            ),
            Defect::StaticControl => format!(
                "`{CONTROL_KEYWORD}` on operation `{effect}.{name}` of a `{STATIC_STAGE_KEYWORD} effect`; a static interpretation answers at compile time and has no continuation to give away, so neither `{CONTROL_KEYWORD}` nor a multiplicity applies"
            ),
            Defect::ValueTimes => format!(
                "`{}` on value operation `{name}`; multiplicity counts resumptions, so it is legal only on a `{CONTROL_KEYWORD}` operation",
                self.multiplicity().as_str()
            ),
        })
    }

    /// The first rule this declaration breaks, asked of the proven definition.
    fn modifier_defect(&self, stage: Stage) -> Option<Defect> {
        let mode = match self.mode {
            OperationMode::Value => Mode::Value,
            OperationMode::Control => Mode::Control,
        };
        let written = match self.declared_multiplicity {
            None => Written::Nothing,
            Some(Multiplicity::Abort) => Written::Abort,
            Some(Multiplicity::Once) => Written::Once,
            Some(Multiplicity::Many) => Written::Many,
        };
        rules::modifier_defect(&mode, &written, self.replayable, stage.is_compile_time())
    }
}
