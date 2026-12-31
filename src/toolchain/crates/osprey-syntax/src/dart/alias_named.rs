//! Functions with a name that a loop of Dart's library calls, as in
//! `xs.forEach(add)` ([FLAVOR-DART-CHANGED-WHILE-LOOPING]).
use super::alias_calls::Calls;
use super::alias_functions::spelled;
use super::alias_imports::{Given, Import};
use super::alias_operands::Receiver;
use super::alias_resizes::Touched;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{Act, By};
use super::alias_walks::is_loop;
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

    /// Notes what `functions`, spelled `name`, change when the last loop calls them.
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
            let touched = self.function_touches(*function, site, at);
            self.touch_all(&touched, &[], act, at);
        }
    }

    /// Notes what the literals `functions` change when code elsewhere calls them.
    pub(super) fn run_as_given(&mut self, functions: &Objs, at: &mut Point) {
        self.replay(functions, at);
        for function in functions {
            let touched = self.touched_by_each(&Objs::from([*function]), at);
            self.touched_elsewhere(&touched, at);
        }
    }

    fn touched_elsewhere(&mut self, touched: &Touched, at: &mut Point) {
        let act = Act {
            by: By::Other,
            pos: self.near,
        };
        self.touch_all(touched, &[], act, at);
    }

    /// Notes what `functions` change, any of which a function that can't be
    /// followed may call. That `any` may run is what is told here.
    pub(super) fn may_run_each(&mut self, functions: &Objs, any: Obj, at: &mut Point) {
        let mut touched = self.touched_by_each(functions, at);
        touched.states.retain(|state| *state != any);
        self.touched_elsewhere(&touched, at);
    }

    pub(super) fn touched_by_each(&mut self, functions: &Objs, at: &mut Point) -> Touched {
        let mut touched = Touched::default();
        for function in functions {
            if let Some(site) = self.things.function_site(*function) {
                touched.extend(self.function_touches(*function, site, at));
            }
        }
        touched
    }

    fn function_touches(&mut self, function: Obj, site: usize, at: &mut Point) -> Touched {
        let mut touched = self.literal_touches(site, at);
        touched.extend(self.torn_touches(function, site, at));
        touched
    }

    /// What changes when the loop calls the literal at `site`, if one is there.
    fn literal_touches(&mut self, site: usize, at: &Point) -> Touched {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return Touched::default();
        };
        let nothing = Given::default();
        let mut import = literal.called_with(&nothing, site, site);
        self.touched_by(&literal.summary, &mut import, at)
    }

    /// The same for the declared function that `function`, made at `site`, stands for.
    fn torn_touches(&mut self, function: Obj, site: usize, at: &mut Point) -> Touched {
        let of = at.heap.held(&mut self.things, function, &Part::Captured);
        let given = Given::to(of.keys().copied().collect(), Vec::new());
        let mut touched = Touched::default();
        for id in self.torn.get(&site).cloned().unwrap_or_default() {
            if let Some(summary) = self.known.get(id).map(Rc::clone) {
                let mut import = Import::of_function(&summary.opened, &given, site);
                touched.extend(self.touched_by(&summary, &mut import, at));
            }
        }
        touched
    }
}
