//! [FLAVOR-DART-MAP-KEYS] An Osprey `Map` keys its entries by a string. A Dart
//! `String` key is stored as it is, and every other key as its text (`1`,
//! `true`, `Suit.clubs`) behind [`MARK`], so `1` and `'1'` are two keys and the
//! run can tell a key's type. A key with no text of its own, an object or a
//! collection, is refused: as text, two of them would be one. `1` and `1.0` are
//! one key in Dart, so only a map of `double` keys takes a whole `double`.
use super::ast::{DartArg, DartExpr, DartInterpPart, DartType};
use super::built::{binary, helper, ident, member, method_call};
use super::collection_ops::Kind;
use super::collection_sets::EACH;
use super::collection_writes::named;
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Position};

/// What the stored text of a key that is no `String` starts with.
pub(super) const MARK: &str = "__dart#";
/// The text a `null` key is stored as.
const NULL_KEY: &str = "__dart#null";
/// A key bound to be read more than once.
const KEY: &str = "__dart#key";
/// What a key no text stands for raises when only the run knows it.
pub(super) const UNNAMED: &str = "UnimplementedError: a `Map` key that is an object, an enum value, a collection or a whole `double`, where the program does not say its type";

/// The key type of a value of type `ty`, when that is a map.
pub(super) fn key_type(ty: &DartType) -> Option<&DartType> {
    match (Kind::of(ty)?, ty.non_nullable()) {
        (Kind::Map, DartType::Named { args, .. }) => args.first(),
        _ => None,
    }
}

pub(super) fn type_arguments(ty: &DartType) -> &[DartType] {
    match ty.non_nullable() {
        DartType::Named { args, .. } => args,
        _ => &[],
    }
}

/// Whether two equal keys of type `ty` are the same value in every way. Two
/// equal numbers need not be: `1 / 0.0` is not `1 / -0.0`.
pub(super) fn one_value_each(ty: &DartType, is_enum: impl Fn(&str) -> bool) -> bool {
    match ty.non_nullable() {
        DartType::Named { name, .. } => {
            matches!(name.as_str(), "int" | "bool" | "String") || is_enum(name)
        }
        _ => false,
    }
}

