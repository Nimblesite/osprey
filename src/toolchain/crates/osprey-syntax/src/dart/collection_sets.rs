//! Telling elements apart ([FLAVOR-DART-SETS]). A `Set` is a list Osprey keeps
//! without repeats, in the order its elements were added, as Dart's is. Finding
//! an element (`contains`, `indexOf`, `remove`) and leaving a repeat out both
//! ask Dart's `==`; a type whose `==` asks whether two objects are one object
//! is refused, as Osprey's values cannot say (#811).
use super::ast::{DartArg, DartExpr, DartType};
use super::built::{binary, helper, ident, list_of, map_of, method_call, not, spread};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position};

/// The binder of an element a generated function takes.
pub(super) const EACH: &str = "__dart#each";

/// The binder of the element beside it.
pub(super) const OTHER: &str = "__dart#other";

/// The type `Set<element>`, or a set of elements not said yet.
pub(super) fn set_of(element: Option<DartType>, pos: Position) -> DartType {
    DartType::Named {
        name: "Set".to_owned(),
        args: element.into_iter().collect(),
        pos,
    }
}

fn is_set(ty: &DartType) -> bool {
    matches!(ty.non_nullable(), DartType::Named { name, .. } if name == "Set")
}

/// Whether the literal `{items}` cannot hold a repeat: it has one element at
/// most, or plain literals that all differ.
fn differs(items: &[DartExpr]) -> bool {
    let plain = |item: &DartExpr| match item {
        DartExpr::Int(value) => Some(value.to_string()),
        DartExpr::Str(value) => Some(format!("{value:?}")),
        _ => None,
    };
    let one = matches!(items, [] | [_]) && !items.iter().any(super::collection_lists::is_control);
    let shown: Option<std::collections::BTreeSet<_>> = items.iter().map(plain).collect();
    one || shown.is_some_and(|shown| shown.len() == items.len())
}

