//! Row operations for match exhaustiveness and reachability.

use super::{Row, Space, OPEN_ROW, ROW};
use crate::check::Checker;

impl Checker {
    /// `matrix` and `vector` with one name for the values of their first column. A record's values are those of its
    /// constructor, so where an arm names it, `{ x: 1, .. }` is read as `P { x: 1, y: _ }`.
    pub(super) fn aligned(&self, mut matrix: Vec<Row>, vector: &[Space]) -> (Vec<Row>, Row) {
        let mut vector = vector.to_vec();
        let named = matrix
            .iter()
            .chain([&vector])
            .find_map(|row| self.named_head(row));
        if let Some((name, declared)) = named {
            let rows = matrix.iter_mut().chain([&mut vector]);
            for head in rows.filter_map(|row| row.first_mut()) {
                if let Some(slots) = record_slots(head, &declared) {
                    *head = Space::ctor(name.clone(), slots);
                }
            }
        }
        (matrix, vector)
    }

    /// The constructor that a row begins with, and its declared fields.
    fn named_head(&self, row: &Row) -> Option<(String, Vec<&str>)> {
        let Some(Space::Ctor(name, ..)) = row.first() else {
            return None;
        };
        let fields = &self.ctors.get(name)?.fields;
        let declared = fields.iter().map(|(field, _)| field.as_str()).collect();
        Some((name.clone(), declared))
    }
}

/// What a record pattern asks of each of the `declared` fields.
fn record_slots(space: &Space, declared: &[&str]) -> Option<Vec<Space>> {
    let Space::Ctor(head, args, _) = space else {
        return None;
    };
    let fields = head
        .strip_prefix(OPEN_ROW)
        .or_else(|| head.strip_prefix(ROW))?;
    let asked: Vec<_> = fields.split(',').zip(args).collect();
    let slot = |field: &&str| asked.iter().find(|(name, _)| name == field);
    Some(
        declared
            .iter()
            .map(|field| slot(field).map_or(Space::Any, |(_, slot)| (*slot).clone()))
            .collect(),
    )
}

/// The constructors heading a column's rows, first seen first.
pub(super) fn column_heads(matrix: &[Row]) -> Vec<String> {
    let mut heads: Vec<String> = Vec::new();
    for row in matrix {
        if let Some(Space::Ctor(name, ..)) = row.first()
            && !name.starts_with(OPEN_ROW)
            && !heads.contains(name)
        {
            heads.push(name.clone());
        }
    }
    heads
}

/// The rows that match constructor `name` in the first column, with its
/// slots in place of that column.
pub(super) fn specialize(matrix: &[Row], name: &str, arity: usize) -> Vec<Row> {
    matrix
        .iter()
        .filter_map(|row| {
            let (head, rest) = row.split_first()?;
            let args = match head {
                Space::Ctor(head, args, _) if head == name => args.clone(),
                Space::Ctor(head, args, _) => project_open_row(head, args, name)?,
                Space::Opaque(key, _) if key == name => Vec::new(),
                Space::Any => vec![Space::Any; arity],
                _ => return None,
            };
            Some([args.as_slice(), rest].concat())
        })
        .collect()
}

/// An earlier open row covers extensions of its fields. Reorder its slots
/// into the target field order, filling unconstrained fields with wildcards.
pub(super) fn project_open_row(head: &str, slots: &[Space], target: &str) -> Option<Row> {
    let fields = head.strip_prefix(OPEN_ROW)?;
    let target = target
        .strip_prefix(OPEN_ROW)
        .or_else(|| target.strip_prefix(ROW))?;
    let names: Vec<_> = target.split(',').filter(|name| !name.is_empty()).collect();
    let mut projected = vec![Space::Any; names.len()];
    for (field, slot) in fields.split(',').zip(slots) {
        let index = names.binary_search(&field).ok()?;
        *projected.get_mut(index)? = slot.clone();
    }
    Some(projected)
}

/// Each row headed by an or-pattern as one row per alternative, in order:
/// `A | B => body` is the rows `A` and `B` ([PATTERN-OR-EXHAUSTIVE]).
pub(super) fn expand(matrix: &[Row]) -> Vec<Row> {
    matrix
        .iter()
        .flat_map(|row| match row.split_first() {
            Some((Space::Or(alternatives), rest)) => expand(
                &alternatives
                    .iter()
                    .map(|alternative| prepend(alternative.clone(), rest.to_vec()))
                    .collect::<Vec<_>>(),
            ),
            _ => vec![row.clone()],
        })
        .collect()
}

/// One check per alternative of every or-pattern in `space`, outermost first:
/// the space with that or-pattern narrowed to the alternative, the spaces it
/// narrows to at each earlier alternative (which the check counts as earlier
/// rows), and the alternative alone, for the diagnostic.
pub(super) fn alternative_checks(space: &Space) -> Vec<(Space, Vec<Space>, Space)> {
    match space {
        Space::Or(alternatives) => alternatives
            .iter()
            .enumerate()
            .flat_map(|(index, alternative)| {
                let earlier: Vec<Space> = alternatives.iter().take(index).cloned().collect();
                let own = (alternative.clone(), earlier.clone(), alternative.clone());
                let nested = alternative_checks(alternative).into_iter().map(
                    move |(vector, mut before, shown)| {
                        before.extend(earlier.iter().cloned());
                        (vector, before, shown)
                    },
                );
                std::iter::once(own).chain(nested).collect::<Vec<_>>()
            })
            .collect(),
        Space::Ctor(name, args, slot_kind) => args
            .iter()
            .enumerate()
            .flat_map(|(column, arg)| {
                alternative_checks(arg)
                    .into_iter()
                    .map(move |(vector, before, shown)| {
                        let with = |slot: Space| {
                            let mut slots = args.clone();
                            if let Some(target) = slots.get_mut(column) {
                                *target = slot;
                            }
                            Space::Ctor(name.clone(), slots, *slot_kind)
                        };
                        (with(vector), before.into_iter().map(with).collect(), shown)
                    })
            })
            .collect(),
        Space::Any | Space::Opaque(..) => Vec::new(),
    }
}

/// The rows whose first column matches anything, without that column.
pub(super) fn default_rows(matrix: &[Row]) -> Vec<Row> {
    matrix
        .iter()
        .filter_map(|row| match row.split_first() {
            Some((Space::Any, rest)) => Some(rest.to_vec()),
            _ => None,
        })
        .collect()
}

/// `name` applied to the first `arity` spaces of a witness, then the rest.
pub(super) fn rebuild(name: &str, arity: usize, witness: &[Space]) -> Row {
    let split = arity.min(witness.len());
    let (args, rest) = witness.split_at(split);
    prepend(Space::ctor(name.to_owned(), args.to_vec()), rest.to_vec())
}

pub(super) fn prepend(head: Space, rest: Row) -> Row {
    let mut row = Vec::with_capacity(rest.len() + 1);
    row.push(head);
    row.extend(rest);
    row
}
