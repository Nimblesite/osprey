//! Functions as values ([FLAVOR-DART-COLLECTION-ALIASES]): what calling one may
//! do and answer, by what is known of it.
use super::alias_imports::{Given, Import};
use super::alias_literals::Literal;
use super::alias_scan::{Change, Point, Scan, Summary};
use super::alias_summaries::Found;
use super::alias_things::{Made, Obj, Objs, Part, Thing};
use super::alias_told::{By, Place};
use super::alias_types::Value;
use super::ast::DartExpr;
use std::rc::Rc;

impl Literal<'_> {
    /// How the things of a call at `site` are those of the literal at `scope`.
    pub(super) fn called_with<'s>(
        &'s self,
        given: &'s Given,
        scope: usize,
        site: usize,
    ) -> Import<'s> {
        Import::of_literal(scope, &self.own, &self.summary.opened, given, site)
    }
}

impl<'p> Scan<'p> {
    /// The functions `ids`, named `name`, as a value: `xs.map(parsed)`. A
    /// method is one of `of`.
    pub(super) fn torn_off(
        &mut self,
        node: &DartExpr,
        name: &str,
        ids: Vec<usize>,
        of: &Objs,
        at: &mut Point,
    ) -> Objs {
        if ids.is_empty() {
            return Objs::new();
        }
        self.used_as_value(name, &ids);
        let site = self.runs(node, at);
        let made = self.function_at(site);
        // Code elsewhere may call it too. Who calls it here is told more.
        let answers = self.answered_alone(&ids, site, of, at);
        for id in &ids {
            self.called_here(*id);
        }
        at.heap
            .put(&mut self.things, made, Part::Captured, of, true);
        at.heap
            .put(&mut self.things, made, Part::Answer, &answers, true);
        let _before = self.torn.insert(site, ids);
        Objs::from([made])
    }

    /// Notes that the function the scan is in calls the function `id`.
    pub(super) fn called_here(&mut self, id: usize) {
        if let Some(callers) = self.callers.get_mut(id) {
            let _new = callers.insert(self.current);
        }
    }

    /// What the functions `ids`, of `of`, answer whatever they are given: what
    /// is there before, and what they make.
    fn answered_alone(&mut self, ids: &[usize], site: usize, of: &Objs, at: &Point) -> Objs {
        let summaries = ids.iter().filter_map(|id| self.known.get(*id));
        let answers = summaries.flat_map(|summary| summary.answers.iter().copied());
        let answers: Objs = answers.filter(|obj| !self.is_param(*obj)).collect();
        let given = Given::to(of.clone(), Vec::new());
        let mut import = Import::of_function(&answers, &given, site);
        self.all_imported(&answers, &mut import, at)
    }

    fn is_param(&self, obj: Obj) -> bool {
        matches!(self.things.root(obj), Thing::Param(..))
    }

    /// Calls the function value `objs`, spelled `name`.
    pub(super) fn run_value(
        &mut self,
        objs: &Objs,
        name: &str,
        given: &Given,
        node: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let site = self.ran_at(node);
        let mut answers = Objs::new();
        let mut ways = Vec::new();
        for obj in objs {
            let made = match self.things.get(*obj) {
                Thing::Made(made) => Some(made.site),
                _ => None,
            };
            let literal = made.and_then(|made| self.literals.get(&made).cloned());
            let torn = made.and_then(|made| self.torn.get(&made).cloned());
            if let (Some(scope), Some(literal)) = (made, literal) {
                let (objs, left) = self.run_literal((&literal, scope), name, given, site, at);
                answers.extend(objs);
                ways.extend(left);
            } else if let Some(ids) = torn {
                let of = at.heap.held(&mut self.things, *obj, &Part::Captured);
                let given = Given {
                    of: of.keys().copied().collect(),
                    args: given.args.clone(),
                };
                let mut found = Found::at(at, ids.len());
                for id in ids {
                    let (objs, left) = self.run(id, &given, site, true, &mut found);
                    answers.extend(objs);
                    ways.extend(left);
                }
            } else {
                answers.extend(self.answer_of(*obj, node, given, at));
                let mut way = at.clone();
                self.may_change_any(&mut way);
                ways.push(way);
            }
        }
        if objs.is_empty() {
            self.may_change_any(at);
        }
        self.go_on(node, ways, at);
        if answers.is_empty() {
            let _new = answers.insert(self.make(site, 0, true));
        }
        answers
    }

