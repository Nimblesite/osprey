//! What an in-place method makes of a collection
//! ([FLAVOR-DART-COLLECTION-WRITES]). A Dart `List`, `Set` or `Map` is a value
//! in Osprey, so `xs.insert(0, v)` is the list `xs` holds after it, built from
//! the one it held. `collection_writes` writes that back where `xs` was.
use super::ast::{DartExpr, DartType};
use super::built::{binary, call, helper, ident, list_of, member, method_call, not, spread};
use super::collection_sets::{EACH, OTHER};
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Position};

/// The fault an index or a range outside a list raises.
pub(super) const OUT_OF_RANGE: &str = "RangeError: index out of range";

/// The Dart collections with in-place methods.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    List,
    Set,
    Map,
}

/// The in-place methods of each collection. `[]=`, `length=`, `first=` and
/// `last=` are its assignments.
const METHODS: [(Kind, &[&str]); 3] = [
    (
        Kind::List,
        &[
            "add",
            "addAll",
            "clear",
            "fillRange",
            "insert",
            "insertAll",
            "remove",
            "removeAt",
            "removeLast",
            "removeRange",
            "removeWhere",
            "replaceRange",
            "retainWhere",
            "setAll",
            "setRange",
            "shuffle",
            "sort",
            "[]=",
            "length=",
            "first=",
            "last=",
        ],
    ),
    (
        Kind::Set,
        &[
            "add",
            "addAll",
            "clear",
            "remove",
            "removeAll",
            "removeWhere",
            "retainAll",
            "retainWhere",
        ],
    ),
    (
        Kind::Map,
        &[
            "addAll",
            "addEntries",
            "clear",
            "putIfAbsent",
            "remove",
            "removeWhere",
            "update",
            "updateAll",
            "[]=",
        ],
    ),
];

/// Whether some collection has an in-place method of this name.
pub(super) fn is_mutator(method: &str) -> bool {
    METHODS.iter().any(|(_, methods)| methods.contains(&method))
}

impl Kind {
    pub(super) fn of(ty: &DartType) -> Option<Self> {
        let DartType::Named { name, .. } = ty.non_nullable() else {
            return None;
        };
        match name.as_str() {
            "List" | "Float64List" | "Float32List" | "Int32List" | "Uint32List" | "Uint8List"
            | "Uint16List" | "Int64List" => Some(Self::List),
            "Set" | "HashSet" | "LinkedHashSet" => Some(Self::Set),
            "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => Some(Self::Map),
            _ => None,
        }
    }

    pub(super) fn has(self, method: &str) -> bool {
        METHODS
            .iter()
            .any(|(kind, methods)| *kind == self && methods.contains(&method))
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Set => "Set",
            Self::Map => "Map",
        }
    }

    /// The types `method` gives the parameters of the function that is its
    /// argument `index`, for a collection of type `ty`.
    pub(super) fn callback_types(self, method: &str, index: usize, ty: &DartType) -> Vec<DartType> {
        let element = element_of(ty).cloned();
        match (self, method, index) {
            (Self::Map, "removeWhere" | "updateAll", 0) => match ty.non_nullable() {
                DartType::Named { args, .. } => args.clone(),
                _ => Vec::new(),
            },
            (Self::Map, "update", 1) | (_, "removeWhere" | "retainWhere", 0) => {
                element.into_iter().collect()
            }
            (_, "sort", 0) => element
                .into_iter()
                .flat_map(|ty| [ty.clone(), ty])
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The type of `method`'s argument `index`, for a collection of type `ty`.
    pub(super) fn argument_type(
        self,
        method: &str,
        index: usize,
        ty: &DartType,
    ) -> Option<DartType> {
        let element = element_of(ty);
        match (method, index) {
            ("addAll", 0) if self == Self::Map => Some(ty.non_nullable().clone()),
            ("[]=", 1) => element.cloned(),
            _ if self == Self::Map => None,
            ("addAll" | "removeAll" | "retainAll", 0)
            | ("insertAll" | "setAll", 1)
            | ("replaceRange" | "setRange", 2) => element.cloned().map(list_of),
            ("add" | "remove" | "first=" | "last=", 0) | ("insert", 1) | ("fillRange", 2) => {
                element.cloned()
            }
            ("removeWhere" | "retainWhere" | "sort", _) => None,
            _ => Some(named_dart_type("int", Position::default())),
        }
    }

    /// The type of what a call of `method` answers. `None` when it answers
    /// nothing.
    pub(super) fn answer_type(self, method: &str, ty: &DartType) -> Option<DartType> {
        let element = element_of(ty);
        match (self, method) {
            (Self::Map, "remove") => element.map(|ty| match ty {
                DartType::Nullable(_) => ty.clone(),
                _ => DartType::Nullable(Box::new(ty.clone())),
            }),
            (Self::Map, "putIfAbsent" | "update") | (Self::List, "removeAt" | "removeLast") => {
                element.cloned()
            }
            (_, "remove") | (Self::Set, "add") => {
                Some(named_dart_type("bool", Position::default()))
            }
            _ => None,
        }
    }
}

/// What the collection type `ty` holds: its elements, or a map's values.
pub(super) fn element_of(ty: &DartType) -> Option<&DartType> {
    match ty.non_nullable() {
        DartType::Named { args, .. } => args.last(),
        _ => None,
    }
}

/// A collection before a write, under a name that is bound to it.
pub(super) struct Held<'h> {
    pub(super) kind: Kind,
    pub(super) name: &'h str,
    pub(super) ty: &'h DartType,
    pub(super) pos: Position,
}

