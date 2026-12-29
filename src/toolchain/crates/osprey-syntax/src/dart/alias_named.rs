//! Functions with a name that a loop of Dart's library calls, as in
//! `xs.forEach(add)` ([FLAVOR-DART-CHANGED-WHILE-LOOPING]).
use super::alias_calls::Calls;
use super::alias_functions::spelled;
use super::alias_imports::{Given, Import};
use super::alias_operands::Receiver;
use super::alias_resizes::is_loop;
use super::alias_scan::{Point, Scan, Summary};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{Act, By};
use super::ast::{DartArg, DartExpr};
use std::rc::Rc;

impl<'p> Scan<'p> {
    /// The arguments of the method `name` of a library's `receiver`, and what the
    /// functions among them do that have a name.
    pub(super) fn given_to_library(
        &mut self,
        receiver: Receiver<'_>,
        (name, args): (&str, &'p [DartArg]),
        library: Option<Calls<'_>>,
        at: &mut Point,
    ) -> Given {
        let of = receiver.place.objs.clone();
        let given = self.given_to(Some(receiver), of, args, library, at);
        if is_loop(name) {
            // A literal was scanned as a part of the loop, and what has a label runs after it.
            let runs =
                |arg: &DartArg| arg.name.is_none() && !matches!(arg.value, DartExpr::Lambda { .. });
            let named = args.iter().zip(&given.args).filter(|(arg, _)| runs(arg));
            for (arg, (_, functions)) in named {
                self.named_run(spelled(&arg.value), functions, at);
            }
        }
        given
    }

    /// Notes what `functions`, spelled `name`, add to or remove from when the last loop calls them.
    fn named_run(&mut self, name: &str, functions: &Objs, at: &mut Point) {
        let by = By::Call {
            function: name,
            sure: true,
            cache: None,
        };
        let act = Act { by, pos: self.near };
        for function in functions {
            let Thing::Made(made) = self.things.get(*function) else {
                continue;
            };
            let site = made.site;
            let mut resized = self.literal_resizes(site, at);
            resized.extend(self.torn_resizes(*function, site, at));
            self.resized(&resized, act, at);
        }
    }

    /// What gets another length when the loop calls the literal at `site`, if one is there.
    fn literal_resizes(&mut self, site: usize, at: &Point) -> Objs {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return Objs::new();
        };
        let nothing = Given::default();
        let mut import = literal.called_with(&nothing, site, site);
        self.changed_when_run(&literal.summary, &mut import, at)
    }

    /// The same for the declared function that `function`, made at `site`, stands for.
    fn torn_resizes(&mut self, function: Obj, site: usize, at: &mut Point) -> Objs {
        let of = at.heap.held(&mut self.things, function, &Part::Captured);
        let given = Given::to(of.keys().copied().collect(), Vec::new());
        let mut resized = Objs::new();
        for id in self.torn.get(&site).cloned().unwrap_or_default() {
            if let Some(summary) = self.known.get(id).map(Rc::clone) {
                let mut import = Import::of_function(&summary.opened, &given, site);
                resized.extend(self.changed_when_run(&summary, &mut import, at));
            }
        }
        resized
    }

    /// What a call that does `summary` gives another length. A sort loses each change to its list.
    fn changed_when_run(&mut self, summary: &Summary, import: &mut Import<'_>, at: &Point) -> Objs {
        let mut objs = self.resized_by(summary, import, at);
        let places = self.places(summary, import, at);
        let sorted = places
            .into_iter()
            .filter(|place| self.is_sorting(&place.objs));
        objs.extend(sorted.flat_map(|place| place.objs));
        objs
    }
}