    /// Calls the literal at `scope`, spelled `name`.
    fn run_literal(
        &mut self,
        (literal, scope): (&Literal<'_>, usize),
        name: &str,
        given: &Given,
        site: usize,
        at: &Point,
    ) -> (Objs, Vec<Point>) {
        let given = self.with_defaults(literal.params, given);
        let import = literal.called_with(&given, scope, site);
        let by = By::Call {
            function: name,
            sure: true,
            cache: None,
        };
        self.apply(None, &literal.summary, import, by, &mut Found::at(at, 1))
    }

    /// What the function `obj`, of which nothing is known, may answer to the
    /// call `node`: what it answers any caller, and what it is given here.
    fn answer_of(&mut self, obj: Obj, node: &'p DartExpr, given: &Given, at: &mut Point) -> Objs {
        let mut answers = at
            .heap
            .read(&mut self.things, &Objs::from([obj]), &Part::Answer);
        let args = match node {
            DartExpr::Call { args, .. } => args.as_slice(),
            _ => &[],
        };
        let is_shared =
            |arg: &DartExpr| matches!(self.value_of(arg), Value::Collection | Value::Unknown);
        let shared = args.iter().zip(&given.args);
        let shared = shared.filter(|(arg, _)| is_shared(&arg.value));
        let shared: Objs = shared
            .flat_map(|(_, (_, objs))| objs.iter().copied())
            .collect();
        if shared.is_empty() {
            return answers;
        }
        let answered = self.value_of(node);
        if matches!(answered, Value::Collection | Value::Unknown) {
            answers.extend(&shared);
        }
        // An object it answers may hold them too.
        let site = self.things.site(node);
        let holder = self.make(site, 0, true);
        at.heap
            .put(&mut self.things, holder, Part::Captured, &shared, false);
        let _new = answers.insert(holder);
        answers
    }

    /// What a collection's method may be answered by one of `functions`, which
    /// it gives any of `given`.
    pub(super) fn answered_by(&mut self, functions: &Objs, given: &Objs, at: &mut Point) -> Objs {
        let mut answers = Objs::new();
        for function in functions {
            let site = match self.things.get(*function) {
                Thing::Made(made) => made.site,
                _ => usize::MAX,
            };
            // What it makes now is told from what it made for an earlier call.
            let again = !self.since.applied.insert(site);
            if again {
                self.age_own(site, at);
            }
            let read = at
                .heap
                .read(&mut self.things, &Objs::from([*function]), &Part::Answer);
            if again && self.torn.contains_key(&site) {
                answers.extend(read.iter().map(|obj| self.things.aged(*obj, site)));
            } else {
                answers.extend(read);
            }
            if self.may_answer_given(site) {
                answers.extend(given);
            }
        }
        answers
    }

    /// Whether the function made at `site` may answer what it is given.
    fn may_answer_given(&self, site: usize) -> bool {
        // A literal was scanned with what this gives it.
        if self.literals.contains_key(&site) {
            return false;
        }
        self.torn.get(&site).is_none_or(|ids| {
            let summaries = ids.iter().filter_map(|id| self.known.get(*id));
            let mut answers = summaries.flat_map(|summary| &summary.answers);
            answers.any(|obj| self.is_param(*obj))
        })
    }

    /// Where the things among `objs` were made that the code makes itself.
    fn made_sites(&self, objs: &Objs) -> Vec<usize> {
        let site = |obj: &Obj| match *self.things.get(*obj) {
            Thing::Made(Made { site, .. }) => Some(site),
            _ => None,
        };
        objs.iter().filter_map(site).collect()
    }

    /// Does what `functions`, which code elsewhere has, may do now.
    pub(super) fn replay(&mut self, functions: &Objs, at: &mut Point) {
        // It finds no other write than those of the literals themselves.
        if !self.reporting {
            return;
        }
        for building in &mut self.building {
            building.calls(&at.heap.names);
        }
        let (mut sites, mut places) = (Vec::new(), Vec::new());
        for site in self.made_sites(functions) {
            places.extend(self.changed_by(site, at));
            if self.may_run(site, at) && !sites.contains(&site) {
                sites.push(site);
            }
        }
        self.changes_all(&places, By::Other, at);
        if !sites.is_empty() {
            self.run_elsewhere(&sites, at);
        }
    }

    /// What the literal at `site` changes when code that nothing is known of
    /// calls it.
    fn changed_by(&mut self, site: usize, at: &Point) -> Vec<Place> {
        let literal = self.literals.get(&site);
        let Some(literal) = literal.filter(|literal| !literal.summary.changes.is_empty()) else {
            return Vec::new();
        };
        let literal = Rc::clone(literal);
        let nothing = Given::default();
        let mut import = literal.called_with(&nothing, site, site);
        self.places(&literal.summary, &mut import, at)
    }

    /// Says what the local function at `site` changes of what a call gives it.
    pub(super) fn lost_at_call(&mut self, site: usize, name: &str, given: &Given, at: &Point) {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return;
        };
        let given = self.with_defaults(literal.params, given);
        let mut import = literal.called_with(&given, site, site);
        let is_own =
            |obj: Obj| matches!(self.things.root(obj), Thing::Param(scope, _) if *scope == site);
        let changes = literal.summary.changes.iter();
        let lost = changes.filter(|change| matches!(change, Change::Lost(obj) if is_own(*obj)));
        let own = Summary {
            changes: lost.cloned().collect(),
            ..Summary::default()
        };
        let by = By::Call {
            function: name,
            sure: true,
            cache: None,
        };
        let places = self.places(&own, &mut import, at);
        self.changes_all(&places, by, at);
    }

