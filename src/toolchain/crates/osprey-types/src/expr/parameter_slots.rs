//! The slots of a call or a construction that a type parameter stands for.
//! Implements [TYPE-GENERICS-NO-WRAP].
use crate::check::Checker;
use crate::error::TypeError;
use crate::ty::names;
use crate::ty::Type;

impl Checker {
    /// `function` as the call finds it, before any argument decides a type
    /// parameter: every variable left in it is a slot the arguments fill.
    pub(super) fn open_slots(&self, function: &Type) -> Type {
        self.ctx.apply(function)
    }

    /// Refuse a bare value where a type parameter turned out to be a `Result`.
    ///
    /// A bare `T` becomes a `Success` only in a slot written as a `Result`,
    /// where code generation knows to build the block. A slot written `T` holds
    /// whatever it is given, so `listAppend([half(1)], 5)` stored the number 5
    /// and then read it as the address of a `Result`
    /// [TYPE-GENERICS-NO-WRAP].
    pub(super) fn refuse_wrapped(&mut self, builtin: Option<&str>, slots: &Type, args: &[Type]) {
        // `expect` compares a bare value as its `Success` [ERR-RESULT-FORMAT].
        if builtin == Some("expect") {
            return;
        }
        let Type::Fun { params, .. } = slots else {
            return;
        };
        for (slot, arg) in params.iter().zip(args) {
            // A built-in adapts what a callback answers to the type it keeps.
            let callback = matches!(self.ctx.expose(slot), Type::Fun { .. });
            if builtin.is_none() || !callback {
                self.refuse_wrapped_slot(slot, arg);
            }
        }
    }

    /// [`Self::refuse_wrapped`] for one slot, and for what a function in it answers.
    ///
    /// A number that no other use has sized yet is a bare value too, as in
    /// `listAppend([some(5)], 5)` with a generic `some`.
    pub(super) fn refuse_wrapped_slot(&mut self, slot: &Type, value: &Type) {
        let held = self.ctx.expose(value);
        match (slot, &held) {
            (Type::Var(_), Type::Var(_)) if self.ctx.is_undecided(&held) => {}
            (Type::Var(_), _) if held.is_named(names::RESULT) || held.is_named(names::NEVER) => {}
            (Type::Var(_), _) => {
                let wanted = self.ctx.expose(slot);
                if wanted.is_named(names::RESULT) {
                    let (wanted, held) = (self.ctx.displayed(&wanted), self.ctx.displayed(&held));
                    self.errors.push(
                        TypeError::new(format!(
                            "This needs a `{wanted}`, but it is given a bare `{held}`. Wrap the value: `Success {{ value: ... }}`."
                        ))
                        .with_pos(self.expr_position),
                    );
                }
            }
            (Type::Fun { ret: slot, .. }, Type::Fun { ret: held, .. }) => {
                self.refuse_wrapped_slot(slot, held);
            }
            _ => {}
        }
    }
}