impl Lowerer<'_> {
    /// `key` as the string `map` stores it under.
    pub(super) fn lower_key_of(&mut self, map: &DartExpr, key: &DartExpr) -> Expr {
        let ty = self.expression_type_hint(map);
        self.lower_map_key(key, ty.as_ref().and_then(key_type))
    }

    /// `key` as the string a map stores it under. `declared` is the map's own
    /// key type, for a key that does not tell its type.
    pub(super) fn lower_map_key(&mut self, key: &DartExpr, declared: Option<&DartType>) -> Expr {
        if matches!(key, DartExpr::Null) {
            return Expr::Str(NULL_KEY.to_owned());
        }
        let numbers = declared.is_some_and(|ty| is_number(ty.non_nullable()));
        let own = self
            .expression_type_hint(key)
            .or_else(|| matches!(key, DartExpr::Str(_)).then(string_type));
        let ty = match own {
            Some(ty) if is_number(&ty) && declared.is_some_and(is_int) => {
                return self.lower_expr(&helper("dartWholeKey", vec![key.clone()]));
            }
            Some(ty) if is_number(&ty) && !numbers => return self.key_when_run(key, numbers),
            Some(ty) if is_int(&ty) && numbers => {
                let number = method_call(key.clone(), "toDouble", Vec::new());
                return self.lower_expr(&helper("dartNumberKey", vec![number]));
            }
            Some(ty) => ty,
            None => match declared.filter(|ty| !self.is_told_when_run(ty)) {
                Some(ty) => ty.clone(),
                None => return self.key_when_run(key, numbers),
            },
        };
        if is_widget_key(&ty) && self.project.is_some() {
            let label = osprey_ast::SymbolPath::new(["flutter", "Foundation", "keyLabel"]);
            return Expr::Call {
                function: Box::new(Expr::Path(label)),
                arguments: vec![self.lower_expr(key)],
                named_arguments: Vec::new(),
            };
        }
        if matches!(ty, DartType::Nullable(_)) {
            return self.nullable_key(key, &ty, declared);
        }
        match self.map_key_label(&ty, key.clone()) {
            Some(label) => self.lower_expr(&label),
            None if self.has_no_text(&ty) => {
                let named = super::lower::dart_type_string(&ty);
                let construct = format!("a `Map` key of type `{named}`, whose values have no text of their own to be told apart by,");
                self.unlowered(&construct, super::operand_order::position_of(key))
            }
            None => self.key_when_run(key, numbers),
        }
    }

    fn nullable_key(
        &mut self,
        key: &DartExpr,
        ty: &DartType,
        declared: Option<&DartType>,
    ) -> Expr {
        let value = self.lower_expr(key);
        let ty = ty.non_nullable().clone();
        let outer = self.bindings.insert(KEY.to_owned(), Some(ty));
        let present = self.lower_map_key(&ident(KEY), declared);
        let _outer = match outer {
            Some(outer) => self.bindings.insert(KEY.to_owned(), outer),
            None => self.bindings.remove(KEY),
        };
        let some = Some(osprey_ast::Pattern::Binding(KEY.to_owned()));
        super::nullable::match_present(value, some, present, Expr::Str(NULL_KEY.to_owned()))
    }

    /// Whether the run tells which key of type `ty` a value is.
    fn is_told_when_run(&self, ty: &DartType) -> bool {
        let ty = ty.non_nullable();
        is_int(ty) || is_number(ty) || is_named(ty, &["bool", "Object", "dynamic"])
    }

    /// A key whose type only the run knows: its text, or a `throw`. `numbers`
    /// says that every key of the map is a `double`.
    fn key_when_run(&mut self, key: &DartExpr, numbers: bool) -> Expr {
        let key = self.lower_expr(key);
        if self.project.is_none() {
            return key;
        }
        self.raises_null_check = true;
        let label = if numbers {
            "dartMapNumberKey"
        } else {
            "dartMapKey"
        };
        super::nullable::checked_result(positional_call(label, vec![key]), UNNAMED, None)
    }

    /// Whether `ty` is known and none of its values has a text of its own.
    fn has_no_text(&self, ty: &DartType) -> bool {
        match ty {
            DartType::Named { name, .. } => {
                matches!(name.as_str(), "List" | "Set" | "Map" | "Iterable")
                    || self
                        .project
                        .is_some_and(|project| project.classes.contains_key(name))
            }
            _ => true,
        }
    }

    /// `key`, of type `ty`, as the string a `Map` stores it under, or a `Set`
    /// tells it apart by. `None` for a type whose values have no such text.
    pub(super) fn map_key_label(&self, ty: &DartType, key: DartExpr) -> Option<DartExpr> {
        let DartType::Named { name, args, .. } = ty else {
            return None;
        };
        let shown = matches!(name.as_str(), "int" | "bool")
            || self
                .project
                .is_some_and(|project| project.enum_members.contains_key(name));
        match name.as_str() {
            "String" | "string" => Some(key),
            "double" | "num" => Some(helper("dartNumberKey", vec![key])),
            _ => (args.is_empty() && shown).then(|| {
                let mark = DartInterpPart::Text(MARK.to_owned());
                DartExpr::Interpolated(vec![mark, DartInterpPart::Expr(key)])
            }),
        }
    }

    /// The key of type `ty` that [`Self::map_key_label`] named `label`.
    pub(super) fn map_key_value(&self, ty: &DartType, label: DartExpr) -> Option<DartExpr> {
        if let DartType::Nullable(inner) = ty {
            return Some(DartExpr::Ternary {
                cond: Box::new(is_label(label.clone(), NULL_KEY)),
                then_expr: Box::new(DartExpr::Null),
                else_expr: Box::new(self.map_key_value(inner, label)?),
            });
        }
        let DartType::Named { name, .. } = ty else {
            return None;
        };
        match name.as_str() {
            "String" | "string" => Some(label),
            "int" => Some(helper("dartMapIntKey", vec![label])),
            "double" | "num" => Some(helper("dartMapDoubleKey", vec![label])),
            "bool" => Some(is_label(label, &marked("true"))),
            "Object" | "dynamic" => Some(DartExpr::Ternary {
                cond: Box::new(helper("dartIsNamedKey", vec![label.clone()])),
                then_expr: Box::new(DartExpr::Throw(Box::new(unnamed()))),
                else_expr: Box::new(helper("dartAnyKey", vec![label])),
            }),
            _ => self.enum_key(name, &label),
        }
    }

    fn enum_key(&self, name: &str, label: &DartExpr) -> Option<DartExpr> {
        let case = |member: &String| DartExpr::Field {
            target: Box::new(ident(name)),
            field: member.clone(),
        };
        let mut cases = self.project?.enum_members.get(name)?.iter().rev();
        let last = case(cases.next()?);
        Some(cases.fold(last, |otherwise, member| DartExpr::Ternary {
            cond: Box::new(is_label(label.clone(), &marked(&format!("{name}.{member}")))),
            then_expr: Box::new(case(member)),
            else_expr: Box::new(otherwise),
        }))
    }

    /// `(stored) => key`, for a map whose stored keys are not its keys. A map
    /// that does not say its key type has `dynamic` ones.
    fn key_reader(&mut self, map: &DartExpr) -> Option<DartExpr> {
        let ty = self.expression_type_hint(map);
        let any = named_dart_type("dynamic", Position::default());
        let key = ty.as_ref().and_then(key_type).unwrap_or(&any);
        (!is_string(key)).then_some(())?;
        let read = self.map_key_value(key, ident(EACH))?;
        Some(self.function(&[(EACH, Some(string_type()))], read, Position::default()))
    }

    /// `m.keys`.
    pub(super) fn lower_map_keys(&mut self, map: &DartExpr) -> Expr {
        let reader = self.key_reader(map);
        let stored = positional_call("mapKeys", vec![self.lower_expr(map)]);
        match reader {
            Some(reader) => positional_call("mapList", vec![stored, self.lower_expr(&reader)]),
            None => stored,
        }
    }

    /// `m.entries`.
    pub(super) fn lower_map_entries(&mut self, map: &DartExpr) -> Expr {
        let reader = self.key_reader(map);
        let stored = self.lower_expr(map);
        match reader {
            Some(reader) => {
                positional_call("dartMapEntriesAs", vec![stored, self.lower_expr(&reader)])
            }
            None => positional_call("dartMapEntries", vec![stored]),
        }
    }

    /// `Map.fromEntries(entries)`.
    pub(super) fn lower_from_entries(&mut self, entries: &DartExpr, pos: Position) -> Expr {
        let entry = self
            .expression_type_hint(entries)
            .and_then(|ty| super::stdlib_methods::list_element_of(&ty).cloned());
        let label = entry
            .as_ref()
            .and_then(|entry| self.entry_label(entry, pos));
        let entries = self.lower_expr(entries);
        if let Some(label) = label {
            let label = self.lower_expr(&label);
            return positional_call(
                "dartMapAddEntries",
                vec![Expr::Map(Vec::new()), entries, label],
            );
        }
        self.raises_null_check = true;
        let made = positional_call("dartMapFromEntries", vec![entries]);
        super::nullable::checked_result(made, UNNAMED, None)
    }

    /// `(entry) => the text of its key`, for an entry of type `entry`.
    pub(super) fn entry_label(&mut self, entry: &DartType, pos: Position) -> Option<DartExpr> {
        let DartType::Named { args, .. } = entry else {
            return None;
        };
        let label = self.map_key_label(args.first()?, member(ident(EACH), "key"))?;
        Some(self.function(&[(EACH, Some(entry.clone()))], label, pos))
    }

    /// `m.map(change)`: a map of the entries `change` answers.
    pub(super) fn lower_map_transform(
        &mut self,
        map: &DartExpr,
        change: &DartExpr,
        pos: Position,
    ) -> Expr {
        let ty = self.expression_type_hint(map);
        let given = ty.as_ref().map_or(&[][..], type_arguments);
        let change = super::collection_writes::with_parameter_types(change, given);
        let entry = self.answer_type(&change, given);
        let entries = self.lower_map_entries(map);
        let change = self.lower_expr(&change);
        let made = positional_call("dartMapChanged", vec![entries, change]);
        let Some(label) = entry.and_then(|entry| self.entry_label(&entry, pos)) else {
            self.raises_null_check = true;
            let made = positional_call("dartMapFromEntries", vec![made]);
            return super::nullable::checked_result(made, UNNAMED, None);
        };
        let label = self.lower_expr(&label);
        positional_call(
            "dartMapAddEntries",
            vec![Expr::Map(Vec::new()), made, label],
        )
    }

    /// The type of `MapEntry(key, value)`.
    fn entry_type(&self, made: &DartExpr) -> Option<DartType> {
        let DartExpr::Call {
            callee,
            type_args,
            args,
            pos,
        } = made
        else {
            return None;
        };
        (named(callee) == Some("MapEntry") && !self.is_local("MapEntry")).then_some(())?;
        let hinted = |arg: &DartArg| self.expression_type_hint(&arg.value);
        let args = if type_args.is_empty() {
            args.iter().map(hinted).collect::<Option<_>>()?
        } else {
            type_args.clone()
        };
        Some(DartType::Named {
            name: "MapEntry".to_owned(),
            args,
            pos: *pos,
        })
    }

    /// The type of a call that makes a map entry, or a map of some:
    /// `MapEntry(k, v)`, `m.map(…)` and `Map.fromEntries(…)`.
    pub(super) fn entry_call_type(&self, call: &DartExpr) -> Option<DartType> {
        if let Some(entry) = self.entry_type(call) {
            return Some(entry);
        }
        let DartExpr::Call { callee, args, .. } = call else {
            return None;
        };
        let (DartExpr::Field { target, field }, [DartArg { value, .. }]) =
            (callee.as_ref(), args.as_slice())
        else {
            return None;
        };
        let entry = match field.as_str() {
            "fromEntries" if named(target) == Some("Map") => {
                super::stdlib_methods::list_element_of(&self.expression_type_hint(value)?).cloned()
            }
            "map" => {
                let ty = self.expression_type_hint(target)?;
                let _key = key_type(&ty)?;
                self.answer_type(value, type_arguments(&ty))
            }
            _ => None,
        };
        let DartType::Named { args, pos, .. } = entry? else {
            return None;
        };
        let name = "Map".to_owned();
        Some(DartType::Named { name, args, pos })
    }
}

