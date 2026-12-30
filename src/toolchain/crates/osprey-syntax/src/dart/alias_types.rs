//! What kind of value a Dart expression has, as far as its declarations say
//! ([FLAVOR-DART-COLLECTION-ALIASES]). Which code `bag.fill(xs)` runs, and
//! whether a value can be a collection at all, follow from it. A kind that is
//! not known never lets a change pass: the scan then assumes the most.
use super::alias_frames::Declared;
use super::alias_items::map_of;
use super::alias_project::Project;
use super::alias_scan::Scan;
use super::ast::{DartArg, DartExpr, DartType};
use super::collection_ops::Kind;
use super::collection_writes::named;
use super::implied_calls::{operator, unary};
use super::lower_context::named_dart_type;
use super::operators::INDEX_GET;
use osprey_ast::Position;

/// How many steps a type is looked for: a variable's initial value may read
/// another one.
pub(super) const STEPS: u8 = 12;

/// Types whose values hold nothing that changes.
const PLAIN: [&str; 16] = [
    "BigInt",
    "DateTime",
    "Duration",
    "Match",
    "Null",
    "Pattern",
    "RegExp",
    "StackTrace",
    "String",
    "Type",
    "Uri",
    "bool",
    "double",
    "int",
    "num",
    "void",
];

/// Members of a collection or a `String` that answer a plain value.
const PLAIN_MEMBERS: [(&str, &str); 15] = [
    ("length", "int"),
    ("isEmpty", "bool"),
    ("isNotEmpty", "bool"),
    ("hashCode", "int"),
    ("runtimeType", "Type"),
    ("contains", "bool"),
    ("containsKey", "bool"),
    ("containsValue", "bool"),
    ("indexOf", "int"),
    ("lastIndexOf", "int"),
    ("indexWhere", "int"),
    ("any", "bool"),
    ("every", "bool"),
    ("join", "String"),
    ("toString", "String"),
];

/// Members of a number or a text that answer a plain value.
const VALUE_MEMBERS: [(&str, &str); 15] = [
    ("abs", "num"),
    ("ceil", "int"),
    ("compareTo", "int"),
    ("floor", "int"),
    ("padLeft", "String"),
    ("padRight", "String"),
    ("replaceAll", "String"),
    ("round", "int"),
    ("substring", "String"),
    ("toDouble", "double"),
    ("toInt", "int"),
    ("toLowerCase", "String"),
    ("toStringAsFixed", "String"),
    ("toUpperCase", "String"),
    ("trim", "String"),
];

/// Members that answer one item of their receiver.
pub(super) const ITEM_OF: [&str; 17] = [
    "elementAt",
    "first",
    "firstOrNull",
    "firstWhere",
    "firstWhereOrNull",
    "last",
    "lastOrNull",
    "lastWhere",
    "putIfAbsent",
    "reduce",
    "remove",
    "removeAt",
    "removeLast",
    "single",
    "singleOrNull",
    "singleWhere",
    "update",
];

/// Members that answer a new collection with the items of their receiver.
pub(super) const COPIES: [&str; 6] = [
    "toList",
    "toSet",
    "sublist",
    "union",
    "intersection",
    "difference",
];

/// Members that answer a collection which reads its receiver when it is read.
pub(super) const VIEWS: [&str; 17] = [
    "asMap",
    "cast",
    "entries",
    "expand",
    "followedBy",
    "getRange",
    "indexed",
    "keys",
    "map",
    "reversed",
    "skip",
    "skipWhile",
    "take",
    "takeWhile",
    "values",
    "where",
    "whereType",
];

/// What a value is, as far as this analysis asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    /// Holds nothing that changes.
    Plain,
    Collection,
    /// An object of a class the project declares.
    Object(String),
    Unknown,
}

pub(super) fn plain(name: &str) -> DartType {
    named_dart_type(name, Position::default())
}

pub(super) fn with_item(collection: &str, item: Option<DartType>) -> DartType {
    DartType::Named {
        name: collection.to_owned(),
        args: item.into_iter().collect(),
        pos: Position::default(),
    }
}

