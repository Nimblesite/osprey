//! The order a text asks its values for theirs in ([FLAVOR-DART-TEXT-ORDER]).
//! Osprey works out every value first, as the library of Dart's VM does. Dart's
//! specification asks each value before the next one is worked out, so what a
//! `toString` changes must not be what a later value reads.
use super::alias_frames::Frame;
use super::alias_lazy::Spelled;
use super::alias_members::Member;
use super::alias_scan::{Point, Scan};
use super::alias_things::Objs;
use super::alias_types::Value;
use super::alias_walks::Walk;
use super::ast::{DartExpr, DartInterpPart, DartType};
use super::implied_calls::TEXT;
use super::lower::Lowerer;
use super::operator_calls::OperatorCalls;
use osprey_ast::{Expr, Position};
use std::collections::{BTreeMap, BTreeSet};

/// Texts that may have to be refused, as they are spelled: the number of the
/// value that decides, where that is told, and why.
pub(super) type Unsure = BTreeMap<String, BTreeSet<(usize, u32, u32, String)>>;

/// The text `parts` with the places in it, which tells it from any other.
fn spelled(parts: &[DartInterpPart]) -> String {
    format!("{parts:?}")
}

/// The values in the text `parts`.
fn values_shown(parts: &[DartInterpPart]) -> Vec<&DartExpr> {
    let shown = parts.iter().filter_map(|part| match part {
        DartInterpPart::Expr(shown) => Some(shown),
        DartInterpPart::Text(_) => None,
    });
    shown.collect()
}

/// What the later values of the text `parts` use, which runs behind what the
/// first `toString` does.
pub(super) fn read_behind(operators: &OperatorCalls, parts: &[DartInterpPart]) -> BTreeSet<String> {
    if !operators.texts_act {
        return BTreeSet::new();
    }
    let later: Vec<_> = values_shown(parts).into_iter().skip(1).collect();
    Spelled::in_code(operators, &[], &later).all().collect()
}

/// Types that say nothing of a value.
const ANY: [&str; 2] = ["Object", "dynamic"];

impl<'p> Scan<'p> {
    /// Asks each value of a text for its own.
    pub(super) fn interpolated(&mut self, parts: &'p [DartInterpPart], at: &mut Point) -> Objs {
        let shown = values_shown(parts);
        let held = self.operands(&shown, at);
        for ((ran, value), objs) in (1..).zip(&shown).zip(held) {
            let later = shown.get(ran..).unwrap_or(&[]);
            self.shown_before(value, objs, later, at);
            self.refuse_text(parts, ran);
        }
        Objs::new()
    }

    /// Asks `value`, which stands for `objs`, for its text, ahead of the `later` ones.
    fn shown_before(
        &mut self,
        value: &DartExpr,
        objs: Objs,
        later: &[&'p DartExpr],
        at: &mut Point,
    ) {
        let asks = [self.asks(value, objs)];
        if later.is_empty() || !self.operators().texts_act {
            return self.asked(value, &[TEXT], &asks, at);
        }
        let read = self.read_by_values(later, at);
        let walk = Walk::of_text(self.frames.len(), read);
        self.loops.walks.push(walk);
        self.frames.push(Frame::Next(Vec::new()));
        self.asked(value, &[TEXT], &asks, at);
        self.turn_ends(at);
        let _done = (self.frames.pop(), self.loops.walks.pop());
    }

    /// Refuses the text `parts` for what was told of its value number `ran`. The
    /// lowering knows some types that are not known here.
    fn refuse_text(&mut self, parts: &[DartInterpPart], ran: usize) {
        let told = std::mem::take(&mut self.loops.told);
        let shown = values_shown(parts);
        let value = ran.checked_sub(1).and_then(|at| shown.get(at));
        let is_sure = value.is_some_and(|value| self.is_type_known(value));
        for (message, pos) in told {
            if is_sure {
                self.refuse_call(message, pos);
            } else if let Some(refused) = self.refusals() {
                let texts = refused.texts.entry(spelled(parts)).or_default();
                let _new = texts.insert((ran, pos.line, pos.column, message));
            }
        }
    }

    /// What working out `values` reads. One that only names a collection or an
    /// object reads which one that is, and its text shows what is in it by then.
    fn read_by_values(&mut self, values: &[&'p DartExpr], at: &Point) -> Objs {
        let mut read = Objs::new();
        for value in values {
            if !self.names_one_thing(value) {
                read.extend(self.read_in(Spelled::in_code(self.operators(), &[], &[value]), at));
            }
        }
        read
    }

    /// Whether `value` only names a collection or an object, always the same one.
    fn names_one_thing(&self, value: &DartExpr) -> bool {
        let (name, is_there) = match value {
            DartExpr::Ident(name) => (name, true),
            DartExpr::Field { target, field } => (field, self.has_field(target, field)),
            _ => return false,
        };
        is_there && self.value_of(value) != Value::Plain && !self.rebound.contains(name)
    }

    /// Whether `target` only names an object, and `field` is a field of that.
    fn has_field(&self, target: &DartExpr, field: &str) -> bool {
        let Value::Object(class) = self.value_of(target) else {
            return false;
        };
        let is_field = matches!(self.member(&class, field), Some(Member::Field(..)));
        is_field && self.names_one_thing(target)
    }
}

impl Lowerer<'_> {
    /// Refuses `expr`, a text, if a value that the scan had no type for may have
    /// a `toString` of the program's own. One of no known type has none that runs:
    /// showing it fails ([FLAVOR-DART-SHOW]).
    pub(super) fn refuse_text_order(&mut self, expr: &DartExpr) -> Option<Expr> {
        let DartExpr::Interpolated(parts) = expr else {
            return None;
        };
        if self.unseen.texts.is_empty() {
            return None;
        }
        let told = self.unseen.texts.get(&spelled(parts))?.clone();
        let shown = values_shown(parts);
        let mut told = told.into_iter();
        let (_, line, column, message) = told.find(|(ran, ..)| {
            let value = ran.checked_sub(1).and_then(|at| shown.get(at));
            value.is_some_and(|value| self.may_run_text(value))
        })?;
        Some(self.refuse(&message, Position { line, column }))
    }

    fn may_run_text(&self, value: &DartExpr) -> bool {
        let ty = self.expression_type_hint(value);
        self.caught_payload(value).is_some() || ty.is_some_and(|ty| self.may_ask(&ty))
    }

    /// Whether showing a value of type `ty`, or what is in one, may run code of
    /// the program. An object of a type that is no class, such as a type
    /// parameter, has no text ([FLAVOR-DART-SHOW]).
    fn may_ask(&self, ty: &DartType) -> bool {
        let DartType::Named { name, args, .. } = ty.non_nullable() else {
            return false;
        };
        ANY.contains(&name.as_str())
            || self.has_own_text(name)
            || args.iter().any(|item| self.may_ask(item))
    }

    /// Whether `name` is a class, or an enum that declares a `toString`.
    fn has_own_text(&self, name: &str) -> bool {
        self.project.is_some_and(|index| {
            let methods = index.enum_methods.get(name);
            index.classes.contains_key(name)
                || methods.is_some_and(|methods| methods.contains(TEXT))
        })
    }
}
