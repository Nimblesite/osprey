//! [FLAVOR-DART-MAP-ELEMENTS] Map literals with control-flow elements.
//!
//! A map literal's elements are list elements whose leaves are `key: value`
//! entries: `if`, `for` (both forms) and spreads nest exactly as they do in a
//! list. Each leaf lowers to a one-entry map and each spread to the spread
//! map, so the list machinery ([FLAVOR-DART-LIST-SPREAD],
//! [FLAVOR-DART-LIST-FOR-IN]) collects the literal's maps in source order and
//! `mapMerge` folds them left to right: a later entry for a key replaces an
//! earlier one, as Dart's does.
use super::ast::{DartExpr, DartType};
use super::lambda_answers::Given;
use super::lower::Lowerer;
use super::lower_context::{is_erased_type, named_dart_type};
use super::lower_expr::finish_block;
use super::lower_forms::positional_call;
use super::map_keys::{key_type, type_arguments};
use super::nullable::{null_expr, some_expr};
use super::numbers::{as_double, takes_double};
use super::parser::Parser;
use super::stdlib_methods::list_element_of;
use super::token::TokenKind;
use osprey_ast::{Expr, MapEntry, Parameter, Position, Stmt, TypeExpr};

const ACCUMULATOR: &str = "__dart#map_accumulator";
const PART: &str = "__dart#map_part";
const HELD: &str = "__dart#mvn";

impl Parser {
    /// `{k: v, …}`, a map literal with control-flow elements, or an untyped
    /// `{a, b, …}` set literal.
    pub(super) fn parse_map_literal(&mut self) -> DartExpr {
        let pos = self.pos();
        self.expect(&TokenKind::LBrace, "`{`");
        if self.eat(&TokenKind::RBrace) {
            return DartExpr::Map(Vec::new(), pos.into(), None);
        }
        let saved = (self.idx, self.errors.len());
        let items = self.with_map_elements(true, |parser| parser.parse_items(&TokenKind::RBrace));
        if items.first().is_some_and(|first| !is_map_item(first)) {
            self.idx = saved.0;
            self.errors.truncate(saved.1);
            let items = self.with_map_elements(false, |p| p.parse_items(&TokenKind::RBrace));
            self.expect(&TokenKind::RBrace, "`}`");
            let set = super::collection_sets::set_of(None, pos);
            return DartExpr::List(items, pos.into(), Some(set));
        }
        self.expect(&TokenKind::RBrace, "`}`");
        if !items.iter().all(is_map_item) {
            return DartExpr::Unlowered {
                construct: "set elements in a map literal",
                pos,
            };
        }
        plain_entries(&items).map_or(DartExpr::MapElements(items, pos.into(), None), |entries| {
            DartExpr::Map(entries, pos.into(), None)
        })
    }

    /// Parse elements with map entries enabled or disabled, restoring the
    /// enclosing literal's mode afterwards.
    pub(super) fn with_map_elements<T>(&mut self, on: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let previous = std::mem::replace(&mut self.map_elements, on);
        let value = f(self);
        self.map_elements = previous;
        value
    }

    /// A map element's leaf: `key: value`, or the bare expression when no `:`
    /// follows (a set element).
    pub(super) fn parse_map_leaf(&mut self) -> DartExpr {
        let pos = self.pos();
        let null_key = self.eat(&TokenKind::Question);
        let key = self.parse_expr();
        if !self.eat(&TokenKind::Colon) {
            return key;
        }
        let null_value = self.eat(&TokenKind::Question);
        let value = self.parse_expr();
        if null_key || null_value {
            return DartExpr::Unlowered {
                construct: "null-aware map entries",
                pos,
            };
        }
        DartExpr::MapEntry {
            key: Box::new(key),
            value: Box::new(value),
        }
    }
}

/// The expressions a list, record or map literal (or a map element or entry)
/// holds, for walkers that visit every subexpression; none for anything else.
pub(super) fn literal_children(expr: &DartExpr) -> Vec<&DartExpr> {
    match expr {
        DartExpr::Map(entries, ..) => entries
            .iter()
            .flat_map(|(key, value)| [key, value])
            .collect(),
        DartExpr::MapEntry { key, value } => vec![key, value],
        DartExpr::NamedRecord(fields) => fields.iter().map(|(_, value)| value).collect(),
        DartExpr::List(items, ..) | DartExpr::Record(items) | DartExpr::MapElements(items, ..) => {
            items.iter().collect()
        }
        _ => Vec::new(),
    }
}