/// The type of the items of a collection of type `ty`.
pub(super) fn item_type(ty: &DartType) -> Option<DartType> {
    match ty.non_nullable() {
        DartType::Named { name, args, .. } => match Kind::of(ty) {
            Some(Kind::Map) => args.get(1).cloned(),
            Some(_) => args.first().cloned(),
            None => args.first().filter(|_| name == "Iterable").cloned(),
        },
        _ => None,
    }
}

/// The operators that answer a truth value.
const TESTS: [&str; 8] = ["&&", "||", "==", "!=", "<", ">", "<=", ">="];

const ENTRY: &str = "MapEntry";

/// The type of the entries of a map of type `map`.
fn entry_of(map: &DartType) -> Option<DartType> {
    match map.non_nullable() {
        DartType::Named { args, pos, .. } if args.len() == 2 => Some(DartType::Named {
            name: ENTRY.to_owned(),
            args: args.clone(),
            pos: *pos,
        }),
        _ => None,
    }
}

/// The type of `value` of a map's entry of type `entry`.
fn entry_value(entry: &DartType) -> Option<DartType> {
    match entry.non_nullable() {
        DartType::Named { name, args, .. } if name == ENTRY => args.get(1).cloned(),
        _ => None,
    }
}

impl Project<'_> {
    pub(super) fn value_of_type(&self, ty: Option<&DartType>) -> Value {
        let Some(DartType::Named { name, .. }) = ty.map(DartType::non_nullable) else {
            return Value::Unknown;
        };
        match name.as_str() {
            plain if PLAIN.contains(&plain) || self.index.enum_members.contains_key(plain) => {
                Value::Plain
            }
            "Iterable" => Value::Collection,
            _ if ty.and_then(Kind::of).is_some() => Value::Collection,
            class if self.index.shared_class_names.contains(class) => Value::Unknown,
            class if self.index.classes.contains_key(class) => Value::Object(class.to_owned()),
            _ => Value::Unknown,
        }
    }
}

