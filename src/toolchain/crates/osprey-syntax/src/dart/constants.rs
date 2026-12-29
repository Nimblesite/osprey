//! Collections that Dart does not let a program change
//! ([FLAVOR-DART-CONSTANT-COLLECTIONS]): the literals of a constant expression,
//! and what `List.unmodifiable` and its like answer.
use super::alias_imports::Given;
use super::alias_scan::{slot_of, Scan};
use super::alias_things::{Kind, Made, Obj, Part, Slot, Thing};
use super::ast::{DartDecl, DartExpr, DartFile, DartParam, DartType};
use super::parser::Parser;
use osprey_ast::Position;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Where a collection literal is written, and whether it is constant.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Written {
    pub(super) pos: Position,
    pub(super) constant: bool,
}

impl From<Position> for Written {
    fn from(pos: Position) -> Self {
        Self {
            pos,
            constant: false,
        }
    }
}

impl Parser {
    /// Parses what is constant when `is_const` or what is around it is.
    pub(super) fn constant<T>(&mut self, is_const: bool, parse: impl FnOnce(&mut Self) -> T) -> T {
        let around = self.constants;
        self.constants = around.saturating_add(usize::from(is_const));
        let parsed = parse(self);
        self.constants = around;
        parsed
    }

    /// `expr`, which is constant when what is around it is.
    pub(super) fn marked(&self, mut expr: DartExpr) -> DartExpr {
        if let DartExpr::List(_, at, _)
        | DartExpr::Map(_, at, _)
        | DartExpr::MapElements(_, at, _) = &mut expr
        {
            at.constant |= self.constants > 0;
        }
        expr
    }
}

/// The map literal of `entries`, with the type `ty`, which no program spells.
pub(super) fn map_of(entries: Vec<(DartExpr, DartExpr)>, ty: Option<DartType>) -> DartExpr {
    DartExpr::Map(entries, Written::default(), ty)
}

/// What an outer variable holds that starts as `init`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// A constant collection, whose items are constant too.
    Constant,
    /// An unmodifiable one, whose items may change.
    Unmodifiable,
    Other,
}

impl Start {
    fn of(init: &DartExpr) -> Self {
        match init {
            _ if is_constant(init) => Self::Constant,
            DartExpr::Call { callee, .. } if is_unmodifiable(callee) => Self::Unmodifiable,
            _ => Self::Other,
        }
    }
}

/// The variables of the files, and the static fields as `Class.field`, that
/// start as a collection no program may change.
#[derive(Debug, Default)]
pub(super) struct Constants(BTreeMap<String, Start>);

impl Constants {
    pub(super) fn of(files: &[&DartFile]) -> Self {
        let mut starts: BTreeMap<String, &DartExpr> = BTreeMap::new();
        let mut twice = BTreeSet::new();
        for (name, init) in files.iter().flat_map(|file| outer_variables(file)) {
            if starts.insert(name.clone(), init).is_some() {
                let _new = twice.insert(name);
            }
        }
        starts.retain(|name, _| !twice.contains(name));
        let found = starts.iter().map(|(name, init)| {
            let class = name.split_once('.').map(|(class, _)| class);
            (name.clone(), Start::of(followed(init, class, &starts)))
        });
        Self(found.filter(|(_, start)| *start != Start::Other).collect())
    }
}

fn outer_variables(file: &DartFile) -> Vec<(String, &DartExpr)> {
    let variables = file.decls.iter().flat_map(|decl| match decl {
        DartDecl::Var(var) => vec![(var.name.clone(), var.init.as_ref())],
        DartDecl::Class(class) => {
            let fixed = class.fields.iter().filter(|field| field.is_static);
            let named = fixed.map(|field| {
                (
                    format!("{}.{}", class.name, field.name),
                    field.init.as_ref(),
                )
            });
            named.collect()
        }
        _ => Vec::new(),
    });
    variables
        .filter_map(|(name, init)| Some((name, init?)))
        .collect()
}

/// What `init`, written in `class`, names in the end: `const b = a;` holds what
/// `a` does.
fn followed<'e>(
    init: &'e DartExpr,
    class: Option<&str>,
    starts: &BTreeMap<String, &'e DartExpr>,
) -> &'e DartExpr {
    let mut at = init;
    for _ in 0..starts.len() {
        let next = match at {
            DartExpr::Ident(name) => class
                .and_then(|class| starts.get(&format!("{class}.{name}")))
                .or_else(|| starts.get(name)),
            DartExpr::Field { target, field } => match &**target {
                DartExpr::Ident(class) => starts.get(&format!("{class}.{field}")),
                _ => None,
            },
            _ => None,
        };
        let Some(next) = next else {
            return at;
        };
        at = next;
    }
    at
}

/// What notes that an outer variable `name` was given another value. A local
/// of the same name is noted by that name alone.
pub(super) fn outer(name: &str) -> String {
    format!("::{name}")
}

impl Scan<'_> {
    /// The new collection of `site`, `fixed` when no program may change it.
    pub(super) fn collection(&mut self, site: usize, fixed: bool) -> Obj {
        self.things.id(Thing::Made(Made {
            site,
            nth: 0,
            older: false,
            open: false,
            kind: if fixed { Kind::Fixed } else { Kind::Other },
        }))
    }

    /// Whether Dart throws when a program changes `obj`.
    pub(super) fn is_fixed(&self, obj: Obj) -> bool {
        let mut at = obj;
        loop {
            match self.things.get(at) {
                Thing::Made(made) => return at == obj && made.kind == Kind::Fixed,
                Thing::Part(of, Part::Field(name)) if *self.things.get(*of) == Thing::World => {
                    let start = self.project.constants.0.get(&**name);
                    let holds = start.is_some_and(|start| at == obj || *start == Start::Constant);
                    return holds && !self.rebound.contains(&outer(name));
                }
                Thing::Part(of, _) => at = *of,
                _ => return false,
            }
        }
    }

    /// `given`, and the constant collections that the parameters it says
    /// nothing of start as.
    pub(super) fn with_defaults<'g>(
        &mut self,
        params: &[DartParam],
        given: &'g Given,
    ) -> Cow<'g, Given> {
        let constant = |param: &DartParam| param.default.as_ref().is_some_and(is_constant);
        if !params.iter().any(constant) {
            return Cow::Borrowed(given);
        }
        let mut given = given.clone();
        for (index, param) in params.iter().enumerate() {
            let slot = slot_of(params, index);
            if given.found(&slot).is_some() {
                continue;
            }
            let label = match slot {
                Slot::Named(name) => Some(name),
                _ => None,
            };
            let default = param
                .default
                .as_ref()
                .filter(|default| is_constant(default));
            let held = default.map(|default| {
                let site = self.things.site(default);
                self.collection(site, true)
            });
            given.args.push((label, held.into_iter().collect()));
        }
        Cow::Owned(given)
    }
}

/// Whether `expr` is a constant collection literal.
pub(super) fn is_constant(expr: &DartExpr) -> bool {
    matches!(
        expr,
        DartExpr::List(_, at, _) | DartExpr::Map(_, at, _) | DartExpr::MapElements(_, at, _)
            if at.constant
    )
}

/// Whether `callee` is `List.unmodifiable`, or the same of a set or a map.
fn is_unmodifiable(callee: &DartExpr) -> bool {
    matches!(callee, DartExpr::Field { target, field }
        if field == "unmodifiable" && matches!(&**target, DartExpr::Ident(_)))
}
