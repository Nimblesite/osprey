//! Who would not see a change to a collection, and how that is said
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_operands::is_operands;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{By, Cell, Place, GIVEN};
use super::collection_aliases::Shared;

/// Who would not see a change.
#[derive(Clone)]
pub(super) enum Missed {
    Name(String),
    Field(String),
    /// The caller, which cannot be told.
    Caller,
    /// The same collection, in a second place.
    Twice,
    /// Nobody: it is constant, and throws when it is changed.
    Constant,
}

impl Missed {
    fn spelled(&self) -> String {
        match self {
            Self::Name(name) if name == GIVEN => "what is given along with it".to_owned(),
            Self::Name(name) if is_operands(name) => "what stands to its left".to_owned(),
            Self::Name(name) | Self::Field(name) => format!("`{name}`"),
            Self::Caller => "the caller's collection".to_owned(),
            Self::Twice => "the other place that holds it".to_owned(),
            Self::Constant => "the program".to_owned(),
        }
    }
}

impl Missed {
    /// What they hold.
    pub(super) fn held<'a>(&'a self, at: &'a Point) -> impl Iterator<Item = Obj> + 'a {
        let named = match self {
            Self::Name(name) => at.heap.names.get(name),
            _ => None,
        };
        let is_field = move |part: &Part| matches!((self, part), (Self::Field(name), Part::Field(field)) if **name == **field);
        let cells = at.heap.cells.iter();
        let fields = cells.filter(move |((_, part), _)| is_field(part));
        let fields = fields.flat_map(|(_, held)| held.keys().copied());
        named.into_iter().flatten().copied().chain(fields)
    }
}

impl Scan<'_> {
    pub(super) fn refusal(
        &self,
        missed: &Missed,
        obj: Obj,
        place: &Place,
        by: By<'_>,
        at: &Point,
    ) -> String {
        match (by, missed) {
            (by, Missed::Constant) => constant_refusal(by, &place.cell),
            (By::Write { base, .. }, Missed::Caller) => Shared::Caller.refusal(base),
            (By::Write { base, .. }, Missed::Twice) => Shared::Twice.refusal(base),
            (By::Write { base, .. }, Missed::Name(name) | Missed::Field(name)) => {
                self.shared_with(name, obj, place, at).refusal(base)
            }
            (By::Call { function, .. }, missed) => match &place.cell {
                Cell::Field(holders, field) => {
                    self.field_refusal(function, holders, field, obj, &missed.spelled())
                }
                _ => given_refusal(function, &missed.spelled()),
            },
            (By::Other, missed) => other_refusal(&place.cell, &missed.spelled()),
        }
    }

    /// How `name`, which holds `obj` too, shares it with `place`.
    fn shared_with<'n>(&self, name: &'n str, obj: Obj, place: &Place, at: &Point) -> Shared<'n> {
        match &place.cell {
            _ if self.is_view(name, obj, at) => Shared::View(name),
            Cell::Nowhere => Shared::Answered,
            cell if place.inside && !holds_whole(cell, name, at) => Shared::Items,
            _ => Shared::Name,
        }
    }

    /// Why a call that changes what `field` holds is refused.
    fn field_refusal(
        &self,
        function: &str,
        holders: &Objs,
        field: &str,
        obj: Obj,
        other: &str,
    ) -> String {
        let site = |obj: Obj| match self.things.get(obj) {
            Thing::Made(made) => Some(made.site),
            _ => None,
        };
        let own = match self.things.get(obj) {
            Thing::Part(of, _) => holders.contains(*of),
            Thing::Made(made) => holders
                .iter()
                .any(|holder| site(*holder) == Some(made.site)),
            _ => false,
        };
        let mut classes = holders
            .iter()
            .filter_map(|holder| match self.things.get(*holder) {
                Thing::Made(made) => self.made_by.get(&made.site),
                _ => None,
            });
        match classes.next().filter(|_| !own) {
            Some(class) => given_refusal(class, other),
            None => format!(
                "`{function}` changes `{field}` in place, and {other} would not see that, as it \
                 does in Dart. Keep a copy, such as `[...{field}]`"
            ),
        }
    }

    /// Whether `name` holds a lazy collection that reads `obj`.
    fn is_view(&self, name: &str, obj: Obj, at: &Point) -> bool {
        let held = at.heap.names.get(name).into_iter().flatten();
        let sources = held.filter_map(|view| at.heap.cells.get(&(*view, Part::Source)));
        let above = at.heap.cells.above(&self.things, &Objs::from([obj]));
        sources
            .into_iter()
            .flat_map(|held| held.keys())
            .any(|source| above.contains(*source))
    }
}