fn is_label(label: DartExpr, shown: &str) -> DartExpr {
    binary("==", label, DartExpr::Str(shown.to_owned()))
}

/// The stored text of a key that is no `String` and reads `text`.
fn marked(text: &str) -> String {
    format!("{MARK}{text}")
}

/// `UnimplementedError(…)`, for a key the run cannot give back.
fn unnamed() -> DartExpr {
    let (class, why) = UNNAMED.split_once(": ").unwrap_or(("Exception", UNNAMED));
    helper(class, vec![DartExpr::Str(why.to_owned())])
}

fn string_type() -> DartType {
    named_dart_type("String", Position::default())
}

pub(super) fn is_string(ty: &DartType) -> bool {
    is_named(ty, &["String"])
}

/// Whether Osprey keeps a value of type `ty` as a `float`.
fn is_number(ty: &DartType) -> bool {
    is_named(ty, &["double", "num"])
}

fn is_int(ty: &DartType) -> bool {
    is_named(ty, &["int"])
}

fn is_named(ty: &DartType, names: &[&str]) -> bool {
    matches!(ty, DartType::Named { name, .. } if names.contains(&name.as_str()))
}

/// Whether `ty` is one of Flutter's `Key`s, which Flosprey names itself.
fn is_widget_key(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, .. } if matches!(
        name.as_str(),
        "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey"
    ))
}
