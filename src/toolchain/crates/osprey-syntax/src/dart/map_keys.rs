//! [FLAVOR-DART-MAP-KEYS] An Osprey `Map` keys its entries by a string, so a
//! Dart key is stored as the text that tells it apart from every other key of
//! its type (`1`, `true`, `Suit.clubs`) and is read back as the key it was. A
//! key with no such text, an object or a collection, is refused: as text, two
//! of them would be one.
use super::ast::{DartArg, DartExpr, DartFnBody, DartInterpPart, DartType};
use super::built::{binary, helper, ident, member};
use super::collection_ops::Kind;
use super::collection_sets::EACH;
use super::collection_writes::named;
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Position};

/// The text a `null` key is stored as.
const NULL_KEY: &str = "__dart#null";
/// A key bound to be read more than once.
const KEY: &str = "__dart#key";
/// What a key no text stands for raises when only the run knows it.
const UNNAMED: &str = "UnimplementedError: a `Map` key that is an object, an enum value or a collection, where the program does not say its type";

/// The key type of a value of type `ty`, when that is a map.
pub(super) fn key_type(ty: &DartType) -> Option<&DartType> {
    match (Kind::of(ty)?, ty.non_nullable()) {
        (Kind::Map, DartType::Named { args, .. }) => args.first(),
        _ => None,
    }
}

fn type_arguments(ty: &DartType) -> &[DartType] {
    match ty.non_nullable() {
        DartType::Named { args, .. } => args,
        _ => &[],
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
        let ty = self
            .expression_type_hint(key)
            .or_else(|| declared.cloned())
            .or_else(|| matches!(key, DartExpr::Str(_)).then(string_type));
        let Some(ty) = ty else {
            return self.key_when_run(key);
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
            return self.nullable_key(key, &ty);
        }
        match self.map_key_label(&ty, key.clone()) {
            Some(label) => self.lower_expr(&label),
            None if self.has_no_text(&ty) => {
                let named = super::lower::dart_type_string(&ty);
                let construct = format!("a `Map` key of type `{named}`, whose values have no text of their own to be told apart by,");
                self.unlowered(&construct, super::operand_order::position_of(key))
            }
            None => self.key_when_run(key),
        }
    }

    fn nullable_key(&mut self, key: &DartExpr, ty: &DartType) -> Expr {
        let value = self.lower_expr(key);
        let ty = ty.non_nullable().clone();
        let outer = self.bindings.insert(KEY.to_owned(), Some(ty));
        let present = self.lower_map_key(&ident(KEY), None);
        let _outer = match outer {
            Some(outer) => self.bindings.insert(KEY.to_owned(), outer),
            None => self.bindings.remove(KEY),
        };
        let some = Some(osprey_ast::Pattern::Binding(KEY.to_owned()));
        super::nullable::match_present(value, some, present, Expr::Str(NULL_KEY.to_owned()))
    }

    /// A key whose type only the run knows: its text, or a `throw`.
    fn key_when_run(&mut self, key: &DartExpr) -> Expr {
        let key = self.lower_expr(key);
        if self.project.is_none() {
            return key;
        }
        self.raises_null_check = true;
        super::nullable::checked_result(positional_call("dartMapKey", vec![key]), UNNAMED, None)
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
        let shown = matches!(name.as_str(), "int" | "double" | "num" | "bool")
            || self
                .project
                .is_some_and(|project| project.enum_members.contains_key(name));
        match name.as_str() {
            "String" | "string" => Some(key),
            _ => (args.is_empty() && shown)
                .then(|| DartExpr::Interpolated(vec![DartInterpPart::Expr(key)])),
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
            "bool" => Some(is_label(label, "true")),
            "Object" | "dynamic" => Some(helper("dartAnyKey", vec![label])),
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
            cond: Box::new(is_label(label.clone(), &format!("{name}.{member}"))),
            then_expr: Box::new(case(member)),
            else_expr: Box::new(otherwise),
        }))
    }

    /// `(stored) => key`, for a map whose stored keys are not its keys.
    fn key_reader(&mut self, map: &DartExpr) -> Option<DartExpr> {
        let ty = self.expression_type_hint(map)?;
        let key = key_type(&ty)?;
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
        let entry = self.made_entry(&change, given);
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

    /// The type of the entry `(k, v) => MapEntry(…)` makes.
    fn made_entry(&self, change: &DartExpr, given: &[DartType]) -> Option<DartType> {
        let DartExpr::Lambda { params, body, .. } = change else {
            return None;
        };
        let DartFnBody::Expr(made) = body.as_ref() else {
            return None;
        };
        let taken = params.iter().zip(given);
        let taken: Vec<_> = taken.map(|(param, ty)| (param.name.as_str(), ty)).collect();
        self.entry_type(made, &taken)
    }

    /// The type of `MapEntry(key, value)`, where `taken` types the parameters
    /// of the closure it is in.
    fn entry_type(&self, made: &DartExpr, taken: &[(&str, &DartType)]) -> Option<DartType> {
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
        let hinted = |DartArg { value, .. }: &DartArg| {
            let mut taken = taken.iter();
            match taken.find(|(name, _)| named(value) == Some(name)) {
                Some((_, ty)) => Some((*ty).clone()),
                None => self.expression_type_hint(value),
            }
        };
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
        if let Some(entry) = self.entry_type(call, &[]) {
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
                self.made_entry(value, type_arguments(&ty))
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

fn string_type() -> DartType {
    named_dart_type("String", Position::default())
}

fn is_string(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, .. } if name == "String")
}

/// Whether `ty` is one of Flutter's `Key`s, which Flosprey names itself.
fn is_widget_key(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, .. } if matches!(
        name.as_str(),
        "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey"
    ))
}
