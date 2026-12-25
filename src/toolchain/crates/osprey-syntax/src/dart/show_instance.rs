//! [FLAVOR-DART-SHOW] An object reads as the class it is of says, which may be
//! one below the class its static type names: by that class's `toString()`, or
//! as `Instance of 'C'` with that class's name.
use super::alias_types::plain;
use super::ast::{DartExpr, DartInterpPart, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::lower_runtime_type::closed_avoiding;
use super::show::{evaluated_then, interpolate};
use osprey_ast::{Expr, Position};

/// Library types that Dart shows otherwise than Osprey does.
const SHOWN_BY_DART: [&str; 9] = [
    "HashMap",
    "Iterable",
    "LinkedHashMap",
    "List",
    "Map",
    "MapEntry",
    "Set",
    "double",
    "num",
];

impl ProjectIndex {
    /// Whether an object of `class` has a `toString()` of the program's own.
    fn has_text(&self, class: &str) -> bool {
        let methods = self.inherited_methods(class);
        let mut methods = methods.iter();
        methods.any(|method| method.name == "toString" && method.params.is_empty())
    }

    /// The concrete classes below `name`.
    fn below(&self, name: &str) -> Vec<&str> {
        let classes = self.classes.values().map(|(_, class)| class);
        let concrete = classes.filter(|class| !class.is_abstract && !class.is_sealed);
        concrete
            .filter(|class| class.name != name && !class.is_mixin)
            .filter(|class| self.is_a(&class.name, name))
            .map(|class| class.name.as_str())
            .collect()
    }

    fn is_a(&self, class: &str, above: &str) -> bool {
        self.classes.get(class).is_some_and(|(_, class)| {
            self.instantiated_supertype(&declared_instance(class), above)
                .is_some()
        })
    }
}

impl Lowerer<'_> {
    /// `expr`, an object of the class `ty` names or of one below it, as text.
    pub(super) fn show_instance(&mut self, expr: &DartExpr, ty: &DartType) -> Option<Expr> {
        let index = self.project?;
        let DartType::Named { name, pos, .. } = ty else {
            return None;
        };
        let near = super::operand_order::position_of(expr);
        let pos = if near == Position::default() {
            *pos
        } else {
            near
        };
        if index.has_text(name) {
            return Some(self.lower_expr(&text_of(expr.clone(), pos)));
        }
        let below = index.below(name);
        let sealed = index.classes.get(name)?.1.is_sealed;
        let nominal = index.has_nominal_runtime_type(name);
        if below.is_empty() || !(sealed || nominal) {
            return Some(self.show_exactly(expr, ty, pos));
        }
        let binder = self.show_binder();
        let object = DartExpr::Ident(binder.clone());
        let texts: Vec<&str> = below
            .iter()
            .copied()
            .filter(|c| index.has_text(c))
            .collect();
        let otherwise = if nominal {
            runtime_text(&object, pos)
        } else {
            let plain = below.iter().filter(|class| !texts.contains(class));
            plain.fold(DartExpr::Str(instance_of(name)), |otherwise, class| {
                when_a(&object, class, DartExpr::Str(instance_of(class)), otherwise)
            })
        };
        let topmost = |class: &&str| {
            let mut others = texts.iter().filter(|other| *other != class);
            !others.any(|other| index.is_a(class, other))
        };
        let shown = texts.iter().copied().filter(topmost);
        let shown = shown.fold(otherwise, |otherwise, class| {
            let own = DartExpr::Cast {
                expr: Box::new(object.clone()),
                ty: plain(class),
                pos,
            };
            when_a(&object, class, text_of(own, pos), otherwise)
        });
        let value = self.lower_expr(expr);
        let text = self.with_promoted(&binder, ty, |this| this.lower_expr(&shown));
        Some(self.let_block(&binder, value, text, pos))
    }

    /// `expr`, which is of the class `ty` names and no other, and has no
    /// `toString()`.
    fn show_exactly(&mut self, expr: &DartExpr, ty: &DartType, pos: Position) -> Expr {
        let shadowed: Vec<_> = self.type_scope.iter().collect();
        let known = self.project.filter(|index| {
            let DartType::Named { name, args, .. } = ty else {
                return false;
            };
            let class = index.classes.get(name);
            let takes = class.map_or(0, |(_, class)| class.type_params.len());
            takes == args.len() && closed_avoiding(index, ty, &shadowed)
        });
        let Some(class) = known.and_then(|_| dart_spelling(ty)) else {
            let what = "the text of an object of a generic class with no `toString`";
            return self.unlowered(what, pos);
        };
        let object = self.lower_expr(expr);
        evaluated_then(object, instance_of(&class))
    }

    /// Refuses `target.toString()` where a mixin has the method and the
    /// object's record, which the class above it shapes, does not carry it.
    pub(super) fn refuse_mixed_text(&mut self, target: &DartExpr, pos: Position) -> Option<Expr> {
        let index = self.project?;
        let ty = self.expression_type_hint(target)?;
        let DartType::Named { name, .. } = ty.non_nullable() else {
            return None;
        };
        let root = index.vtable_family(name)?;
        let mixed = !index.has_text(&root) && !index.carries(name, "toString");
        mixed.then(|| {
            self.unlowered(
                "`toString` from a mixin in a class with another above it",
                pos,
            )
        })
    }

    /// `target.toString()` where Dart's text is not Osprey's and no class of
    /// the program says it.
    pub(super) fn show_by_method(&mut self, target: &DartExpr) -> Option<Expr> {
        let index = self.project?;
        let Some(ty) = self.expression_type_hint(target) else {
            let is_named = matches!(target, DartExpr::Ident(name) if !self.is_local(name));
            return (!is_named).then(|| self.lower_expr(&interpolate(target.clone())));
        };
        let DartType::Named { name, .. } = &ty else {
            return Some(self.lower_expr(&interpolate(target.clone())));
        };
        let of_parameter = self.type_scope.iter().any(|param| param == name);
        if of_parameter || super::lower_erased_test::is_erased(&ty) {
            return Some(self.lower_expr(&interpolate(target.clone())));
        }
        let shown = match index.classes.get(name) {
            Some(_) => !index.has_text(name),
            None => index.enum_members.contains_key(name) || SHOWN_BY_DART.contains(&&**name),
        };
        shown.then(|| self.lower_expr(&interpolate(target.clone())))
    }
}

