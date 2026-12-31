//! The code a call may run in a Dart project ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_heap::add;
use super::alias_implied::Asks;
use super::alias_imports::Given;
use super::alias_literals::Runs;
use super::alias_members::Member;
use super::alias_operands::Receiver;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::Place;
use super::alias_told::GIVEN;
use super::alias_types::Value;
use super::alias_values::nowhere;
use super::ast::{DartArg, DartExpr};
use super::implied_calls::is_shown_by;
use osprey_ast::Position;
use std::rc::Rc;

/// What a library method gives the parameters of a function literal: for the
/// argument the literal is, how many parameters it has, and the arguments
/// before it.
type Gives<'g> = dyn Fn(usize, usize, &[Objs]) -> Vec<Objs> + 'g;

/// How a library method calls the function literals it is given.
#[derive(Clone, Copy)]
pub(super) struct Calls<'g> {
    pub(super) gives: &'g Gives<'g>,
    pub(super) runs: Runs,
}

impl<'p> Scan<'p> {
    /// The call `node`.
    pub(super) fn call(
        &mut self,
        node: &'p DartExpr,
        callee: &'p DartExpr,
        args: &'p [DartArg],
        pos: Position,
        at: &mut Point,
    ) -> Objs {
        self.near = pos;
        match callee {
            DartExpr::Ident(name) => self.name_called(node, name, args, at),
            DartExpr::Field { target, field } => match self.static_owner(target) {
                Some(owner) => {
                    let owner = owner.to_owned();
                    self.static_called(node, &owner, field, args, at)
                }
                None => self.member_called(node, target, field, args, at),
            },
            _ => {
                let function = self.before(values_of(args), |this| this.value(callee, at));
                let given = self.given(Objs::new(), args, at);
                self.elsewhere(&given, at);
                self.near = pos;
                self.run_value(&function, "this", &given, node, at)
            }
        }
    }

    /// The arguments of a call.
    pub(super) fn given(&mut self, of: Objs, args: &'p [DartArg], at: &mut Point) -> Given {
        self.given_to(None, of, args, None, at)
    }

    /// The same, once `receiver` answered. `library` says how a library method
    /// calls the function literals it is given.
    pub(super) fn given_to(
        &mut self,
        receiver: Option<Receiver<'_>>,
        of: Objs,
        args: &'p [DartArg],
        library: Option<Calls<'_>>,
        at: &mut Point,
    ) -> Given {
        let near = self.near;
        let values = values_of(args);
        let waiting = self.wait_after(receiver, &values, at);
        let answers = self.in_turn(&values, at, |this, arg, before, at| {
            let DartExpr::Lambda { params, .. } = arg else {
                return this.operand(arg, at);
            };
            let named = args.get(before.len()).is_some_and(|arg| arg.name.is_some());
            let held = library.map(|calls| (calls.gives)(before.len(), params.len(), before));
            let runs = library.map(|calls| if named { Runs::Once } else { calls.runs });
            let calls = held.as_deref().zip(runs);
            // It runs once the call does, which no longer waits.
            nowhere(this.resting(waiting, |this| this.literal_of(arg, calls, named, at)))
        });
        self.wait_no_more(waiting, at);
        self.near = near;
        let labels = args.iter().map(|arg| arg.name.clone());
        Given {
            of,
            args: labels.zip(answers).collect(),
        }
    }

    /// The function literal `node`, which a call is given. A library method that
    /// is a loop runs the ones it is given by name, such as `orElse`, after it.
    fn literal_of(
        &mut self,
        node: &'p DartExpr,
        calls: Option<(&[Objs], Runs)>,
        named: bool,
        at: &mut Point,
    ) -> Objs {
        if named && calls.is_some() {
            self.after_walk(at, |this, at| this.literal(node, calls, false, at))
        } else {
            self.literal(node, calls, false, at)
        }
    }

