//! What the names a Dart pattern binds may hold
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_members::Member;
use super::alias_scan::{Point, Scan};
use super::alias_summaries::Given;
use super::alias_things::{Objs, Part};
use super::alias_types::{plain, Value};
use super::ast::{DartExpr, DartPattern};
use std::collections::BTreeMap;

/// How deep the types of a field are read.
const STEPS: u8 = 4;

type Bound = BTreeMap<String, Objs>;

impl Scan<'_> {
    /// The names `pattern` binds, and what each may hold when `scrutinee`
    /// answered `held`.
    pub(super) fn bound_by(
        &mut self,
        pattern: &DartPattern,
        held: &Objs,
        scrutinee: &DartExpr,
        at: &mut Point,
    ) -> Vec<(String, Objs)> {
        let mut bound = Bound::new();
        self.bind(pattern, held, scrutinee, at, &mut bound);
        bound.into_iter().collect()
    }

    fn bind(
        &mut self,
        pattern: &DartPattern,
        held: &Objs,
        scrutinee: &DartExpr,
        at: &mut Point,
        bound: &mut Bound,
    ) {
        match pattern {
            DartPattern::Binding(name) => bound.entry(name.clone()).or_default().extend(held),
            DartPattern::TypedBinding { name, ty, .. } => {
                let objs = bound.entry(name.clone()).or_default();
                if self.value_of_type(Some(ty)) != Value::Plain {
                    objs.extend(held);
                }
            }
            DartPattern::Record(inner) => {
                let items = self.items(held, at);
                for pattern in inner {
                    self.bind(pattern, &items, scrutinee, at, bound);
                }
            }
            DartPattern::Or(either) => {
                for pattern in either {
                    self.bind(pattern, held, scrutinee, at, bound);
                }
            }
            DartPattern::Variant { name, fields } => {
                for (field, binder) in fields {
                    let objs = self.matched(name, field, held, scrutinee, at);
                    bound.entry(binder.clone()).or_default().extend(objs);
                }
            }
            DartPattern::Wildcard
            | DartPattern::Literal(_)
            | DartPattern::Qualified(..)
            | DartPattern::Unlowered { .. } => {}
        }
    }

    /// What the member `field` of `held`, an object of `class`, holds.
    fn matched(
        &mut self,
        class: &str,
        field: &str,
        held: &Objs,
        scrutinee: &DartExpr,
        at: &mut Point,
    ) -> Objs {
        let ty = self.declared_member(&plain(class), field, STEPS);
        if self.value_of_type(ty.as_ref()) == Value::Plain {
            return Objs::new();
        }
        if let Some(Member::Getter) = self.member(class, field) {
            let run = self.project.members(Some(class), field);
            let given = Given::to(held.clone(), Vec::new());
            return self.run_any(&run, &given, scrutinee, true, at);
        }
        let part = Part::field(field);
        at.heap.read(&mut self.things, held, &part)
    }
}