/// Whether `item` is a map element: an entry, a spread, or control flow whose
/// every branch ends in one.
fn is_map_item(item: &DartExpr) -> bool {
    match item {
        DartExpr::MapEntry { .. } | DartExpr::Spread { .. } | DartExpr::Unlowered { .. } => true,
        DartExpr::CollectionIf {
            then_item,
            else_item,
            ..
        } => is_map_item(then_item) && else_item.as_deref().is_none_or(is_map_item),
        DartExpr::CollectionFor { item, .. } | DartExpr::CollectionForLoop { item, .. } => {
            is_map_item(item)
        }
        _ => false,
    }
}

/// The literal's entries when every element is a plain `key: value`.
fn plain_entries(items: &[DartExpr]) -> Option<Vec<(DartExpr, DartExpr)>> {
    items
        .iter()
        .map(|item| match item {
            DartExpr::MapEntry { key, value } => Some((*key.clone(), *value.clone())),
            _ => None,
        })
        .collect()
}

/// The list element that yields `item`'s map: a spread yields the spread map
/// (an absent one for `...?` yields an empty map), control flow rewrites its
/// branches, and an entry is a map of its own, of the literal's type `map`.
fn map_part(item: &DartExpr, map: &DartType) -> DartExpr {
    let nested = |item: &DartExpr| Box::new(map_part(item, map));
    match item {
        DartExpr::MapEntry { key, value } => {
            let entry = (*key.clone(), *value.clone());
            super::constants::map_of(vec![entry], Some(map.clone()))
        }
        DartExpr::Spread {
            value,
            null_aware,
            pos,
        } => match null_aware {
            false => *value.clone(),
            true => DartExpr::Binary {
                op: "??".to_owned(),
                left: value.clone(),
                right: Box::new(super::constants::map_of(Vec::new(), None)),
                pos: *pos,
            },
        },
        DartExpr::CollectionIf {
            condition,
            then_item,
            else_item,
            pos,
        } => DartExpr::CollectionIf {
            condition: condition.clone(),
            then_item: nested(then_item),
            else_item: else_item.as_deref().map(nested),
            pos: *pos,
        },
        DartExpr::CollectionFor {
            variable,
            iterable,
            item,
            pos,
        } => DartExpr::CollectionFor {
            variable: variable.clone(),
            iterable: iterable.clone(),
            item: nested(item),
            pos: *pos,
        },
        DartExpr::CollectionForLoop { parts, item, pos } => DartExpr::CollectionForLoop {
            parts: parts.clone(),
            item: nested(item),
            pos: *pos,
        },
        other => other.clone(),
    }
}

/// The types of one entry's key and value, where they are known.
type Sides = [Option<DartType>; 2];

/// The type of `null`.
const NULL: &str = "Null";

/// The type of a map literal whose entries have the types `sides`: with
/// `dynamic` keys when one is unknown, and without a value type when one is.
fn map_of(sides: Vec<Sides>, pos: Position) -> DartType {
    let (keys, values): (Vec<_>, Vec<_>) =
        sides.into_iter().map(|[key, value]| (key, value)).unzip();
    let some = !keys.is_empty();
    let key = among_all(keys).unwrap_or_else(|| named_dart_type("dynamic", pos));
    let args = [some.then_some(key), among_all(values)];
    DartType::Named {
        name: "Map".to_owned(),
        args: args.into_iter().flatten().collect(),
        pos,
    }
}

/// The one type of values of `types`, and `None` when one is unknown.
fn among_all(types: Vec<Option<DartType>>) -> Option<DartType> {
    among_known(&types.into_iter().collect::<Option<Vec<_>>>()?)
}

/// The one type of values of `types`: `dynamic` when one is, `Object` when
/// they differ, and nullable when one is.
fn among_known(types: &[DartType]) -> Option<DartType> {
    let is_dynamic =
        |ty: &&DartType| matches!(ty, DartType::Named { name, .. } if name == "dynamic");
    if let Some(held) = types.iter().find(is_dynamic) {
        return Some(held.clone());
    }
    let object = || named_dart_type("Object", Position::default());
    let mut present = types
        .iter()
        .map(DartType::non_nullable)
        .filter(|ty| !matches!(ty, DartType::Named { name, .. } if name == NULL));
    let one = match present.next() {
        Some(first) => {
            let spelled = super::lower::dart_type_string(first);
            let same = present.all(|ty| super::lower::dart_type_string(ty) == spelled);
            if same {
                first.clone()
            } else {
                object()
            }
        }
        None if types.is_empty() => return None,
        None => object(),
    };
    let nullable = types.iter().any(|ty| matches!(ty, DartType::Nullable(_)));
    Some(if nullable {
        DartType::Nullable(Box::new(one))
    } else {
        one
    })
}

