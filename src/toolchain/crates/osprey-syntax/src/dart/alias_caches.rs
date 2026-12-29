//! Functions that keep their answers in a map they are given
//! ([FLAVOR-DART-COLLECTION-ALIASES]): `return kept[key] ??= key.length;`. What
//! one call puts there is what the next one finds or works out again, so a call
//! that does not see it still answers the same. Equal keys must be one value for
//! that: `1 / key` is not the same for the equal numbers `0.0` and `-0.0`.
use super::alias_project::{Code, Function, Project};
use super::alias_types::Value;
use super::ast::{DartArg, DartExpr, DartFnBody, DartParam, DartStmt, DartType};
use super::implied_calls::operator;
use super::local_slots::direct_children;
use super::map_keys::{key_type, one_value_each, type_arguments};

/// A top-level function that uses the map it is given for nothing else.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cache<'c> {
    function: &'c str,
    /// Which of its parameters is the map.
    map: usize,
}

impl<'c> Cache<'c> {
    pub(super) fn new(function: &'c str, map: usize) -> Self {
        Self { function, map }
    }

    /// Its function, and which of the parameters is the map.
    pub(super) fn parts(self) -> (&'c str, usize) {
        (self.function, self.map)
    }

    /// Which argument of the call of `callee` is only the map of this one.
    pub(super) fn map_of(self, callee: &DartExpr, args: &[DartArg]) -> Option<usize> {
        let is_called = matches!(callee, DartExpr::Ident(name) if name == self.function);
        let all_placed = args.iter().all(|arg| arg.name.is_none());
        (is_called && all_placed).then_some(self.map)
    }
}

impl Project<'_> {
    /// What `function` is as a cache.
    pub(super) fn cache<'f>(&self, function: &'f Function<'_>) -> Option<Cache<'f>> {
        let Code::Function(code) = &function.code else {
            return None;
        };
        if !function.owner.is_empty() || self.top_level(&function.name).len() != 1 {
            return None;
        }
        let (map, key, value) = kept(code.body.as_ref()?)?;
        let param = |name: &str| {
            let mut params = function.params.iter();
            params.position(|param| param.name == name && !param.is_named)
        };
        let (map, key_param) = (param(map)?, function.params.get(param(key)?)?);
        let ty = function.params.get(map)?.ty.as_ref()?;
        let is_enum = |name: &str| self.index.enum_members.contains_key(name);
        let same = |ty: Option<&DartType>| ty.is_some_and(|ty| one_value_each(ty, is_enum));
        let one_answer = same(key_type(ty)) && same(key_param.ty.as_ref());
        let is_plain = |ty: Option<&DartType>| self.value_of_type(ty) == Value::Plain;
        let known = one_answer && is_plain(type_arguments(ty).get(1));
        (known && self.is_worked_out(value, key_param)).then_some(Cache {
            function: &function.name,
            map,
        })
    }

    /// Whether `value` is the same each time for the same `key`.
    fn is_worked_out(&self, value: &DartExpr, key: &DartParam) -> bool {
        let is_core = |name: &str| self.members(None, name).is_empty();
        let own = match value {
            DartExpr::Ident(name) => *name == key.name,
            DartExpr::Field { field, .. } => is_core(field),
            DartExpr::Binary { op, .. } => operator(op).is_none_or(|method| is_core(&method)),
            DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Str(_)
            | DartExpr::Interpolated(_)
            | DartExpr::Call { .. }
            | DartExpr::Ternary { .. } => true,
            _ => false,
        };
        let mut parts = direct_children(value).into_iter();
        own && parts.all(|part| self.is_worked_out(part, key))
    }
}

/// The map, the key and the value of a body that is
/// `final k = key; map[k] ??= value; return map[k]!;`, which is what the parser
/// makes of `return map[key] ??= value;`.
fn kept(body: &DartFnBody) -> Option<(&str, &str, &DartExpr)> {
    let DartFnBody::Block(stmts, _) = body else {
        return None;
    };
    let mut stmts = stmts.as_slice();
    while let [DartStmt::Block(inner, _)] = stmts {
        stmts = inner;
    }
    let [DartStmt::Vars(held), DartStmt::MemberAssign {
        target, op, value, ..
    }, DartStmt::Return(Some(answer), _)] = stmts
    else {
        return None;
    };
    let place = entry(target)?;
    let key = held.iter().find(|var| var.name == place.1)?.init.as_ref()?;
    let key = super::collection_writes::named(key)?;
    let is_kept = op.as_deref() == Some("??") && entry(answer) == Some(place);
    (is_kept && place.0 != key).then_some((place.0, key, value))
}

/// The names in `map[key]`.
fn entry(expr: &DartExpr) -> Option<(&str, &str)> {
    match expr {
        DartExpr::Cast { expr: inner, .. } | DartExpr::NullCheck(inner, _) => entry(inner),
        DartExpr::Index { target, index, .. } => match (target.as_ref(), index.as_ref()) {
            (DartExpr::Ident(map), DartExpr::Ident(key)) => Some((map, key)),
            _ => None,
        },
        _ => None,
    }
}
