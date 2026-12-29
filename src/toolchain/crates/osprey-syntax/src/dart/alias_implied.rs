//! The operators and texts of a Dart project's own classes, which run as any
//! other method does ([FLAVOR-DART-OPERATOR-CALLS]).
use super::alias_imports::Given;
use super::alias_scan::{Point, Scan};
use super::alias_things::Objs;
use super::alias_told::Place;
use super::alias_types::{item_type, Value, STEPS};
use super::alias_values::nowhere;
use super::ast::{DartArg, DartExpr, DartInterpPart, DartType};
use super::collection_ops::Kind;
use super::implied_calls::{
    by_library, implied, operator, unary, Asked, Implied, EQUAL, GET, SAME, TEXT,
};
use super::map_keys::type_arguments;
use std::collections::BTreeSet;

/// How deep collections in collections are looked into.
const DEEP: usize = 4;

/// A value that something is asked of: what it stands for, and its type.
#[derive(Default)]
pub(super) struct Asks {
    pub(super) objs: Objs,
    pub(super) ty: Option<DartType>,
}

impl Asks {
    pub(super) fn new(objs: &Objs, ty: Option<DartType>) -> Self {
        let objs = objs.clone();
        Self { objs, ty }
    }
}

impl<'p> Scan<'p> {
    /// What `method` of a value of type `ty` may run, and whether that is sure.
    fn methods_of(&self, ty: Option<&DartType>, method: &str) -> (Vec<usize>, bool) {
        let class = match (self.value_of_type(ty), ty.map(DartType::non_nullable)) {
            (Value::Unknown, _) => None,
            (_, Some(DartType::Named { name, .. })) => Some(name.as_str()),
            _ => None,
        };
        (self.project.members(class, method), class.is_some())
    }

    /// Runs the operator `method` of a value of type `ty`, and tells what it
    /// answers. `None` when none of the program's classes has it there.
    pub(super) fn operated(
        &mut self,
        node: &DartExpr,
        (method, ty): (&str, Option<&DartType>),
        given: &Given,
        at: &mut Point,
    ) -> Option<Objs> {
        let (run, sure) = self.methods_of(ty, method);
        (!run.is_empty()).then(|| self.run_any(&run, given, node, sure, at))
    }

    /// What the method `left op right` calls answers.
    pub(super) fn operator_called(
        &mut self,
        node: &DartExpr,
        op: &str,
        (left, right): (&DartExpr, &DartExpr),
        both: &[Objs],
        at: &mut Point,
    ) -> Option<Objs> {
        let method = operator(op).filter(|_| !matches!(right, DartExpr::Null))?;
        let [of, given] = both else {
            return None;
        };
        let ty = self.type_of(left, STEPS);
        let given = Given::to(of.clone(), vec![given.clone()]);
        self.operated(node, (&method, ty.as_ref()), &given, at)
    }

    /// `op operand`.
    pub(super) fn negated(
        &mut self,
        node: &DartExpr,
        op: &str,
        operand: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let given = Given::to(self.value(operand, at), Vec::new());
        let ty = self.type_of(operand, STEPS);
        let own = unary(op).and_then(|op| self.operated(node, (op, ty.as_ref()), &given, at));
        own.unwrap_or(given.of)
    }

    /// The value that `target op= value` gives, when the class of what `target`
    /// `held` has that operator.
    pub(super) fn compounded(
        &mut self,
        value: &DartExpr,
        op: Option<&str>,
        held: Asks,
        objs: &Objs,
        at: &mut Point,
    ) -> Option<Objs> {
        let method = operator(op?)?;
        let given = Given::to(held.objs, vec![objs.clone()]);
        self.operated(value, (&method, held.ty.as_ref()), &given, at)
    }

    /// `target[index]`, and where a change to it is written.
    pub(super) fn item_place(
        &mut self,
        node: &DartExpr,
        target: &'p DartExpr,
        index: &'p DartExpr,
        at: &mut Point,
    ) -> Place {
        let place = self.before(vec![index], |this| this.place(target, at));
        let read = |this: &mut Self, at: &mut Point| this.value(index, at);
        let key = self.after((target, &place), &[index], at, read);
        let given = Given::to(place.objs.clone(), vec![key]);
        let got = self.item_got(node, target, &given, at).unwrap_or_default();
        if matches!(self.value_of(target), Value::Object(_)) {
            return nowhere(got);
        }
        self.item_of(place, &got, at)
    }