impl Held<'_> {
    fn value(&self) -> DartExpr {
        ident(self.name)
    }

    fn length(&self) -> DartExpr {
        member(self.value(), "length")
    }

    fn element(&self) -> Option<&DartType> {
        element_of(self.ty)
    }

    /// The type of a map's keys.
    fn key(&self) -> Option<&DartType> {
        match self.ty {
            DartType::Named { args, .. } => args.first(),
            _ => None,
        }
    }

    fn entry_type(&self) -> DartType {
        let args = match self.ty {
            DartType::Named { args, .. } => args.clone(),
            _ => Vec::new(),
        };
        DartType::Named {
            name: "MapEntry".to_owned(),
            args,
            pos: self.pos,
        }
    }

    fn list(&self, items: Vec<DartExpr>) -> DartExpr {
        DartExpr::List(items, self.pos.into(), self.element().cloned().map(list_of))
    }
}

impl Lowerer<'_> {
    /// The collection `method(args)` leaves `held` as. `args` are names or
    /// literals; `None` is a method this does not support.
    pub(super) fn after_write(
        &mut self,
        held: &Held<'_>,
        method: &str,
        args: &[DartExpr],
    ) -> Option<Expr> {
        match held.kind {
            Kind::List => self
                .after_splice(held, method, args)
                .or_else(|| self.after_list_write(held, method, args)),
            Kind::Set => self.after_set_write(held, method, args),
            Kind::Map => self.after_map_write(held, method, args),
        }
    }

    /// What the call itself answers, from the collection before it. `None`
    /// when it answers nothing.
    pub(super) fn answer_of_write(
        &mut self,
        held: &Held<'_>,
        method: &str,
        args: &[DartExpr],
    ) -> Option<DartExpr> {
        let index = |at: DartExpr| DartExpr::Index {
            target: Box::new(held.value()),
            index: Box::new(at),
            pos: held.pos,
        };
        match (held.kind, method, args) {
            (Kind::List, "removeAt", [at]) | (Kind::Map, "remove", [at]) => Some(index(at.clone())),
            (Kind::List, "removeLast", []) => Some(member(held.value(), "last")),
            (Kind::List | Kind::Set, "remove", [value]) => self.holds(held, value),
            (Kind::Set, "add", [value]) => self.holds(held, value).map(not),
            _ => None,
        }
    }

    /// The writes that put `more` in place of a range of a list.
    fn after_splice(&mut self, held: &Held<'_>, method: &str, args: &[DartExpr]) -> Option<Expr> {
        let one = || DartExpr::Int(1);
        let next = |at: &DartExpr| binary("+", at.clone(), one());
        let last = || binary("-", held.length(), one());
        let (from, to, more) = match (method, args) {
            ("insert", [at, value]) => (at.clone(), at.clone(), held.list(vec![value.clone()])),
            ("insertAll", [at, more]) => (at.clone(), at.clone(), more.clone()),
            ("removeAt", [at]) => (at.clone(), next(at), held.list(Vec::new())),
            ("removeLast", []) => (last(), held.length(), held.list(Vec::new())),
            ("removeRange", [from, to]) => (from.clone(), to.clone(), held.list(Vec::new())),
            ("replaceRange", [from, to, more]) => (from.clone(), to.clone(), more.clone()),
            ("setAll", [at, more]) => {
                let end = binary("+", at.clone(), member(more.clone(), "length"));
                (at.clone(), end, more.clone())
            }
            ("setRange", [from, to, more, skip @ ..]) if skip.len() < 2 => {
                let skipped = skip.first().cloned().unwrap_or(DartExpr::Int(0));
                let count = binary("-", to.clone(), from.clone());
                let end = binary("+", skipped.clone(), count);
                let taken = method_call(more.clone(), "sublist", vec![skipped, end]);
                (from.clone(), to.clone(), taken)
            }
            ("fillRange", [from, to, value]) => {
                let count = binary("-", to.clone(), from.clone());
                let filled = method_call(ident("List"), "filled", vec![count, value.clone()]);
                (from.clone(), to.clone(), filled)
            }
            ("length=", [length]) => (length.clone(), held.length(), held.list(Vec::new())),
            ("[]=", [at, value]) => (at.clone(), next(at), held.list(vec![value.clone()])),
            ("first=", [value]) => (DartExpr::Int(0), one(), held.list(vec![value.clone()])),
            ("last=", [value]) => (last(), held.length(), held.list(vec![value.clone()])),
            _ => return None,
        };
        let parts = [held.value(), from, to, more].map(|part| self.lower_expr(&part));
        self.raises_null_check = true;
        Some(super::stdlib_methods::unwrap_result(
            positional_call("dartListSplice", parts.into()),
            OUT_OF_RANGE,
        ))
    }

    fn after_list_write(
        &mut self,
        held: &Held<'_>,
        method: &str,
        args: &[DartExpr],
    ) -> Option<Expr> {
        let after = match (method, args) {
            ("add", [value]) => held.list(vec![spread(held.value(), held.pos), value.clone()]),
            ("addAll", [more]) => {
                let parts = [held.value(), more.clone()];
                held.list(parts.map(|part| spread(part, held.pos)).into())
            }
            ("clear", []) => held.list(Vec::new()),
            ("remove", [value]) => {
                let found = self.equal_to(value, held.element(), held.pos)?;
                helper("dartListWithoutFirst", vec![held.value(), found])
            }
            ("removeWhere" | "retainWhere", [test]) => {
                self.passing(held, test, method == "retainWhere")
            }
            ("sort", [compare]) => helper("listSortBy", vec![held.value(), compare.clone()]),
            ("sort", []) => {
                let compare = self.natural_order(held.element()?, held.pos)?;
                helper("listSortBy", vec![held.value(), compare])
            }
            _ => return None,
        };
        Some(self.lower_expr(&after))
    }

    fn after_set_write(
        &mut self,
        held: &Held<'_>,
        method: &str,
        args: &[DartExpr],
    ) -> Option<Expr> {
        let both = |more: DartExpr| {
            let parts = [held.value(), more];
            held.list(parts.map(|part| spread(part, held.pos)).into())
        };
        let after = match (method, args) {
            ("add", [value]) => DartExpr::Ternary {
                cond: Box::new(self.holds(held, value)?),
                then_expr: Box::new(held.value()),
                else_expr: Box::new(both(held.list(vec![value.clone()]))),
            },
            ("addAll", [more]) => self.distinct(both(more.clone()), held.element(), held.pos)?,
            ("clear", []) => held.list(Vec::new()),
            ("remove", [value]) => {
                let found = self.equal_to(value, held.element(), held.pos)?;
                self.passing(held, &found, false)
            }
            ("removeAll" | "retainAll", [more]) => {
                let found = method_call(more.clone(), "contains", vec![ident(EACH)]);
                self.by_value(held.element()?).then_some(())?;
                let found = self.each(held, found);
                self.passing(held, &found, method == "retainAll")
            }
            ("removeWhere" | "retainWhere", [test]) => {
                self.passing(held, test, method == "retainWhere")
            }
            _ => return None,
        };
        Some(self.lower_expr(&after))
    }

    fn after_map_write(
        &mut self,
        held: &Held<'_>,
        method: &str,
        args: &[DartExpr],
    ) -> Option<Expr> {
        let map = Expr::Identifier(held.name.to_owned());
        match (method, args) {
            ("clear", []) => {
                Some(self.lower_expr(&super::constants::map_of(Vec::new(), Some(held.ty.clone()))))
            }
            ("remove", [key]) => {
                let key = self.lower_map_key(key, held.key());
                Some(positional_call("mapRemove", vec![map, key]))
            }
            ("[]=", [key, value]) => {
                let key = self.lower_map_key(key, held.key());
                let value = self.lower_held(value, held.element());
                Some(positional_call("mapSet", vec![map, key, value]))
            }
            ("addAll", [more]) => {
                let more = self.lower_expr(more);
                Some(positional_call("dartMapAddAll", vec![map, more]))
            }
            ("removeWhere", [test]) => {
                let kept = not(call(test.clone(), self.entry_arguments(held)?));
                Some(self.over_entries("dartMapWhere", held, kept))
            }
            ("updateAll", [change]) => {
                let changed = call(change.clone(), self.entry_arguments(held)?);
                Some(self.over_entries("dartMapUpdated", held, changed))
            }
            ("addEntries", [entries]) => {
                let label = self.entry_label(&held.entry_type(), held.pos)?;
                let parts = vec![held.value(), entries.clone(), label];
                Some(self.lower_expr(&helper("dartMapAddEntries", parts)))
            }
            _ => None,
        }
    }

    /// What a callback on every entry is given: the stored key as the program
    /// wrote it, and the value.
    fn entry_arguments(&self, held: &Held<'_>) -> Option<Vec<DartExpr>> {
        let key = self.map_key_value(held.key()?, ident(EACH))?;
        Some(vec![key, ident(OTHER)])
    }

    /// `function(map, (key, value) => body)` over stored keys.
    fn over_entries(&mut self, name: &str, held: &Held<'_>, body: DartExpr) -> Expr {
        let key = named_dart_type("String", held.pos);
        let params = [(EACH, Some(key)), (OTHER, held.element().cloned())];
        let each = self.function(&params, body, held.pos);
        self.lower_expr(&helper(name, vec![held.value(), each]))
    }

    /// `(each) => body` over an element.
    fn each(&mut self, held: &Held<'_>, body: DartExpr) -> DartExpr {
        self.function(&[(EACH, held.element().cloned())], body, held.pos)
    }

    /// The elements whose `test` answers `wanted`.
    fn passing(&mut self, held: &Held<'_>, test: &DartExpr, wanted: bool) -> DartExpr {
        let tested = call(test.clone(), vec![ident(EACH)]);
        let kept = self.each(held, if wanted { tested } else { not(tested) });
        helper("filterList", vec![held.value(), kept])
    }

    /// Whether `held` holds `value`.
    fn holds(&mut self, held: &Held<'_>, value: &DartExpr) -> Option<DartExpr> {
        let found = self.equal_to(value, held.element(), held.pos)?;
        Some(helper("dartListAny", vec![held.value(), found]))
    }

    /// The order `xs.sort()` puts elements of type `ty` in: their `compareTo`.
    fn natural_order(&mut self, ty: &DartType, pos: Position) -> Option<DartExpr> {
        let compared = self
            .compares_to(ty)
            .then(|| method_call(ident(EACH), "compareTo", vec![ident(OTHER)]))?;
        let params = [EACH, OTHER].map(|name| (name, Some(ty.clone())));
        Some(self.function(&params, compared, pos))
    }
}