/// Whether `name` holds the very collection `cell` does, not only an item.
fn holds_whole(cell: &Cell, name: &str, at: &Point) -> bool {
    let names = &at.heap.names;
    match cell {
        Cell::Name(base) => match (names.get(base), names.get(name)) {
            (Some(base), Some(held)) => !base.is_disjoint(held),
            _ => true,
        },
        _ => true,
    }
}

/// Why a function literal that changes what `cell` holds is refused once other
/// code has it.
fn other_refusal(cell: &Cell, other: &str) -> String {
    match cell {
        Cell::Name(name) | Cell::Field(_, name) => format!(
            "a function given to other code may change `{name}`, and {other} would not see that, \
             as it does in Dart. Keep a copy, such as `[...{name}]`"
        ),
        Cell::Nowhere => format!(
            "a function given to other code may change a collection, and {other} would not see \
             that, as it does in Dart. Keep a copy"
        ),
    }
}

pub(super) fn given_refusal(function: &str, other: &str) -> String {
    format!(
        "`{function}` changes a collection it is given, and {other} would not see that, as it \
         does in Dart. Give `{function}` a copy, or let it return the new collection"
    )
}

/// Why a call of `function` is refused that calls a function kept in a field or
/// a list, which changes what `function` still reads.
pub(super) fn kept_refusal(function: &str) -> String {
    format!(
        "`{function}` calls a function that something else holds. It may change a collection that \
         `{function}` still reads, and `{function}` would not see that, as it does in Dart. Give \
         `{function}` a copy, such as `[...items]`"
    )
}

/// What a message says that `by` does.
fn changing(by: By<'_>) -> String {
    match by {
        By::Write { base, .. } => format!("`{base}` changes"),
        By::Call { function, .. } => format!("`{function}` changes something"),
        By::Other => "a function given to other code changes something".to_owned(),
    }
}

/// Why a text is refused that asks a value for its text, which changes what a
/// later value reads ([FLAVOR-DART-TEXT-ORDER]).
pub(super) fn text_refusal(by: By<'_>) -> String {
    let what = changing(by);
    format!(
        "{what} that a later value of the same text reads. By Dart's specification that value \
         sees the change, and in Dart's own VM it doesn't. Put the later value in a variable \
         ahead of the text"
    )
}

/// Why a change to what lazy code still reads is refused.
pub(super) fn lazy_refusal(by: By<'_>) -> String {
    let what = changing(by);
    format!(
        "{what} while lazy code may still read it. Dart runs the function of a `map` or a \
         `where`, and the body of a `sync*`, each time an item is asked for, so it would see the \
         change. Osprey has run it already. Put `.toList()` right behind that call, or make the \
         change once its items were read"
    )
}

/// Why changing a collection that Dart does not let a program change is refused.
fn constant_refusal(by: By<'_>, cell: &Cell) -> String {
    let what = match (by, cell) {
        (By::Write { base, .. }, _) => format!("`{base}`"),
        (By::Call { function, .. }, Cell::Field(_, field)) => {
            format!("`{field}`, which `{function}` changes,")
        }
        (By::Call { function, .. }, _) => format!("what `{function}` is given and changes"),
        (By::Other, _) => "what a function given to other code changes".to_owned(),
    };
    format!(
        "{what} may be a constant or unmodifiable collection, and Dart throws `Unsupported \
         operation` when one is changed. Start from a copy, such as `[...items]`"
    )
}