impl Scan<'_> {
    pub(super) fn value_of(&self, expr: &DartExpr) -> Value {
        self.value_of_type(self.type_of(expr, STEPS).as_ref())
    }

    pub(super) fn value_of_type(&self, ty: Option<&DartType>) -> Value {
        self.project.value_of_type(ty)
    }

    pub(super) fn type_of(&self, expr: &DartExpr, steps: u8) -> Option<DartType> {
        let steps = steps.checked_sub(1)?;
        match expr {
            DartExpr::Str(_) | DartExpr::Interpolated(_) => Some(plain("String")),
            DartExpr::Int(_) => Some(plain("int")),
            DartExpr::Float(_) => Some(plain("double")),
            DartExpr::Bool(_) | DartExpr::Is { .. } => Some(plain("bool")),
            DartExpr::RuntimeType { .. } => Some(plain("Type")),
            DartExpr::List(items, _, ty) => ty
                .clone()
                .or_else(|| Some(with_item("List", self.items_type(items, steps)))),
            DartExpr::Map(entries, _, ty) => ty.clone().or_else(|| {
                let values = entries.iter().map(|(_, value)| value);
                Some(map_of(self.items_type(values, steps)))
            }),
            DartExpr::MapElements(entries, _, ty) => ty
                .clone()
                .or_else(|| Some(map_of(self.items_type(entries, steps)))),
            DartExpr::Ident(name) => self.name_type(name, steps),
            DartExpr::CascadeReceiver(_) => {
                let (_, _, receiver) = self.receivers.last()?;
                self.type_of(receiver, steps)
            }
            DartExpr::Cast { ty, .. } => Some(ty.clone()),
            DartExpr::NullCheck(inner, _)
            | DartExpr::Cascade { target: inner, .. }
            | DartExpr::Assign { value: inner, .. } => self.type_of(inner, steps),
            DartExpr::Ternary {
                then_expr: one,
                else_expr: other,
                ..
            } => self.either(one, other, steps),
            DartExpr::Binary {
                op, left, right, ..
            } if op == "??" => self.either(left, right, steps),
            DartExpr::Binary { .. } | DartExpr::Unary { .. } | DartExpr::Index { .. } => {
                self.type_by_operator(expr, steps)
            }
            DartExpr::Field { target, field } => self.member_type(target, field, steps),
            DartExpr::Call { callee, args, .. } => self.call_type(callee, args, steps),
            _ => None,
        }
    }

    /// The type of `expr`, which an operator answers.
    fn type_by_operator(&self, expr: &DartExpr, steps: u8) -> Option<DartType> {
        let (on, method) = match expr {
            DartExpr::Binary { op, .. } if TESTS.contains(&op.as_str()) => {
                return Some(plain("bool"))
            }
            DartExpr::Binary { op, left, .. } => (left, operator(op)),
            DartExpr::Unary { op, operand } => (operand, unary(op).map(str::to_owned)),
            DartExpr::Index { target, .. } => (target, Some(INDEX_GET.to_owned())),
            _ => return None,
        };
        let ty = self.type_of(on, steps);
        match self.value_of_type(ty.as_ref()) {
            Value::Object(class) if method.is_some() => self.method_type(&class, &method?),
            _ if matches!(expr, DartExpr::Index { .. }) => item_type(&ty?),
            _ => ty,
        }
    }

    fn either(&self, one: &DartExpr, other: &DartExpr, steps: u8) -> Option<DartType> {
        match one {
            DartExpr::Null => self.type_of(other, steps),
            _ => self
                .type_of(one, steps)
                .or_else(|| self.type_of(other, steps)),
        }
    }

    pub(super) fn name_type(&self, name: &str, steps: u8) -> Option<DartType> {
        if let Some(known) = self.stands_for.get(name) {
            return known.ty.clone();
        }
        if let Some(declared) = self.declaration(name) {
            return self
                .narrowed_type(declared)
                .or_else(|| self.declared_type(declared, steps));
        }
        self.class_member_type(name, steps)
            .or_else(|| self.project.index.top_var_types.get(name).cloned())
    }

    fn declared_type(&self, declared: Declared<'_>, steps: u8) -> Option<DartType> {
        match declared {
            Declared::Param(param) => self.param_type(param).cloned(),
            Declared::Var(var) => var
                .ty
                .clone()
                .or_else(|| self.type_of(var.init.as_ref()?, steps)),
            Declared::Each(param, items) => param
                .ty
                .clone()
                .or_else(|| item_type(&self.type_of(items, steps)?)),
            Declared::Index => Some(plain("int")),
            Declared::Catch(clause) => clause.on.clone(),
            Declared::Stack => Some(plain("StackTrace")),
        }
    }

    fn class_member_type(&self, name: &str, steps: u8) -> Option<DartType> {
        let class = self.class?;
        match name {
            "this" => Some(plain(&class.name)),
            "runtimeType" => Some(plain("Type")),
            "hashCode" => Some(plain("int")),
            _ => self.declared_member(&plain(&class.name), name, steps),
        }
    }

    /// The type of `param`: declared, given by a collection, or of the field it
    /// fills.
    pub(super) fn param_type<'t>(
        &'t self,
        param: &'t super::ast::DartParam,
    ) -> Option<&'t DartType> {
        let given = || self.given_types.get(&std::ptr::from_ref(param).addr());
        param.ty.as_ref().or_else(given).or_else(|| {
            let class = self.class.filter(|_| param.initializes_field())?;
            let mut fields = class.fields.iter();
            fields.find(|field| field.name == param.name)?.ty.as_ref()
        })
    }

    /// The type of the field or getter `name` of an object of type `owner`.
    pub(super) fn declared_member(
        &self,
        owner: &DartType,
        name: &str,
        steps: u8,
    ) -> Option<DartType> {
        if let Some(ty) = self.project.index.instance_member_type(owner, name) {
            return Some(ty);
        }
        let DartType::Named { name: class, .. } = owner.non_nullable() else {
            return None;
        };
        self.project.kin(class).iter().find_map(|class| {
            let (_, class) = self.project.index.classes.get(class)?;
            let field = class.fields.iter().find(|field| field.name == name);
            let getter = || {
                let mut methods = class.methods.iter();
                let getter = methods.find(|method| method.is_getter && method.name == name);
                getter?.return_type.clone()
            };
            match field {
                Some(field) => field
                    .ty
                    .clone()
                    .or_else(|| self.type_of(field.init.as_ref()?, steps)),
                None => getter(),
            }
        })
    }

    fn member_type(&self, target: &DartExpr, member: &str, steps: u8) -> Option<DartType> {
        if let Some(owner) = self.static_owner(target) {
            if self.project.index.enum_members.contains_key(owner) {
                return Some(plain(owner));
            }
            return self.declared_member(&plain(owner), member, steps);
        }
        let owner = self.type_of(target, steps);
        if let Some(ty) = owner.as_ref()
            && let Some(found) = self.declared_member(ty.non_nullable(), member, steps)
        {
            return Some(found);
        }
        self.library_member(owner.as_ref(), member)
    }

    /// The type a member of a collection answers.
    fn library_member(&self, owner: Option<&DartType>, member: &str) -> Option<DartType> {
        if matches!(self.value_of_type(owner), Value::Object(_)) {
            return None;
        }
        let of_value: &[_] = match self.value_of_type(owner) {
            Value::Plain => &VALUE_MEMBERS,
            _ => &[],
        };
        let mut answers = PLAIN_MEMBERS.iter().chain(of_value);
        if let Some((_, ty)) = answers.find(|(name, _)| *name == member) {
            return Some(plain(ty));
        }
        collection_member(owner?, member)
    }

    fn call_type(&self, callee: &DartExpr, args: &[DartArg], steps: u8) -> Option<DartType> {
        let index = self.project.index;
        match callee {
            DartExpr::Ident(name) => {
                if let Some(Declared::Var(var)) = self.declaration(name) {
                    return self.answer_type(var.init.as_ref()?, steps);
                }
                if index.classes.contains_key(name) {
                    return Some(plain(name));
                }
                let own = self
                    .class
                    .and_then(|class| self.method_type(&class.name, name));
                own.or_else(|| index.top_fn_returns.get(name).cloned())
            }
            DartExpr::Field { target, field } => {
                if let Some(class) = self.static_owner(target) {
                    let made = !self.project.constructors(class, Some(field)).is_empty();
                    return if made {
                        Some(plain(class))
                    } else {
                        self.method_type(class, field)
                    };
                }
                if let Some(kind @ ("List" | "Set" | "Map")) = named(target) {
                    let item = self.made_item(field, args, steps);
                    return Some(if kind == "Map" {
                        map_of(item)
                    } else {
                        with_item(kind, item)
                    });
                }
                let owner = self.type_of(target, steps);
                match self.value_of_type(owner.as_ref()) {
                    Value::Object(class) => index
                        .instance_method_return(owner?.non_nullable(), field)
                        .or_else(|| self.method_type(&class, field)),
                    _ if matches!(field.as_str(), "map" | "expand") => {
                        let made = args.first();
                        let made = made.and_then(|arg| self.answer_type(&arg.value, steps));
                        let item = match field.as_str() {
                            "expand" => made.as_ref().and_then(item_type),
                            _ => made,
                        };
                        Some(with_item("Iterable", item))
                    }
                    _ => self.library_member(owner.as_ref(), field),
                }
            }
            _ => None,
        }
    }

    fn method_type(&self, class: &str, name: &str) -> Option<DartType> {
        self.project.kin(class).iter().find_map(|class| {
            let (_, class) = self.project.index.classes.get(class)?;
            let mut methods = class.methods.iter();
            methods
                .find(|method| method.name == name)?
                .return_type
                .clone()
        })
    }

    /// The class or enum `target` names, for `Box.of` or `Box.count`.
    pub(super) fn static_owner<'t>(&self, target: &'t DartExpr) -> Option<&'t str> {
        let index = self.project.index;
        named(target).filter(|name| {
            let declared =
                index.classes.contains_key(*name) || index.enum_members.contains_key(*name);
            declared && self.declaration(name).is_none()
        })
    }
}

/// The type that a member of `owner`, a collection, answers.
fn collection_member(owner: &DartType, member: &str) -> Option<DartType> {
    let item = || item_type(owner);
    match member {
        "entries" => Some(with_item("Iterable", entry_of(owner))),
        "value" => entry_value(owner),
        "keys" | "map" | "expand" | "indexed" => Some(with_item("Iterable", None)),
        "toList" | "sublist" => Some(with_item("List", item())),
        "toSet" => Some(with_item("Set", item())),
        _ if COPIES.contains(&member) => Some(owner.clone()),
        _ if VIEWS.contains(&member) => Some(with_item("Iterable", item())),
        "remove" if Kind::of(owner) != Some(Kind::Map) => Some(plain("bool")),
        _ if ITEM_OF.contains(&member) => item(),
        _ => None,
    }
}