/// `ty` as Dart's `runtimeType` spells it.
fn dart_spelling(ty: &DartType) -> Option<String> {
    match ty {
        DartType::Named { name, args, .. } if args.is_empty() => Some(name.clone()),
        DartType::Named { name, args, .. } => {
            let args: Option<Vec<_>> = args.iter().map(dart_spelling).collect();
            Some(format!("{name}<{}>", args?.join(", ")))
        }
        DartType::Nullable(inner) => Some(format!("{}?", dart_spelling(inner)?)),
        DartType::Function { .. } => None,
    }
}

fn instance_of(class: &str) -> String {
    format!("Instance of '{class}'")
}

/// `"Instance of '${object.runtimeType}'"`.
fn runtime_text(object: &DartExpr, pos: Position) -> DartExpr {
    let class = DartExpr::RuntimeType {
        target: Box::new(object.clone()),
        pos,
    };
    DartExpr::Interpolated(vec![
        DartInterpPart::Text("Instance of '".to_owned()),
        DartInterpPart::Expr(class),
        DartInterpPart::Text("'".to_owned()),
    ])
}

/// `object is class ? shown : otherwise`.
fn when_a(object: &DartExpr, class: &str, shown: DartExpr, otherwise: DartExpr) -> DartExpr {
    let test = DartExpr::Is {
        expr: Box::new(object.clone()),
        ty: plain(class),
        negated: false,
        pos: Position::default(),
    };
    DartExpr::Ternary {
        cond: Box::new(test),
        then_expr: Box::new(shown),
        else_expr: Box::new(otherwise),
    }
}

/// `object.toString()`.
fn text_of(object: DartExpr, pos: Position) -> DartExpr {
    super::show::method_call(object, "toString", Vec::new(), pos)
}