    /// An item of the collection in `place`, or what an operator `got`.
    fn item_of(&mut self, place: Place, got: &Objs, at: &Point) -> Place {
        let mut objs = self.items(&place.objs, at);
        objs.extend(got);
        Place {
            objs,
            inside: true,
            ..place
        }
    }

    /// `target[key]`, read from an object of the program's own, or one that
    /// can't be told.
    pub(super) fn item_got(
        &mut self,
        node: &DartExpr,
        target: &DartExpr,
        given: &Given,
        at: &mut Point,
    ) -> Option<Objs> {
        let ty = self.type_of(target, STEPS);
        self.operated(node, (GET, ty.as_ref()), given, at)
    }

    pub(super) fn asks(&self, expr: &DartExpr, objs: Objs) -> Asks {
        let ty = self.type_of(expr, STEPS);
        Asks { objs, ty }
    }

    /// Asks each object in `all` for each of `methods`, which may be given any
    /// other one.
    pub(super) fn asked(
        &mut self,
        node: &DartExpr,
        methods: &[&str],
        all: &[Asks],
        at: &mut Point,
    ) {
        let kinds = all.iter().map(|it| self.kinds(it.ty.as_ref(), DEEP));
        let kinds = kinds.collect::<Vec<_>>().concat();
        for method in methods {
            let (run, sure) = self.methods_of_any(&kinds, method);
            if !run.is_empty() {
                let held = self.all_in(all, at);
                let given = Given::to(held.clone(), vec![held]);
                let _answer = self.run_any(&run, &given, node, sure, at);
            }
        }
    }

    /// What `method` of a value of one of the types `kinds` may run.
    fn methods_of_any(&self, kinds: &[Option<DartType>], method: &str) -> (Vec<usize>, bool) {
        let mut run = BTreeSet::new();
        let mut sure = true;
        for kind in kinds {
            let (more, known) = self.methods_of(kind.as_ref(), method);
            run.extend(more);
            sure &= known;
        }
        (run.into_iter().collect(), sure)
    }

    /// What `all` are, and what is in them.
    fn all_in(&mut self, all: &[Asks], at: &Point) -> Objs {
        let mut inside: Objs = all.iter().flat_map(|it| &it.objs).copied().collect();
        let mut held = inside.clone();
        for _ in 0..DEEP {
            inside = self.items(&inside, at);
            held.extend(&inside);
        }
        held
    }

    /// The types of what may be asked in a value of type `ty`: its own, or, for
    /// a collection, that of its items.
    fn kinds(&self, ty: Option<&DartType>, deep: usize) -> Vec<Option<DartType>> {
        if self.value_of_type(ty) != Value::Collection || deep == 0 {
            return vec![ty.cloned()];
        }
        let items = match ty {
            Some(ty) if Kind::of(ty) == Some(Kind::Map) && !type_arguments(ty).is_empty() => {
                type_arguments(ty).iter().cloned().map(Some).collect()
            }
            _ => vec![ty.and_then(item_type)],
        };
        let deep = deep.saturating_sub(1);
        items
            .iter()
            .flat_map(|item| self.kinds(item.as_ref(), deep))
            .collect()
    }

    /// Asks each value of a text for its own.
    pub(super) fn interpolated(&mut self, parts: &'p [DartInterpPart], at: &mut Point) -> Objs {
        let shown = parts.iter().filter_map(|part| match part {
            DartInterpPart::Expr(shown) => Some(shown),
            DartInterpPart::Text(_) => None,
        });
        let shown: Vec<_> = shown.collect();
        let held = self.operands(&shown, at);
        for (shown, objs) in shown.into_iter().zip(held) {
            let asks = self.asks(shown, objs);
            self.asked(shown, &[TEXT], &[asks], at);
        }
        Objs::new()
    }

    /// The collection that the literal `node` makes. A set asks its items, and a
    /// map its keys, whether they are the same.
    pub(super) fn collection_made(&mut self, node: &'p DartExpr, at: &mut Point) -> Objs {
        let made = self.collected(node, at);
        let asks = match node {
            DartExpr::List(_, _, Some(ty)) if Kind::of(ty) == Some(Kind::Set) => {
                vec![self.asks(node, made.clone())]
            }
            DartExpr::Map(entries, ..) => {
                let keys = entries.iter().map(|(key, _)| self.asks(key, Objs::new()));
                keys.collect()
            }
            _ => return made,
        };
        self.asked(node, &SAME, &asks, at);
        made
    }

