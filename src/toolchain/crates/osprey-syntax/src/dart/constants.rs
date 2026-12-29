//! Collections that Dart does not let a program change
//! ([FLAVOR-DART-CONSTANT-COLLECTIONS]): the literals of a constant expression,
//! and what `List.unmodifiable` and its like answer.
use super::alias_imports::Given;
use super::alias_resizes::made_as;
use super::alias_scan::{slot_of, Scan};
use super::alias_things::{Kind, Made, Obj, Objs, Part, Thing};
use super::ast::{DartArg, DartDecl, DartExpr, DartFile, DartParam, DartStmt, DartType};
use super::collection_writes::named;
use super::parser::Parser;
use super::token::{Token, TokenKind};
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

    /// The names a local declaration gives after `const`, `final` or `var`.
    pub(super) fn parse_after(&mut self, keyword: &Token, ty: Option<&DartType>) -> DartStmt {
        self.constant(keyword.kind == TokenKind::Const, |parser| {
            parser.parse_local_declarators(ty, keyword.pos, keyword.start)
        })
    }

    /// An operand, a literal of which is constant when what is around it is.
    pub(super) fn parse_marked(&mut self) -> DartExpr {
        let mut expr = self.parse_primary();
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
    /// A list with a fixed length.
    Sized,
    Other,
}

impl Start {
    fn of(init: &DartExpr) -> Self {
        match init {
            _ if is_constant(init) => Self::Constant,
            DartExpr::Call { callee, args, .. } => Self::made_by(callee, args),
            _ => Self::Other,
        }
    }

    fn made_by(callee: &DartExpr, args: &[DartArg]) -> Self {
        let kind = match callee {
            DartExpr::Field { target, field } => {
                named(target).map(|kind| made_as(kind, field, args))
            }
            _ => None,
        };
        match kind {
            Some(Kind::Fixed) => Self::Unmodifiable,
            Some(Kind::Sized) => Self::Sized,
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
    let next = |at: &&'e DartExpr| named_start(at, class, starts);
    let mut ends = std::iter::successors(Some(init), next).take(starts.len().saturating_add(1));
    ends.by_ref().last().unwrap_or(init)
}

/// What the outer variable that `expr`, written in `class`, names starts as.
fn named_start<'e>(
    expr: &DartExpr,
    class: Option<&str>,
    starts: &BTreeMap<String, &'e DartExpr>,
) -> Option<&'e DartExpr> {
    let of_class = |class: &str, name: &str| starts.get(&format!("{class}.{name}"));
    let found = match expr {
        DartExpr::Ident(name) => class
            .and_then(|class| of_class(class, name))
            .or_else(|| starts.get(name)),
        DartExpr::Field { target, field } => match &**target {
            DartExpr::Ident(class) => of_class(class, field),
            _ => None,
        },
        _ => None,
    };
    found.copied()
}

/// What notes that an outer variable `name` was given another value. A local
/// of the same name is noted by that name alone.
pub(super) fn outer(name: &str) -> String {
    format!("::{name}")
}

impl Scan<'_> {
    /// The new collection of `site`.
    pub(super) fn collection(&mut self, site: usize, kind: Kind) -> Obj {
        self.things.id(Thing::Made(Made {
            site,
            nth: 0,
            older: false,
            open: false,
            kind,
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
                    let holds = start.is_some_and(|start| match start {
                        Start::Constant => true,
                        Start::Unmodifiable => at == obj,
                        Start::Sized | Start::Other => false,
                    });
                    return holds && !self.rebound.contains(&outer(name));
                }
                Thing::Part(of, _) => at = *of,
                _ => return false,
            }
        }
    }

    /// Whether the outer variable `name` holds a list with a fixed length.
    pub(super) fn starts_sized(&self, name: &str) -> bool {
        let start = self.project.constants.0.get(name);
        start == Some(&Start::Sized) && !self.rebound.contains(&outer(name))
    }

    /// `given`, and the constant collections that the parameters it says
    /// nothing of start as.
    pub(super) fn with_defaults<'g>(
        &mut self,
        params: &[DartParam],
        given: &'g Given,
    ) -> Cow<'g, Given> {
        if !params.iter().any(|param| constant_default(param).is_some()) {
            return Cow::Borrowed(given);
        }
        let mut given = given.clone();
        for (index, param) in params.iter().enumerate() {
            let slot = slot_of(params, index);
            if given.found(&slot).is_none() {
                given.args.push((slot.label(), self.started(param)));
            }
        }
        Cow::Owned(given)
    }

    /// The constant collection that `param` starts as, or nothing.
    fn started(&mut self, param: &DartParam) -> Objs {
        let made = constant_default(param).map(|default| {
            let site = self.things.site(default);
            self.collection(site, Kind::Fixed)
        });
        made.into_iter().collect()
    }
}

/// What `param` starts as, when that is a constant collection.
fn constant_default(param: &DartParam) -> Option<&DartExpr> {
    param
        .default
        .as_ref()
        .filter(|default| is_constant(default))
}

/// What the collection literal `expr` makes.
pub(super) fn kind_of(expr: &DartExpr) -> Kind {
    if is_constant(expr) {
        Kind::Fixed
    } else {
        Kind::Other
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
