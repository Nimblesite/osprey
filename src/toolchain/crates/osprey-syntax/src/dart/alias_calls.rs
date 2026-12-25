//! The code a call may run in a Dart project ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_members::Member;
use super::alias_scan::{Point, Scan};
use super::alias_summaries::Given;
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::GIVEN;
use super::alias_types::Value;
use super::ast::{DartArg, DartExpr};
use osprey_ast::Position;

/// What a library method gives the parameters of a function literal: the
/// argument it is, how many parameters it has, and the arguments before it.
pub(super) type Gives<'g> = &'g dyn Fn(usize, usize, &[(Option<String>, Objs)]) -> Vec<Objs>;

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
                let rest = args.iter().map(|arg| &arg.value).collect();
                let function = self.before(rest, |this| this.value(callee, at));
                let given = self.given(Objs::new(), args, None, at);
                self.elsewhere(&given, at);
                self.near = pos;
                self.run_value(&function, "this", &given, node, at)
            }
        }
    }

    /// The arguments of a call. A library method gives the parameters of a
    /// function literal what `held` says.
    pub(super) fn given(
        &mut self,
        of: Objs,
        args: &'p [DartArg],
        held: Option<Gives<'_>>,
        at: &mut Point,
    ) -> Given {
        let near = self.near;
        let mut given = Given {
            of,
            args: Vec::new(),
        };
        for (index, arg) in args.iter().enumerate() {
            let rest = args.get(index.saturating_add(1)..).unwrap_or(&[]);
            let rest = rest.iter().map(|arg| &arg.value).collect();
            let objs = self.before(rest, |this| match (&arg.value, held) {
                (DartExpr::Lambda { params, .. }, Some(held)) => {
                    let held = held(index, params.len(), &given.args);
                    this.literal(&arg.value, Some(&held), false, at)
                }
                _ => this.value(&arg.value, at),
            });
            given.args.push((arg.name.clone(), objs));
        }
        self.near = near;
        given
    }

    /// Code elsewhere may call the function literals of `given` from now on,
    /// and those it has already.
    fn elsewhere(&mut self, given: &Given, at: &mut Point) {
        let literals = &self.literals;
        let literal = |obj: &Obj| match self.things.get(*obj) {
            Thing::Made(made) => literals.contains_key(&made.site),
            _ => false,
        };
        let all = given.all();
        let (functions, mut others): (Objs, Objs) = all.into_iter().partition(literal);
        others.extend(&given.of);
        if !functions.is_empty() {
            // What is given along with them may be read once they have run.
            let bound = [(GIVEN.to_owned(), others)];
            self.scoped(&bound, at, |this, at| this.replay(&functions, at));
            at.heap.escaped.extend(functions);
        }
        let escaped = at.heap.escaped.clone();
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
            let given = self.given(Objs::new(), args, None, at);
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
                    let given = self.given(this, args, None, at);
                    self.elsewhere(&given, at);
                    return self.run_any(&ids, &given, node, true, at);
                }
                Some(_) => {
                    let function = self.name_place(node, name, at).objs;
                    let given = self.given(Objs::new(), args, None, at);
                    self.elsewhere(&given, at);
                    return self.run_value(&function, name, &given, node, at);
                }
                None => {}
            }
        }
        let ids = self.project.top_level(name).to_vec();
        if !ids.is_empty() {
            let this = self.this(at);
            let given = self.given(this, args, None, at);
            self.elsewhere(&given, at);
            return self.run_any(&ids, &given, node, true, at);
        }
        if self.project.has_variable(name) {
            let function = self.name_place(node, name, at).objs;
            let given = self.given(Objs::new(), args, None, at);
            self.elsewhere(&given, at);
            return self.run_value(&function, name, &given, node, at);
        }
        let given = self.given(Objs::new(), args, None, at);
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
            let given = self.given(Objs::new(), args, None, at);
            self.elsewhere(&given, at);
            return self.run_any(&ids, &given, node, true, at);
        }
        let given = self.given(Objs::new(), args, None, at);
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
        let given = self.given(this, args, None, at);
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
        let mut given = self.given(Objs::new(), args, None, at);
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
        let rest = args.iter().map(|arg| &arg.value).collect();
        let place = self.before(rest, |this| this.place(target, at));
        self.near = near;
        if let Value::Object(class) = &kind {
            let given = self.given(place.objs, args, None, at);
            self.elsewhere(&given, at);
            let ids = self.project.members(Some(class), name);
            if ids.is_empty() || !matches!(self.member(class, name), Some(Member::Method) | None) {
                let field = Part::field(name);
                let function = at.heap.read(&mut self.things, &given.of, &field);
                return self.run_value(&function, name, &given, node, at);
            }
            return self.run_any(&ids, &given, node, true, at);
        }
        let (mut answers, given) = self.library_called(node, (target, &place), name, args, at);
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
}

fn hidden_refusal(function: &str, name: &str) -> String {
    format!(
        "`{function}` uses the variable `{name}` around it, and another variable here has that \
         name too. Rename one of them"
    )
}