    fn types_of(&self, args: &[DartArg]) -> Vec<Option<DartType>> {
        let types = args.iter().map(|arg| self.type_of(&arg.value, STEPS));
        types.collect()
    }

    /// What the member `name` of the library, called on `receiver`, asks of what
    /// it goes over and of what it is `given`.
    pub(super) fn library_asks(
        &mut self,
        node: &DartExpr,
        (receiver, name): (Asks, &str),
        args: &[DartArg],
        given: &Given,
        at: &mut Point,
    ) {
        let types = self.types_of(args);
        let Some(asked) = self.library_asked(name, args, receiver.ty.as_ref(), &types) else {
            return;
        };
        let given = types.into_iter().zip(&given.args).filter(|_| asked.given);
        let given = given.map(|(ty, (_, objs))| Asks::new(objs, ty));
        let mut all: Vec<_> = given.collect();
        all.extend(asked.receiver.then_some(receiver));
        self.asked(node, asked.methods, &all, at);
    }

    /// What the member `name` of a receiver of type `ty` asks, when that is one of
    /// the library's. A plain value among the arguments, whose `types` these are,
    /// is looked for among others like it, unless the receiver says otherwise.
    fn library_asked(
        &self,
        name: &str,
        args: &[DartArg],
        ty: Option<&DartType>,
        types: &[Option<DartType>],
    ) -> Option<Asked> {
        if matches!(self.value_of_type(ty), Value::Object(class) if !self.is_bundled(&class)) {
            return None;
        }
        let asked = by_library(name, args)?;
        let kind = ty.and_then(Kind::of);
        let is_plain = |ty: &Option<DartType>| self.value_of_type(ty.as_ref()) == Value::Plain;
        let keeps = matches!(name, "add" | "addAll") && kind != Some(Kind::Set);
        let unsure = ty.is_none_or(|ty| kind.is_none() || type_arguments(ty).is_empty());
        let of_plain = asked.receiver && unsure && types.iter().any(is_plain);
        (!keeps && !of_plain).then_some(asked)
    }

    /// Whether `class` is one that the compiler brings along, and no program declares.
    fn is_bundled(&self, class: &str) -> bool {
        let home = self.project.index.class_modules.get(class);
        home.is_some_and(|(namespace, _)| namespace == super::BUNDLED_NAMESPACE)
    }

    /// Whether a value of type `ty` may have a `method` of the program's own.
    pub(super) fn has_method(&self, ty: Option<&DartType>, method: &str) -> bool {
        !self.methods_of(ty, method).0.is_empty()
    }

    /// Those of the calls `expr` implies that may run code of the program.
    pub(super) fn own_calls(&self, expr: &DartExpr) -> Vec<String> {
        if let DartExpr::Call { callee, args, .. } = expr
            && let DartExpr::Field { target, field } = callee.as_ref()
        {
            let (ty, types) = (self.type_of(target, STEPS), self.types_of(args));
            let asked = self.library_asked(field, args, ty.as_ref(), &types);
            if asked.is_none() {
                return Vec::new();
            }
        }
        self.own_among(implied(expr), None)
    }

    /// Those of `calls` that may do so. One on a plain name is on a value of type `ty`.
    pub(super) fn own_among(&self, calls: Vec<Implied<'_>>, ty: Option<&DartType>) -> Vec<String> {
        let calls = calls.into_iter().filter(|call| match call.on {
            Some(on) => self.runs_own(on, &call.method),
            None => self.has_method(ty, &call.method),
        });
        calls.map(|call| call.method).collect()
    }

    /// Whether `on` may have a `method` of the program's own, or, for one that a
    /// collection asks of its items, one of those.
    fn runs_own(&self, on: &DartExpr, method: &str) -> bool {
        let ty = self.type_of(on, STEPS);
        if method != EQUAL && method.starts_with("operator ") {
            return self.has_method(ty.as_ref(), method);
        }
        let kinds = self.kinds(ty.as_ref(), DEEP);
        kinds
            .iter()
            .any(|kind| self.has_method(kind.as_ref(), method))
    }
}