    /// Code elsewhere may call the function literals of `given` from now on,
    /// and those it has already.
    fn elsewhere(&mut self, given: &Given, at: &mut Point) {
        let (literals, torn) = (&self.literals, &self.torn);
        let literal = |obj: &Obj| match self.things.get(*obj) {
            Thing::Made(made) => literals.contains_key(&made.site) || torn.contains_key(&made.site),
            _ => false,
        };
        let all = given.all();
        let (functions, mut others): (Objs, Objs) = all.into_iter().partition(literal);
        others.extend(&given.of);
        if !functions.is_empty() {
            // What is given along with them may be read once they have run.
            let bound = [(GIVEN.to_owned(), others)];
            self.scoped(&bound, at, |this, at| this.run_as_given(&functions, at));
            add(&mut at.heap.escaped, &functions);
        }
        let escaped = Rc::clone(&at.heap.escaped);
        self.replay(&escaped, at);
    }

    fn name_called(
        &mut self,
        node: &'p DartExpr,
        name: &str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        if self.is_local(name, at) {
            let function = at.heap.names.get(name).cloned().unwrap_or_default();
            let given = self.given(Objs::new(), args, at);
            self.elsewhere(&given, at);
            let Some(site) = self.followed(name) else {
                return self.run_value(&function, name, &given, node, at);
            };
            if let Some(hidden) = self.hidden_from(site) {
                let message = hidden_refusal(name, hidden);
                self.refuse_call(message, self.near);
            }
            self.lost_at_call(site, name, &given, at);
            return self.follow(site, &given, node, at);
        }
        if self.project.index.classes.contains_key(name) {
            return self.constructed(node, name, None, args, at);
        }
        let class = self.class.map(|class| class.name.clone());
        if let Some(class) = &class {
            if name == "this" || name == "super" {
                return self.delegated(node, class, name, None, args, at);
            }
            match self.member(class, name) {
                Some(Member::Method) => {
                    let ids = self.project.members(Some(class), name);
                    let this = self.this(at);
                    let given = self.given(this, args, at);
                    self.elsewhere(&given, at);
                    return self.run_any(&ids, &given, node, true, at);
                }
                Some(_) => {
                    let function = self.name_place(node, name, at).objs;
                    let given = self.given(Objs::new(), args, at);
                    self.elsewhere(&given, at);
                    return self.run_value(&function, name, &given, node, at);
                }
                None => {}
            }
        }
        let ids = self.project.top_level(name).to_vec();
        if !ids.is_empty() {
            let this = self.this(at);
            let given = self.given(this, args, at);
            self.elsewhere(&given, at);
            return self.run_any(&ids, &given, node, true, at);
        }
        if self.project.has_variable(name) {
            let function = self.name_place(node, name, at).objs;
            let given = self.given(Objs::new(), args, at);
            self.elsewhere(&given, at);
            return self.run_value(&function, name, &given, node, at);
        }
        self.library_function(node, name, args, at)
    }

    /// A call of the function or class `name` of the library.
    fn library_function(
        &mut self,
        node: &'p DartExpr,
        name: &str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        let given = self.given(Objs::new(), args, at);
        if is_shown_by(name) {
            let of = Asks::default();
            self.library_asks(node, (of, "write"), args, &given, at);
        }
        match name {
            "MapEntry" => given.at(1),
            "UnmodifiableListView" => self.view(node, &[&given.at(0)], None, at),
            _ => Objs::from([self.site_open(node, at)]),
        }
    }

    fn static_called(
        &mut self,
        node: &'p DartExpr,
        owner: &str,
        name: &str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        if !self.project.constructors(owner, Some(name)).is_empty() {
            return self.constructed(node, owner, Some(name), args, at);
        }
        if let Some(Member::Method) = self.member(owner, name) {
            let ids = self.project.members(Some(owner), name);
            let given = self.given(Objs::new(), args, at);
            self.elsewhere(&given, at);
            return self.run_any(&ids, &given, node, true, at);
        }
        let given = self.given(Objs::new(), args, at);
        self.elsewhere(&given, at);
        Objs::from([self.site_open(node, at)])
    }

