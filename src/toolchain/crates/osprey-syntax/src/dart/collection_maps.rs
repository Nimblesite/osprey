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
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::{Expr, MapEntry, Parameter, Position};

const ACCUMULATOR: &str = "__dart#map_accumulator";
const PART: &str = "__dart#map_part";

impl Parser {
    /// `{k: v, …}`, a map literal with control-flow elements, or an untyped
    /// `{a, b, …}` set literal.
    pub(super) fn parse_map_literal(&mut self) -> DartExpr {
        let pos = self.pos();
        self.expect(&TokenKind::LBrace, "`{`");
        if self.eat(&TokenKind::RBrace) {
            return DartExpr::Map(Vec::new());
        }
        let saved = (self.idx, self.errors.len());
        let items = self.with_map_elements(true, |parser| parser.parse_items(&TokenKind::RBrace));
        if items.first().is_some_and(|first| !is_map_item(first)) {
            self.idx = saved.0;
            self.errors.truncate(saved.1);
            let items = self.with_map_elements(false, |p| p.parse_items(&TokenKind::RBrace));
            self.expect(&TokenKind::RBrace, "`}`");
            return DartExpr::List(items, pos, None);
        }
        self.expect(&TokenKind::RBrace, "`}`");
        if !items.iter().all(is_map_item) {
            return DartExpr::Unlowered {
                construct: "set elements in a map literal",
                pos,
            };
        }
        plain_entries(&items).map_or(DartExpr::MapElements(items, pos), DartExpr::Map)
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
        DartExpr::Map(entries) => entries
            .iter()
            .flat_map(|(key, value)| [key, value])
            .collect(),
        DartExpr::MapEntry { key, value } => vec![key, value],
        DartExpr::NamedRecord(fields) => fields.iter().map(|(_, value)| value).collect(),
        DartExpr::List(items, _, _) | DartExpr::Record(items) | DartExpr::MapElements(items, _) => {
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
/// branches, and an entry stays the one-entry map it lowers to.
fn map_part(item: &DartExpr) -> DartExpr {
    let nested = |item: &DartExpr| Box::new(map_part(item));
    match item {
        DartExpr::Spread {
            value,
            null_aware,
            pos,
        } => match null_aware {
            false => *value.clone(),
            true => DartExpr::Binary {
                op: "??".to_owned(),
                left: value.clone(),
                right: Box::new(DartExpr::Map(Vec::new())),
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

impl Lowerer<'_> {
    /// Collect the literal's maps in source order and merge them left to right.
    pub(super) fn lower_map_elements(&mut self, items: &[DartExpr], pos: Position) -> Expr {
        let parts: Vec<DartExpr> = items.iter().map(map_part).collect();
        let maps = self.lower_list_elements(&parts, pos);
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

    /// A map literal's type, and a `Map` index read's `V?`.
    pub(super) fn map_type_hint(&self, expression: &DartExpr) -> Option<DartType> {
        match expression {
            DartExpr::Map(entries) => {
                let args = entries
                    .first()
                    .and_then(|(k, v)| {
                        Some(vec![
                            self.expression_type_hint(k)?,
                            self.expression_type_hint(v)?,
                        ])
                    })
                    .unwrap_or_default();
                Some(DartType::Named {
                    name: "Map".to_owned(),
                    args,
                    pos: Position { line: 1, column: 1 },
                })
            }
            DartExpr::MapElements(_, pos) => Some(DartType::Named {
                name: "Map".to_owned(),
                args: Vec::new(),
                pos: *pos,
            }),
            DartExpr::Index { target, .. } => match self.expression_type_hint(target)? {
                DartType::Named { name, args, .. } if name == "Map" => {
                    Some(DartType::Nullable(Box::new(args.get(1)?.clone())))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// A map literal of plain `key: value` entries.
    pub(super) fn lower_map(&mut self, entries: &[(DartExpr, DartExpr)]) -> Expr {
        let mut any_null = false;
        let mut inner_kinds: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut hints: Vec<Option<DartType>> = Vec::with_capacity(entries.len());
        for (_, value) in entries {
            if matches!(value, DartExpr::Null) {
                any_null = true;
                hints.push(None);
                continue;
            }
            let hint = self.expression_type_hint(value);
            if let Some(h) = &hint {
                if matches!(h, DartType::Nullable(_)) {
                    any_null = true;
                }
                let _ = inner_kinds.insert(super::lower::dart_type_string(DartType::non_nullable(h)));
            }
            hints.push(hint);
        }
        let heterogeneous = inner_kinds.len() > 1 || inner_kinds.contains("any");
        let lowered = entries
            .iter()
            .zip(hints)
            .map(|((key, value), hint)| {
                let raw = self.lower_expr(value);
                let val = if heterogeneous {
                    upcast_map_value(raw, value, hint.as_ref(), any_null)
                } else {
                    raw
                };
                MapEntry {
                    key: self.lower_map_key(key),
                    value: val,
                }
            })
            .collect();
        Expr::Map(lowered)
    }

    /// One `key: value` entry as the one-entry map it contributes.
    pub(super) fn lower_map_entry(&mut self, key: &DartExpr, value: &DartExpr) -> Expr {
        Expr::Map(vec![MapEntry {
            key: self.lower_map_key(key),
            value: self.lower_expr(value),
        }])
    }

    /// Lower a Dart map key expression into Osprey's `string` map key.
    pub(super) fn lower_map_key(&mut self, key: &DartExpr) -> Expr {
        let hint = self.expression_type_hint(key);
        let lowered = self.lower_expr(key);
        self.coerce_map_key(lowered, hint.as_ref())
    }

    fn coerce_map_key(&self, expr: Expr, ty: Option<&DartType>) -> Expr {
        match ty {
            Some(DartType::Named { name, .. }) if name == "String" => expr,
            Some(DartType::Named { name, .. })
                if matches!(name.as_str(), "int" | "double" | "num" | "bool") =>
            {
                positional_call("toString", vec![expr])
            }
            Some(DartType::Named { name, .. })
                if self.project.is_some()
                    && matches!(
                        name.as_str(),
                        "Key"
                            | "LocalKey"
                            | "ValueKey"
                            | "GlobalKey"
                            | "UniqueKey"
                            | "ObjectKey"
                            | "GlobalObjectKey"
                    ) =>
            {
                Expr::Call {
                    function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                        "flutter",
                        "Foundation",
                        "keyLabel",
                    ]))),
                    arguments: vec![expr],
                    named_arguments: Vec::new(),
                }
            }
            Some(DartType::Nullable(inner)) if self.project.is_some() => {
                let inner_expr =
                    self.coerce_map_key(Expr::Identifier("__dart#mk".to_owned()), Some(inner));
                Expr::Match {
                    value: Box::new(expr),
                    arms: vec![
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Constructor {
                                name: "Success".to_owned(),
                                fields: vec!["value".to_owned()],
                                sub_patterns: vec![osprey_ast::Pattern::Binding(
                                    "__dart#mk".to_owned(),
                                )],
                            },
                            body: inner_expr,
                        },
                        osprey_ast::MatchArm {
                            pattern: osprey_ast::Pattern::Wildcard,
                            body: Expr::Str("__dart#null".to_owned()),
                        },
                    ],
                }
            }
            _ if self.project.is_some() => positional_call("dartMapKey", vec![expr]),
            _ => expr,
        }
    }
}

fn upcast_map_value(
    raw: Expr,
    source: &DartExpr,
    hint: Option<&DartType>,
    any_null: bool,
) -> Expr {
    let as_any = |val: Expr| Expr::Block {
        statements: vec![osprey_ast::Stmt::Let {
            name: "__dart#mv".to_owned(),
            mutable: false,
            ty: Some(osprey_ast::TypeExpr::named("any")),
            value: val,
            doc: None,
            position: None,
        }],
        value: Some(Box::new(Expr::Identifier("__dart#mv".to_owned()))),
        position: None,
    };
    if !any_null {
        return as_any(raw);
    }
    if matches!(source, DartExpr::Null) {
        return raw;
    }
    if matches!(hint, Some(DartType::Nullable(_))) {
        return Expr::Match {
            value: Box::new(raw),
            arms: vec![
                osprey_ast::MatchArm {
                    pattern: osprey_ast::Pattern::Constructor {
                        name: "Success".to_owned(),
                        fields: vec!["value".to_owned()],
                        sub_patterns: vec![osprey_ast::Pattern::Binding("__dart#mvn".to_owned())],
                    },
                    body: super::imperative::returned(as_any(Expr::Identifier(
                        "__dart#mvn".to_owned(),
                    ))),
                },
                osprey_ast::MatchArm {
                    pattern: osprey_ast::Pattern::Wildcard,
                    body: super::nullable::null_expr(),
                },
            ],
        };
    }
    super::imperative::returned(as_any(raw))
}

fn parameter(name: &str) -> Parameter {
    Parameter {
        name: name.to_owned(),
        ty: None,
        inline_constraint: false,
    }
}