impl Lowerer<'_> {
    /// Collect the literal's maps in source order and merge them left to right.
    pub(super) fn lower_map_elements(
        &mut self,
        items: &[DartExpr],
        pos: Position,
        ty: Option<&DartType>,
    ) -> Expr {
        let ty = ty
            .cloned()
            .unwrap_or_else(|| self.elements_type(items, pos));
        let parts: Vec<DartExpr> = items.iter().map(|item| map_part(item, &ty)).collect();
        let maps = self
            .assigning_elements(&parts, Some(&super::built::list_of(ty)), pos)
            .unwrap_or_else(|| self.lower_list_elements(&parts, pos));
        let merge = Expr::Lambda {
            parameters: vec![parameter(ACCUMULATOR), parameter(PART)],
            return_type: None,
            body: Box::new(positional_call(
                "mapMerge",
                vec![
                    Expr::Identifier(ACCUMULATOR.to_owned()),
                    Expr::Identifier(PART.to_owned()),
                ],
            )),
            position: Some(Position {
                line: pos.line,
                column: pos.column.saturating_add(3),
            }),
        };
        positional_call("foldList", vec![maps, Expr::Map(Vec::new()), merge])
    }

    /// The type of `value`, a new map without entries, which only the type
    /// written in `map` says.
    pub(super) fn empty_map_type(&self, map: &DartExpr, value: &Expr) -> Option<TypeExpr> {
        let is_empty = match value {
            Expr::Map(entries) => entries.is_empty(),
            Expr::Call {
                function,
                arguments,
                ..
            } => {
                arguments.is_empty()
                    && matches!(function.as_ref(), Expr::Identifier(name) if name == "Map")
            }
            _ => false,
        };
        let ty = is_empty.then(|| self.expression_type_hint(map)).flatten()?;
        let is_told = matches!(&ty, DartType::Named { args, .. } if args.len() == 2);
        is_told.then(|| super::synthetic_type(self.lower_type(&ty)))
    }

    /// A map literal's type, and a `Map` index read's `V?`.
    pub(super) fn map_type_hint(&self, expression: &DartExpr) -> Option<DartType> {
        match expression {
            DartExpr::Map(.., Some(ty)) | DartExpr::MapElements(.., Some(ty)) => Some(ty.clone()),
            DartExpr::Map(entries, _, None) => {
                let none = Given::new();
                let sides = entries
                    .iter()
                    .map(|(key, value)| [key, value].map(|side| self.side_type(side, &none)));
                Some(map_of(sides.collect(), Position { line: 1, column: 1 }))
            }
            DartExpr::MapElements(items, at, None) => Some(self.elements_type(items, at.pos)),
            DartExpr::Index { target, index, pos } if self.reads_untyped_map(target, index) => {
                let held = named_dart_type("dynamic", *pos);
                Some(DartType::Nullable(Box::new(held)))
            }
            DartExpr::Index { target, .. } => match self.expression_type_hint(target)? {
                DartType::Named { name, args, .. } if name == "Map" => Some(match args.get(1)? {
                    held @ DartType::Nullable(_) => held.clone(),
                    held => DartType::Nullable(Box::new(held.clone())),
                }),
                list => list_element_of(&list).cloned(),
            },
            _ => None,
        }
    }

    /// The type of an untyped map literal of `items`.
    fn elements_type(&self, items: &[DartExpr], pos: Position) -> DartType {
        let mut sides = Vec::new();
        for item in items {
            self.entry_types(item, &Given::new(), &mut sides);
        }
        map_of(sides, pos)
    }

    fn side_type(&self, side: &DartExpr, given: &Given) -> Option<DartType> {
        if matches!(side, DartExpr::Null) {
            let null = named_dart_type(NULL, Position::default());
            return Some(DartType::Nullable(Box::new(null)));
        }
        self.type_given(side, given)
    }

    /// Adds the types of each key and value `element` of a map literal holds,
    /// where each name of `given` has its type there.
    fn entry_types(&self, element: &DartExpr, given: &Given, sides: &mut Vec<Sides>) {
        match element {
            DartExpr::MapEntry { key, value } => {
                sides.push([key, value].map(|side| self.side_type(side, given)));
            }
            DartExpr::Spread { value, .. } => {
                let spread = self.type_given(value, given);
                let args = spread.as_ref().map_or(&[][..], type_arguments);
                sides.push([args.first().cloned(), args.get(1).cloned()]);
            }
            DartExpr::CollectionIf {
                then_item,
                else_item,
                ..
            } => {
                self.entry_types(then_item, given, sides);
                if let Some(item) = else_item {
                    self.entry_types(item, given, sides);
                }
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => self.entry_types(item, &self.each_given(variable, iterable, given), sides),
            DartExpr::CollectionForLoop { parts, item, .. } => {
                self.entry_types(item, &self.loop_given(parts, given), sides);
            }
            _ => sides.push([None, None]),
        }
    }

    /// A map literal of plain `key: value` entries.
    pub(super) fn lower_map(
        &mut self,
        entries: &[(DartExpr, DartExpr)],
        ty: Option<&DartType>,
    ) -> Expr {
        let doubles = takes_double(ty.and_then(|ty| type_arguments(ty).get(1)));
        let read = |(key, value): &(DartExpr, DartExpr)| {
            let widened = doubles.then(|| as_double(value)).flatten();
            (key.clone(), widened.unwrap_or_else(|| value.clone()))
        };
        let entries: Vec<_> = entries.iter().map(read).collect();
        let joined = match ty {
            Some(_) => None,
            None => self.map_type_hint(&super::constants::map_of(entries.clone(), None)),
        };
        let held = ty
            .or(joined.as_ref())
            .and_then(|ty| type_arguments(ty).get(1))
            .cloned();
        let held = held.or_else(|| self.known_among(&entries));
        let key_type = ty.or(joined.as_ref()).and_then(key_type);
        let lowered = entries
            .iter()
            .map(|(key, value)| MapEntry {
                key: self.lower_map_key(key, key_type),
                value: self.lower_held(value, held.as_ref()),
            })
            .collect::<Vec<_>>();
        match ty {
            Some(ty @ DartType::Named { pos, .. }) if lowered.is_empty() => {
                self.at_written_type("__dartMap", ty, Expr::Map(lowered), *pos)
            }
            _ => Expr::Map(lowered),
        }
    }

    /// The type of the values of `entries` where that of some is unknown: one
    /// that takes them all when those that are known differ.
    fn known_among(&self, entries: &[(DartExpr, DartExpr)]) -> Option<DartType> {
        let none = Given::new();
        let types = entries
            .iter()
            .map(|(_, value)| self.side_type(value, &none));
        among_known(&types.flatten().collect::<Vec<_>>())
            .filter(|ty| is_erased_type(ty.non_nullable()))
    }

    /// `value` as a map holds it whose values are of type `declared`. A value
    /// in an untyped map is an `any`, and a `null` in one is told by its type
    /// ([TYPE-ANY-REIFIED]).
    pub(super) fn lower_held(&mut self, value: &DartExpr, declared: Option<&DartType>) -> Expr {
        let Some(declared) = declared.filter(|ty| is_erased_type(ty.non_nullable())) else {
            return self.lower_typed_value(value, declared);
        };
        let nullable = matches!(declared, DartType::Nullable(_));
        let given = matches!(
            self.expression_type_hint(value),
            Some(DartType::Nullable(_))
        );
        let position = super::operand_order::position_of(value);
        let missing = || {
            if nullable {
                null_expr()
            } else {
                positional_call("dartHeldNull", Vec::new())
            }
        };
        if matches!(value, DartExpr::Null) {
            return missing();
        }
        let raw = self
            .lower_fallback_at(value, Some(declared))
            .unwrap_or_else(|| self.lower_expr(value));
        let present = |value: Expr| {
            let held = as_any(value, position);
            if nullable {
                some_expr(held)
            } else {
                held
            }
        };
        if given {
            let some = present(Expr::Identifier(HELD.to_owned()));
            return super::nullable::match_some(raw, HELD, some, missing());
        }
        present(raw)
    }

    /// One `key: value` entry as the one-entry map it contributes.
    pub(super) fn lower_map_entry(&mut self, key: &DartExpr, value: &DartExpr) -> Expr {
        Expr::Map(vec![MapEntry {
            key: self.lower_map_key(key, None),
            value: self.lower_expr(value),
        }])
    }
}

/// `value` as an `any`.
pub(super) fn as_any(value: Expr, position: Position) -> Expr {
    const ANY: &str = "__dart#mv";
    finish_block(
        vec![Stmt::Let {
            name: ANY.to_owned(),
            mutable: false,
            ty: Some(TypeExpr::named("any")),
            value,
            doc: None,
            position: Some(position),
        }],
        Some(Expr::Identifier(ANY.to_owned())),
        position,
    )
}

fn parameter(name: &str) -> Parameter {
    Parameter {
        name: name.to_owned(),
        ty: None,
        inline_constraint: false,
    }
}