    /// `this(…)` or `super(…)` in a constructor, or `super.name(…)`.
    fn delegated(
        &mut self,
        node: &'p DartExpr,
        class: &str,
        to: &str,
        name: Option<&str>,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        let this = self.this(at);
        let given = self.given(this, args, at);
        let above = self.project.kin(class).get(1).cloned();
        let target = if to == "this" {
            Some(class.to_owned())
        } else {
            above
        };
        let ids = target.map(|class| self.project.constructors(&class, name).to_vec());
        self.run_any(&ids.unwrap_or_default(), &given, node, true, at)
    }

    /// `Box(…)` or `Box.of(…)`.
    fn constructed(
        &mut self,
        node: &'p DartExpr,
        class: &str,
        name: Option<&str>,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        let site = self.runs(node, at);
        let mut given = self.given(Objs::new(), args, at);
        self.elsewhere(&given, at);
        let made = self.make(site, 0, true);
        let _known = self.made_by.insert(site, class.to_owned());
        given.of = Objs::from([made]);
        let ids = self.project.constructors(class, name).to_vec();
        let answers = self.run_any(&ids, &given, node, true, at);
        if answers.is_empty() {
            given.of
        } else {
            answers
        }
    }

    fn member_called(
        &mut self,
        node: &'p DartExpr,
        target: &'p DartExpr,
        name: &'p str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        if let Some(objs) = self.library_made(node, target, name, args, at) {
            return objs;
        }
        let near = self.near;
        let kind = self.value_of(target);
        let place = self.before(values_of(args), |this| this.place(target, at));
        self.near = near;
        if let Value::Object(class) = &kind {
            return self.object_called(node, (class, name), (target, &place), args, at);
        }
        let (mut answers, given) = self.library_called(node, (target, &place), name, args, at);
        let of = self.asks(target, place.objs);
        self.library_asks(node, (of, name), args, &given, at);
        self.near = near;
        let ids = match kind {
            Value::Unknown => self.project.members(None, name),
            _ => self.project.extension_members(name),
        };
        if !ids.is_empty() {
            self.elsewhere(&given, at);
            answers.extend(self.run_any(&ids, &given, node, false, at));
        }
        answers
    }

    /// The method, or the function in the field, `name` of `target`, which is an
    /// object of `class` and answered `place`.
    fn object_called(
        &mut self,
        node: &'p DartExpr,
        (class, name): (&str, &str),
        (target, place): (&'p DartExpr, &Place),
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Objs {
        let receiver = Receiver {
            spelled: target,
            place,
            changes: false,
        };
        let given = self.given_to(Some(receiver), place.objs.clone(), args, None, at);
        self.elsewhere(&given, at);
        let of = self.asks(target, Objs::new());
        self.library_asks(node, (of, name), args, &given, at);
        self.object_runs(node, (class, name), &given, at)
    }

    fn object_runs(
        &mut self,
        node: &'p DartExpr,
        (class, name): (&str, &str),
        given: &Given,
        at: &mut Point,
    ) -> Objs {
        let ids = self.project.members(Some(class), name);
        if ids.is_empty() || !matches!(self.member(class, name), Some(Member::Method) | None) {
            let function = at
                .heap
                .read(&mut self.things, &given.of, &Part::field(name));
            return self.run_value(&function, name, given, node, at);
        }
        self.run_any(&ids, given, node, true, at)
    }
}

pub(super) fn values_of(args: &[DartArg]) -> Vec<&DartExpr> {
    args.iter().map(|arg| &arg.value).collect()
}

fn hidden_refusal(function: &str, name: &str) -> String {
    format!(
        "`{function}` uses the variable `{name}` around it, and another variable here has that \
         name too. Rename one of them"
    )
}