    /// Refuses a function that changes what it is given as a value: what calls
    /// it cannot be told.
    fn used_as_value(&mut self, name: &str, ids: &[usize]) {
        let lost = |id: &usize| {
            let summary = self.known.get(*id);
            summary.is_some_and(|summary| {
                let mut changes = summary.changes.iter();
                changes.any(|change| matches!(change, Change::Lost(_)))
            })
        };
        if self.reporting && ids.iter().any(lost) {
            self.refuse_call(direct_only(name), self.near);
        }
    }

    /// The same for the local function `name`, which holds `objs`.
    pub(super) fn called_elsewhere(&mut self, name: &str, objs: &Objs) {
        let sites = objs.iter().filter_map(|obj| match self.things.get(*obj) {
            Thing::Made(made) => Some(made.site),
            _ => None,
        });
        let own = |change: &Change, site: usize| match change {
            Change::Lost(obj) => {
                matches!(self.things.root(*obj), Thing::Param(scope, _) if *scope == site)
            }
            _ => false,
        };
        let lost = sites.into_iter().any(|site| {
            let literal = self.literals.get(&site);
            literal.is_some_and(|literal| {
                let mut changes = literal.summary.changes.iter();
                changes.any(|change| own(change, site))
            })
        });
        if self.reporting && lost {
            self.refuse_call(direct_only(name), self.near);
        }
    }
}

/// How a message names the function that `function` is.
pub(super) fn spelled(function: &DartExpr) -> &str {
    match function {
        DartExpr::Ident(name) | DartExpr::Field { field: name, .. } => name,
        _ => "the function",
    }
}

fn direct_only(name: &str) -> String {
    format!(
        "`{name}` changes a collection it is given, which a call through a variable would lose. \
         Call `{name}` directly"
    )
}