impl Lowerer<'_> {
    /// The type of `Set.of(items)` or `List.from(items)`, whose elements are of
    /// the type given or the one `items` holds.
    pub(super) fn copied_collection_type(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
        args: &[DartArg],
    ) -> Option<DartType> {
        let (DartExpr::Field { target, field }, [items]) = (callee, args) else {
            return None;
        };
        let DartExpr::Ident(owner) = target.as_ref() else {
            return None;
        };
        matches!(field.as_str(), "of" | "from" | "unmodifiable").then_some(())?;
        let given = || self.expression_type_hint(&items.value);
        if owner == "Map" {
            return match type_args {
                [] => given().filter(|ty| super::map_keys::key_type(ty).is_some()),
                _ => Some(map_of(type_args.to_vec())),
            };
        }
        let element = type_args
            .first()
            .cloned()
            .or_else(|| super::stdlib_methods::list_element_of(&given()?).cloned())?;
        match owner.as_str() {
            "Set" => Some(set_of(Some(element), Position::default())),
            "List" | "Iterable" => Some(list_of(element)),
            _ => None,
        }
    }

    /// The set literal `{items}`, when `ty` says the literal is one.
    pub(super) fn lower_set_literal(
        &mut self,
        items: &[DartExpr],
        ty: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let Some(DartType::Named { args, .. }) = ty.filter(|ty| is_set(ty)) else {
            return None;
        };
        let element = args
            .first()
            .cloned()
            .or_else(|| self.literal_element(items));
        let listed = DartExpr::List(items.to_vec(), pos, element.clone().map(list_of));
        if differs(items) {
            return Some(self.lower_expr(&listed));
        }
        Some(self.lower_distinct(listed, element.as_ref(), pos))
    }

    /// The type of the elements the untyped literal of `items` holds.
    pub(super) fn literal_element(&self, items: &[DartExpr]) -> Option<DartType> {
        match items.first()? {
            DartExpr::Spread { value, .. } => match self.expression_type_hint(value)? {
                DartType::Named { args, .. } => args.into_iter().next(),
                _ => None,
            },
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => self.type_given(item, &self.each_given(variable, iterable)),
            DartExpr::CollectionForLoop { item, .. } => self.expression_type_hint(item),
            DartExpr::CollectionIf { then_item, .. } => self.expression_type_hint(then_item),
            first => {
                let others = items.iter().map(|item| self.expression_type_hint(item));
                let ty = self.expression_type_hint(first)?;
                Some(super::iterables::among(ty, others))
            }
        }
    }

    /// `items` as a set: every repeat left out, or refused.
    pub(super) fn lower_distinct(
        &mut self,
        items: DartExpr,
        element: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        match self.distinct(items, element, pos) {
            Some(distinct) => self.lower_expr(&distinct),
            None => self.unlowered("a `Set` of values of this type", pos),
        }
    }

    /// `items` with every repeat left out.
    pub(super) fn distinct(
        &mut self,
        items: DartExpr,
        element: Option<&DartType>,
        pos: Position,
    ) -> Option<DartExpr> {
        let element = element?;
        if let Some(label) = self.map_key_label(element, ident(EACH)) {
            let key = self.function(&[(EACH, Some(element.clone()))], label, pos);
            return Some(helper("dartDistinctBy", vec![items, key]));
        }
        let same = self.same(Some(element), ident(EACH), &ident(OTHER))?;
        let params = [EACH, OTHER].map(|name| (name, Some(element.clone())));
        let same = self.function(&params, same, pos);
        Some(helper("dartDistinct", vec![items, same]))
    }

    /// `(each) => each == value` over elements of type `ty`.
    pub(super) fn equal_to(
        &mut self,
        value: &DartExpr,
        ty: Option<&DartType>,
        pos: Position,
    ) -> Option<DartExpr> {
        let same = self.same(ty, ident(EACH), value)?;
        Some(self.function(&[(EACH, ty.cloned())], same, pos))
    }

    /// `left == right` for two values of type `ty`, when Osprey can tell them
    /// apart as Dart does.
    fn same(&self, ty: Option<&DartType>, left: DartExpr, right: &DartExpr) -> Option<DartExpr> {
        self.by_value(ty?)
            .then(|| binary("==", left, right.clone()))
    }

    /// Whether `==` on two values of type `ty` compares what they hold.
    pub(super) fn by_value(&self, ty: &DartType) -> bool {
        let DartType::Named { name, args, .. } = ty.non_nullable() else {
            return false;
        };
        let compared = |project: &super::hierarchy::ProjectIndex| {
            project.enum_members.contains_key(name) || project.compares_itself(name)
        };
        let scalar = matches!(
            name.as_str(),
            "int" | "double" | "num" | "bool" | "String" | "string"
        );
        args.is_empty() && (scalar || self.project.is_some_and(compared))
    }

    /// `items.indexOf(value)`, when elements can be told apart.
    pub(super) fn lower_index_of(
        &mut self,
        items: &DartExpr,
        value: &DartExpr,
        ty: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let found = self.equal_to(value, ty, pos)?;
        Some(self.lower_expr(&helper("dartListIndexOfBy", vec![items.clone(), found])))
    }

    /// `a.union(b)` and its kin on two sets.
    pub(super) fn lower_set_algebra(
        &mut self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let ty = self.expression_type_hint(target).filter(is_set)?;
        let DartType::Named { args: of, .. } = ty.non_nullable() else {
            return None;
        };
        let element = of.first();
        let [DartArg {
            name: None,
            value: other,
        }] = args
        else {
            return None;
        };
        let found = method_call(other.clone(), "contains", vec![ident(EACH)]);
        let kept = match method {
            "union" => {
                let both = [target, other].map(|side| spread(side.clone(), pos));
                let both = DartExpr::List(both.into(), pos, element.cloned().map(list_of));
                return Some(self.lower_distinct(both, element, pos));
            }
            "intersection" => found,
            "difference" => not(found),
            _ => return None,
        };
        let kept = self.function(&[(EACH, element.cloned())], kept, pos);
        Some(self.lower_expr(&helper("filterList", vec![target.clone(), kept])))
    }
}
