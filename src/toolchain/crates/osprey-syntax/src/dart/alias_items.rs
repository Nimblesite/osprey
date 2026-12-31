//! The type of the items a collection starts with, when its type is not
//! written: `{'a': Box()}` holds boxes, and so does `names.map((n) => Box(n))`
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_scan::Scan;
use super::alias_types::{item_type, plain, with_item, STEPS};
use super::ast::{DartArg, DartExpr, DartFnBody, DartType};
use super::collection_writes::named;
use super::fresh_cascade::first_read;
use super::lower::{dart_type_string, superclass_name};

/// A map whose values have the type `value`.
pub(super) fn map_of(value: Option<DartType>) -> DartType {
    let mut map = with_item("Map", value);
    if let DartType::Named { args, .. } = &mut map
        && !args.is_empty()
    {
        args.insert(0, plain("Object"));
    }
    map
}

/// The types `method` of a collection of type `owner` gives the parameters of
/// its argument `index`, where they are known.
fn callback_types(owner: &DartType, method: &str, index: usize) -> Vec<DartType> {
    let args = match owner.non_nullable() {
        DartType::Named { args, .. } => args.as_slice(),
        _ => &[],
    };
    let item = item_type(owner);
    match (method, index) {
        ("forEach" | "removeWhere" | "updateAll", 0) if args.len() == 2 => args.to_vec(),
        ("update", 1) => item.into_iter().collect(),
        ("sort" | "reduce", 0) => item.iter().chain(&item).cloned().collect(),
        (
            "forEach" | "map" | "expand" | "where" | "any" | "every" | "firstWhere" | "lastWhere"
            | "singleWhere" | "firstWhereOrNull" | "indexWhere" | "lastIndexWhere" | "removeWhere"
            | "retainWhere" | "takeWhile" | "skipWhile",
            0,
        ) if args.len() < 2 => item.into_iter().collect(),
        _ => Vec::new(),
    }
}

/// What `List.generate(n, (i) => …)` gives its function.
fn counted(method: &str) -> Vec<DartType> {
    let counts = method == "generate";
    counts.then(|| plain("int")).into_iter().collect()
}

impl<'p> Scan<'p> {
    /// Notes the types that `method` of the collection `target` gives the
    /// parameters its callbacks in `args` leave untyped.
    pub(super) fn type_callbacks(&mut self, target: &DartExpr, method: &str, args: &'p [DartArg]) {
        let literals = args.iter().enumerate();
        let mut literals = literals.filter_map(|(index, arg)| match &arg.value {
            DartExpr::Lambda { params, .. } => Some((index, params)),
            _ => None,
        });
        let Some((index, params)) = literals.next() else {
            return;
        };
        let types = match self.type_of(target, STEPS) {
            Some(owner) => callback_types(&owner, method, index),
            None => counted(method),
        };
        for (param, ty) in params.iter().zip(types) {
            let _known = self
                .given_types
                .insert(std::ptr::from_ref(param).addr(), ty);
        }
    }
}

impl Scan<'_> {
    /// The type of the items `List.generate(n, f)` and its like make.
    pub(super) fn made_item(&self, method: &str, args: &[DartArg], steps: u8) -> Option<DartType> {
        let value = &args.last()?.value;
        match method {
            "generate" => self.answer_type(value, steps),
            "filled" => self.type_of(value, steps),
            "of" | "from" => item_type(&self.type_of(value, steps)?),
            _ => None,
        }
    }

    /// What the function `value` answers, when it is one expression.
    pub(super) fn answer_type(&self, value: &DartExpr, steps: u8) -> Option<DartType> {
        match value {
            DartExpr::ConstructorTearOff { target, .. } => named(target).map(plain),
            DartExpr::Lambda { params, body, .. } => match body.as_ref() {
                DartFnBody::Expr(answer) => {
                    let names = params.iter().map(|param| param.name.as_str());
                    self.type_beside(answer, names, steps)
                }
                DartFnBody::Block(..) => None,
            },
            _ => None,
        }
    }

    /// The type of `expr` where `inner` names something this scan has not come
    /// to: only a constructor's object does not depend on it.
    fn type_beside<'n>(
        &self,
        expr: &DartExpr,
        inner: impl Iterator<Item = &'n str>,
        steps: u8,
    ) -> Option<DartType> {
        if first_read(expr, inner).is_none() {
            return self.type_of(expr, steps);
        }
        let DartExpr::Call { callee, .. } = expr else {
            return None;
        };
        let class = named(callee).filter(|name| self.project.index.classes.contains_key(*name));
        class.map(plain)
    }

    /// The type that every item of a literal has, `null` aside.
    pub(super) fn items_type<'e>(
        &self,
        items: impl IntoIterator<Item = &'e DartExpr>,
        steps: u8,
    ) -> Option<DartType> {
        let steps = steps.checked_sub(1)?;
        let mut shared = None;
        for item in items
            .into_iter()
            .filter(|item| !matches!(item, DartExpr::Null))
        {
            let ty = self.element_type(item, steps)?;
            shared = match shared {
                None => Some(ty),
                Some(one) => Some(self.shared_type(one, &ty)?),
            };
        }
        shared
    }

    /// The type of the items one element of a literal puts in it.
    fn element_type(&self, element: &DartExpr, steps: u8) -> Option<DartType> {
        match element {
            DartExpr::Spread { value, .. } => item_type(&self.type_of(value, steps)?),
            DartExpr::MapEntry { value, .. } => self.element_type(value, steps),
            DartExpr::CollectionIf {
                then_item,
                else_item,
                ..
            } => self.items_type(
                std::iter::once(then_item.as_ref()).chain(else_item.as_deref()),
                steps,
            ),
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } if named(item) == Some(&variable.name) => variable
                .ty
                .clone()
                .or_else(|| item_type(&self.type_of(iterable, steps)?)),
            DartExpr::CollectionFor { variable, item, .. } => {
                let item = match item.as_ref() {
                    DartExpr::MapEntry { value, .. } => value,
                    item => item,
                };
                self.type_beside(item, std::iter::once(variable.name.as_str()), steps)
            }
            DartExpr::CollectionForLoop { .. } => None,
            value => self.type_of(value, steps),
        }
    }

    /// The type both `one` and `other` are: the nearest class above both, for
    /// objects of two classes.
    fn shared_type(&self, one: DartType, other: &DartType) -> Option<DartType> {
        let (DartType::Named { name, args, pos }, DartType::Named { name: next, .. }) =
            (one.non_nullable(), other.non_nullable())
        else {
            return None;
        };
        if name != next {
            let above = self.classes_above(next);
            let mut shared = self.classes_above(name).into_iter();
            return shared.find(|class| above.contains(class)).map(plain);
        }
        if dart_type_string(&one) == dart_type_string(other) {
            return Some(one);
        }
        Some(DartType::Named {
            name: name.clone(),
            args: args.iter().map(|_| plain("Object")).collect(),
            pos: *pos,
        })
    }

    /// `name` and the project's classes it extends, nearest first.
    fn classes_above(&self, name: &str) -> Vec<&str> {
        let classes = &self.project.index.classes;
        let mut found: Vec<&str> = Vec::new();
        let mut next = classes.get(name);
        while let Some((_, class)) = next.filter(|(_, class)| !found.contains(&class.name.as_str()))
        {
            found.push(&class.name);
            next = superclass_name(class).and_then(|above| classes.get(&above));
        }
        found
    }
}
