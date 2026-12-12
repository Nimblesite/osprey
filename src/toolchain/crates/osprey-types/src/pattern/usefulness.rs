//! Exhaustiveness and reachability over nested patterns, decided by pattern
//! usefulness (Maranget, "Warnings for pattern matching", 2007). A pattern is
//! useful against earlier rows when some value matches it and none of them;
//! an arm that is not useful is unreachable, and `_` useful against every arm
//! means some value reaches no arm — the witness shows one. Implements
//! [PATTERN-NESTED] and [TYPE-MATCH-EXHAUSTIVE].

mod failures;
mod matrix;
use matrix::{
    alternative_checks, column_heads, default_rows, expand, prepend, rebuild, specialize,
};

use super::is_result_variant;
use crate::check::Checker;
use crate::error::TypeError;
use crate::ty::names;
use osprey_ast::{Expr, MatchArm, Pattern};

/// The value space a pattern covers: everything, one constructor applied to
/// the spaces of its slots, or one value of an unbounded domain (a number,
/// string or list) that no finite set of arms covers, keyed and spelled.
#[derive(Clone)]
enum Space {
    Any,
    Ctor(String, Vec<Space>, ResultSlot),
    Opaque(String, String),
    /// An or-pattern: the union of its alternatives ([PATTERN-OR-EXHAUSTIVE]).
    Or(Vec<Space>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultSlot {
    Other,
    Omitted,
    Explicit,
}

impl Space {
    fn ctor(name: String, args: Vec<Self>) -> Self {
        Self::Ctor(name, args, ResultSlot::Other)
    }
}

/// A matrix row: one space per column.
type Row = Vec<Space>;

/// The constructor name a closed row pattern is analysed under: its fields,
/// sorted, so `{ x, y }` and `{ y, x }` are one shape.
const ROW: &str = "{";
const OPEN_ROW: &str = "..{";

/// The two list constructors the analysis reads `[…]` patterns as.
const LIST_NIL: &str = "[]";
const LIST_CONS: &str = "::";

/// Which parts of a scrutinee are erased `any`: the whole value, or the
/// payload of its `Success` or `Error` side. A checked arm over an
/// erased part tests the value's type tag, so it covers only that type
/// ([TYPE-ANY-REIFIED], [PATTERN-NESTED]).
#[derive(Clone, Copy, Default)]
pub(super) struct Erasure {
    pub(super) whole: bool,
    pub(super) success: bool,
    pub(super) error: bool,
}

impl Erasure {
    /// The erasure of a `Result` variant's payload slot.
    fn payload(self, variant: &str) -> Self {
        let erased = if variant == "Success" {
            self.success
        } else {
            self.error
        };
        Self {
            whole: erased,
            ..Self::default()
        }
    }
}

/// Whether a pattern tests a value below its top: a constructor slot or a row
/// field that is not a binding or `_`, or a checked scalar slot over an
/// erased `Result` payload.
pub(super) fn nested(pattern: &Pattern, erasure: Erasure) -> bool {
    match pattern {
        Pattern::Or(_) => true,
        Pattern::Constructor {
            name, sub_patterns, ..
        } if is_result_variant(name) && erasure.payload(name).whole => sub_patterns
            .iter()
            .any(|slot| !slot.is_irrefutable() || super::erased_type::checked_type(slot).is_some()),
        Pattern::Constructor { sub_patterns, .. } => {
            sub_patterns.iter().any(|slot| !slot.is_irrefutable())
        }
        Pattern::Structural { fields, .. } => fields.iter().any(|(_, slot)| !slot.is_irrefutable()),
        _ => false,
    }
}

impl Checker {
    /// Reject each arm earlier arms already cover, then a match some value
    /// escapes, naming one such value.
    pub(super) fn check_nested_match(&mut self, arms: &[MatchArm], erasure: Erasure) {
        let erased = erasure.whole;
        let rows: Vec<Row> = arms
            .iter()
            .map(|arm| vec![self.pattern_space(&arm.pattern, erasure)])
            .collect();
        for (index, row) in rows.iter().enumerate() {
            let earlier = rows.get(..index).unwrap_or_default();
            if self.useful_in(earlier, row, erased).is_none() {
                self.errors.push(TypeError::new(format!(
                    "This match arm can never run because earlier arms already cover every value `{}` matches. Remove it.",
                    self.render_row(row)
                )));
            } else {
                self.check_alternatives(earlier, row, erased);
            }
        }
        // A closed-domain witness names its missing constructor. Erased values always need a catch-all.
        let witness = self
            .useful_in(&rows, &[Space::Any], erased)
            .filter(|witness| erased || !matches!(witness.first(), Some(Space::Any)));
        if let Some(witness) = witness {
            let message = if erased {
                super::ERASED_CATCH_ALL.to_owned()
            } else {
                format!(
                    "This match has no arm for `{}`. Add an arm for it, or a `_` arm.",
                    self.render_row(&witness)
                )
            };
            self.errors.push(TypeError::new(message));
        }
    }

    /// Reject each alternative of a reachable arm that the earlier arms, or
    /// the earlier alternatives of the same or-pattern, already cover; the
    /// diagnostic names that alternative, not the whole arm.
    fn check_alternatives(&mut self, earlier: &[Row], row: &[Space], erased: bool) {
        let Some(space) = row.first() else {
            return;
        };
        for (vector, before, shown) in alternative_checks(space) {
            let mut rows = earlier.to_vec();
            rows.extend(before.into_iter().map(|space| vec![space]));
            if self.useful_in(&rows, &[vector], erased).is_none() {
                self.errors.push(TypeError::new(format!(
                    "The alternative `{}` can never match because earlier arms or alternatives already cover it. Remove it.",
                    self.render(&shown)
                )));
            }
        }
    }

    /// Spell a pattern as the Default pattern its space renders to.
    pub(super) fn render_pattern(&self, pattern: &Pattern) -> String {
        self.render(&self.space(pattern))
    }

    /// The value space of one pattern.
    fn space(&self, pattern: &Pattern) -> Space {
        self.pattern_space(pattern, Erasure::default())
    }

    fn pattern_space(&self, pattern: &Pattern, erasure: Erasure) -> Space {
        let erased = erasure.whole;
        let result = self
            .result_patterns
            .contains(&std::ptr::from_ref(pattern).addr());
        match pattern {
            Pattern::Binding(name) if is_result_variant(name) => {
                let slot = if result {
                    ResultSlot::Omitted
                } else {
                    ResultSlot::Other
                };
                Space::Ctor(name.clone(), vec![Space::Any], slot)
            }
            Pattern::Binding(name) if self.names_variant(name) => {
                Space::ctor(name.clone(), vec![Space::Any; self.arity(name)])
            }
            Pattern::TypeAnnotated { name, ty } if erased => {
                // An invalid annotation provides no coverage of an erased domain.
                Space::Opaque(format!("{pattern:p}"), format!("{name}: {}", ty.name))
            }
            Pattern::Wildcard | Pattern::TypeAnnotated { .. } | Pattern::Binding(_) => Space::Any,
            Pattern::Literal(literal) => literal_space(literal),
            Pattern::List { elements, rest } => self.list_space(elements, rest.is_some()),
            Pattern::Constructor {
                name,
                fields,
                sub_patterns,
            } => self.constructor_space(name, fields, sub_patterns, erasure, result),
            Pattern::Structural { .. } if erased => {
                Space::Opaque(format!("{pattern:p}"), "{ .. }".to_owned())
            }
            Pattern::Structural { fields, open } => self.row_space(fields, *open),
            // An or-pattern directly inside another is spliced in, so every
            // alternative is checked in its own context ([PATTERN-OR-EXHAUSTIVE]).
            Pattern::Or(alternatives) => Space::Or(
                alternatives
                    .iter()
                    .flat_map(
                        |alternative| match self.pattern_space(alternative, erasure) {
                            Space::Or(nested) => nested,
                            single => vec![single],
                        },
                    )
                    .collect(),
            ),
        }
    }

    /// A list as nested cells: `[a, b]` is `a :: b :: []` and `[a, ...rest]`
    /// is `a :: _`, so `[]` and `[_, ..._]` together cover every list.
    fn list_space(&self, elements: &[Pattern], open: bool) -> Space {
        let end = if open {
            Space::Any
        } else {
            Space::ctor(LIST_NIL.to_owned(), Vec::new())
        };
        elements.iter().rev().fold(end, |tail, element| {
            Space::ctor(LIST_CONS.to_owned(), vec![self.space(element), tail])
        })
    }

    /// A constructor's slots in declared order: positional slots by column,
    /// labelled ones by field, and an unwritten slot matches anything.
    fn constructor_space(
        &self,
        name: &str,
        fields: &[String],
        slots: &[Pattern],
        erasure: Erasure,
        observed_result: bool,
    ) -> Space {
        if is_result_variant(name) {
            let payload = slots.first().map_or(Space::Any, |slot| {
                self.pattern_space(slot, erasure.payload(name))
            });
            let slot = if !observed_result {
                ResultSlot::Other
            } else if fields.is_empty() && slots.is_empty() {
                ResultSlot::Omitted
            } else {
                ResultSlot::Explicit
            };
            return Space::Ctor(name.to_owned(), vec![payload], slot);
        }
        let Some(info) = self.ctors.get(name) else {
            return Space::Any;
        };
        let args = info
            .fields
            .iter()
            .enumerate()
            .map(|(column, (declared, _))| {
                let slot = if fields.is_empty() {
                    slots.get(column)
                } else {
                    fields
                        .iter()
                        .position(|field| field == declared)
                        .and_then(|index| slots.get(index))
                };
                slot.map_or(Space::Any, |slot| self.space(slot))
            })
            .collect();
        Space::ctor(name.to_owned(), args)
    }

    /// Sorted field names align structural slots regardless of their source order.
    fn row_space(&self, fields: &[(String, Pattern)], open: bool) -> Space {
        let mut sorted: Vec<&(String, Pattern)> = fields.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        let name = sorted
            .iter()
            .map(|(field, _)| field.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let args = sorted.iter().map(|(_, slot)| self.space(slot)).collect();
        let prefix = if open { OPEN_ROW } else { ROW };
        Space::ctor(format!("{prefix}{name}"), args)
    }

    fn arity(&self, name: &str) -> usize {
        self.ctors.get(name).map_or(0, |info| info.fields.len())
    }

    /// Every constructor of the type `name` belongs to, with its arity; `None`
    /// for a domain no finite set of constructors covers.
    fn signature(&self, name: &str) -> Option<Vec<(String, usize)>> {
        if name == "true" || name == "false" {
            return Some(vec![("true".to_owned(), 0), ("false".to_owned(), 0)]);
        }
        if is_result_variant(name) {
            return Some(vec![
                (names::SUCCESS.to_owned(), 1),
                (names::FAILURE.to_owned(), 1),
            ]);
        }
        if name == LIST_NIL || name == LIST_CONS {
            return Some(vec![(LIST_NIL.to_owned(), 0), (LIST_CONS.to_owned(), 2)]);
        }
        if let Some(row) = name.strip_prefix(ROW) {
            return Some(vec![(name.to_owned(), row.split(',').count())]);
        }
        let info = self.ctors.get(name)?;
        let variants = self
            .union_variants
            .get(&info.owner)
            .cloned()
            .unwrap_or_else(|| vec![name.to_owned()]);
        Some(
            variants
                .into_iter()
                .map(|v| (v.clone(), self.arity(&v)))
                .collect(),
        )
    }

    /// The witness extending `vector` that no row of `matrix` matches, or
    /// `None` when every value `vector` matches some row matches first.
    fn useful(&self, matrix: &[Row], vector: &[Space]) -> Option<Row> {
        self.useful_in(matrix, vector, false)
    }

    fn useful_in(&self, matrix: &[Row], vector: &[Space], erased: bool) -> Option<Row> {
        let expanded = expand(matrix);
        let matrix = expanded.as_slice();
        let Some((head, rest)) = vector.split_first() else {
            return matrix.is_empty().then(Vec::new);
        };
        match head {
            Space::Ctor(name, args, _) => {
                let inner = [args.as_slice(), rest].concat();
                let witness = self.useful(&specialize(matrix, name, args.len()), &inner)?;
                Some(rebuild(name, args.len(), &witness))
            }
            Space::Opaque(key, _) => {
                let witness = self.useful(&specialize(matrix, key, 0), rest)?;
                Some(prepend(Space::Any, witness))
            }
            Space::Any if erased => self
                .useful(&default_rows(matrix), rest)
                .map(|row| prepend(Space::Any, row)),
            Space::Any => self.useful_any(matrix, rest),
            Space::Or(alternatives) => alternatives.iter().find_map(|alternative| {
                self.useful_in(matrix, &prepend(alternative.clone(), rest.to_vec()), erased)
            }),
        }
    }

    /// `_` against a column: when the column names every constructor of its
    /// type, try each; otherwise a constructor it lacks (or any value of an
    /// unbounded domain) escapes wherever the rows starting with `_` let it.
    fn useful_any(&self, matrix: &[Row], rest: &[Space]) -> Option<Row> {
        let heads = column_heads(matrix);
        let signature = heads.first().and_then(|name| self.signature(name));
        let missing = signature.as_ref().map(|signature| {
            signature
                .iter()
                .find(|(name, _)| !heads.contains(name))
                .cloned()
        });
        match (signature, missing) {
            (Some(signature), Some(None)) => self.useful_each(matrix, rest, signature),
            (_, missing) => {
                let witness = self.useful(&default_rows(matrix), rest)?;
                let head = missing.flatten().map_or(Space::Any, |(name, arity)| {
                    Space::ctor(name, vec![Space::Any; arity])
                });
                Some(prepend(head, witness))
            }
        }
    }

    /// A complete column: `_` is useful exactly when it is for some
    /// constructor applied to `_`s.
    fn useful_each(
        &self,
        matrix: &[Row],
        rest: &[Space],
        signature: Vec<(String, usize)>,
    ) -> Option<Row> {
        signature.into_iter().find_map(|(name, arity)| {
            let inner = [vec![Space::Any; arity].as_slice(), rest].concat();
            let witness = self.useful(&specialize(matrix, &name, arity), &inner)?;
            Some(rebuild(&name, arity, &witness))
        })
    }

    fn render_row(&self, row: &[Space]) -> String {
        row.first()
            .map_or_else(|| "_".to_owned(), |space| self.render(space))
    }

    /// A space spelled as the Default pattern that matches it.
    fn render(&self, space: &Space) -> String {
        let (name, args) = match space {
            Space::Ctor(name, args, _) => (name, args),
            Space::Opaque(_, shown) => return shown.clone(),
            Space::Any => return "_".to_owned(),
            Space::Or(alternatives) => {
                let shown: Vec<String> = alternatives
                    .iter()
                    .map(|space| self.render(space))
                    .collect();
                return shown.join(" | ");
            }
        };
        let shown: Vec<String> = args.iter().map(|arg| self.render(arg)).collect();
        match name.as_str() {
            LIST_CONS => render_list(space, &|space| self.render(space)),
            _ if let Some(fields) = name.strip_prefix(OPEN_ROW) => {
                labelled("", fields.split(',').map(str::to_owned), &shown, true)
            }
            _ if args.is_empty() => name.clone(),
            names::SUCCESS => format!("Success {{ value: {} }}", shown.join(", ")),
            names::FAILURE => format!("Failure {{ error: {} }}", shown.join(", ")),
            _ => match name.strip_prefix(ROW) {
                Some(row) => labelled("", row.split(',').map(str::to_owned), &shown, false),
                None => self.render_ctor(name, &shown),
            },
        }
    }

    fn render_ctor(&self, name: &str, shown: &[String]) -> String {
        let declared: Vec<String> = self.ctors.get(name).map_or_else(Vec::new, |info| {
            info.fields.iter().map(|(field, _)| field.clone()).collect()
        });
        if declared
            .first()
            .is_none_or(|field| osprey_ast::is_positional_field(field))
        {
            return format!("{name}({})", shown.join(", "));
        }
        labelled(&format!("{name} "), declared.into_iter(), shown, false)
    }
}

/// A chain of list cells spelled as the list pattern it is: `[a, b]` when it
/// ends in `[]`, `[a, ..._]` when its tail is open.
fn render_list(space: &Space, render: &dyn Fn(&Space) -> String) -> String {
    let mut shown = Vec::new();
    let mut cell = space;
    loop {
        match cell {
            Space::Ctor(name, args, _) if name == LIST_CONS => {
                if let Some(head) = args.first() {
                    shown.push(render(head));
                }
                match args.get(1) {
                    Some(tail) => cell = tail,
                    None => break,
                }
            }
            Space::Ctor(name, ..) if name == LIST_NIL => break,
            _ => {
                shown.push("..._".to_owned());
                break;
            }
        }
    }
    format!("[{}]", shown.join(", "))
}

/// `Name { a: x, b: y }`, or `{ a: x }` for a bare row.
fn labelled(
    prefix: &str,
    fields: impl Iterator<Item = String>,
    shown: &[String],
    open: bool,
) -> String {
    let slots: Vec<String> = fields
        .zip(shown)
        .map(|(field, value)| format!("{field}: {value}"))
        .chain(open.then(|| "..".to_owned()))
        .collect();
    format!("{prefix}{{ {} }}", slots.join(", "))
}

fn literal_space(literal: &Expr) -> Space {
    let shown = match literal {
        Expr::Bool(value) => return Space::ctor(value.to_string(), Vec::new()),
        Expr::Integer(value) => value.to_string(),
        Expr::Float(value) => value.to_string(),
        Expr::Str(text) => format!("{text:?}"),
        _ => "_".to_owned(),
    };
    Space::Opaque(format!("{literal:?}"), shown)
}
