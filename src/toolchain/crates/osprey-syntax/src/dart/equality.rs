//! [FLAVOR-DART-EQUALITY] `a == b`, `a != b` and `identical(a, b)`. Numbers,
//! texts, booleans, enum cases and the library's value classes compare by what
//! they hold, and an object of the program by its class's `operator ==`. Dart
//! compares everything else by which object it is. An Osprey value does not
//! say that, so such a comparison is refused, never answered.
use super::ast::{DartArg, DartExpr, DartType};
use super::collection_ops::Kind;
use super::equality_overrides::EQUALITY;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::lower_erased_test::{is_erased, scalar_name};
use super::lower_forms::{bin_op, negate_if, positional_call};
use super::nullable::match_present;
use osprey_ast::{Expr, MatchArm, Pattern, Position};

const LEFT: &str = "__dart#eqL";
const RIGHT: &str = "__dart#eqR";
const HELD: &str = "__dart#held";

/// How two values that are both there compare.
enum Compared {
    /// By Osprey's `==`.
    Plain,
    /// By the label of a widget's key.
    Label,
    /// By everything they hold.
    Content,
    /// By this method of the left one.
    Method(String),
    /// By the method its object holds in this slot.
    Slot(String),
    /// One is held as `Object`, the left one when `true`: it is compared if it
    /// is a value of the other's type.
    Held(bool, DartType),
}

/// An operand and what is known of its type.
type Operand<'e> = (&'e DartExpr, Option<DartType>);

fn is_nullable(ty: Option<&DartType>) -> bool {
    matches!(ty, Some(DartType::Nullable(_)))
}

fn class_of(ty: Option<&DartType>) -> Option<&str> {
    match ty?.non_nullable() {
        DartType::Named { name, .. } => Some(name),
        _ => None,
    }
}

fn is_float(ty: Option<&DartType>) -> bool {
    matches!(ty, Some(DartType::Named { name, .. }) if matches!(name.as_str(), "double" | "num"))
}

fn is_int(ty: Option<&DartType>) -> bool {
    matches!(ty, Some(DartType::Named { name, .. }) if name == "int")
}

/// Library classes whose `==` compares what they hold.
fn is_value_class(name: &str) -> bool {
    matches!(
        name,
        "Uri" | "AdaptiveWindowType" | "Duration" | "Size" | "Offset" | "EdgeInsets"
    )
}

fn is_key(name: &str) -> bool {
    matches!(
        name,
        "Key" | "ValueKey" | "GlobalKey" | "UniqueKey" | "LocalKey" | "GlobalObjectKey"
    )
}

pub(super) fn key_label_eq(a: Expr, b: Expr) -> Expr {
    let key_label = |arg: Expr| Expr::Call {
        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
            "flutter",
            "Foundation",
            "keyLabel",
        ]))),
        arguments: vec![arg],
        named_arguments: Vec::new(),
    };
    bin_op("==", key_label(a), key_label(b), None)
}

fn named_type(name: &str) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: Vec::new(),
        pos: Position::default(),
    }
}

/// `a == b` for a `b` that is there.
fn present_equality(a: Expr, b: Expr, same: impl FnOnce(Expr, Expr) -> Expr) -> Expr {
    let left = Expr::Identifier(LEFT.to_owned());
    let bound = Pattern::Binding(LEFT.to_owned());
    match_present(a, Some(bound), same(left, b), Expr::Bool(false))
}

impl Lowerer<'_> {
    /// `left == right` or `left != right`, unless one is written `null`.
    pub(super) fn lower_equality_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let written_null = |operand| matches!(operand, &DartExpr::Null);
        if !matches!(operator, "==" | "!=") || written_null(left) || written_null(right) {
            return None;
        }
        let same = if matches!(left, DartExpr::Ident(name) if name == "super") {
            self.lower_super_equality(right, pos)
        } else {
            self.lower_equality(left, right, pos)
        };
        Some(negate_if(operator == "!=", same))
    }

    fn lower_equality(&mut self, left: &DartExpr, right: &DartExpr, pos: Position) -> Expr {
        let left = (left, self.expression_type_hint(left));
        let right = (right, self.expression_type_hint(right));
        if (is_float(left.1.as_ref()) && is_int(right.1.as_ref()))
            || (is_float(right.1.as_ref()) && is_int(left.1.as_ref()))
        {
            let a = self.lower_as_double(left.0, left.1.as_ref());
            let b = self.lower_as_double(right.0, right.1.as_ref());
            return bin_op("==", a, b, None);
        }
        match self.comparison(&left, &right) {
            Ok(compared) => self.lower_comparison(&left, &right, &compared, pos),
            Err(problem) => self.refuse(&problem, pos),
        }
    }

    /// How `left` and `right` compare when neither is `null`, or why that is
    /// not known.
    fn comparison(&mut self, left: &Operand<'_>, right: &Operand<'_>) -> Result<Compared, String> {
        let held = |operand: &Operand<'_>| {
            let ty = operand.1.as_ref()?;
            Some(is_erased(ty.non_nullable()))
        };
        match (held(left), held(right)) {
            (Some(true), Some(true)) => return Err(BOTH_HELD.to_owned()),
            (Some(true), Some(false)) => return self.held_comparison(true, right.1.as_ref()),
            (Some(false), Some(true)) => return self.held_comparison(false, left.1.as_ref()),
            _ => {}
        }
        let known = left.1.as_ref().or(right.1.as_ref());
        let Some(name) = class_of(known) else {
            return Ok(Compared::Plain);
        };
        if is_key(name) {
            return Ok(Compared::Label);
        }
        if is_value_class(name) {
            return Ok(Compared::Content);
        }
        if name == "Iterable" || Kind::of(&named_type(name)).is_some() {
            return Err(COLLECTIONS.to_owned());
        }
        let is_class = self
            .project
            .is_some_and(|index| index.classes.contains_key(name));
        if !is_class {
            return Ok(Compared::Plain);
        }
        let other = class_of(right.1.as_ref()).unwrap_or(name);
        if self
            .project
            .is_some_and(|index| index.compares_with(name, other))
        {
            let slot = self
                .project
                .and_then(|index| index.member_slot(name, EQUALITY));
            return Ok(match slot {
                Some(slot) => Compared::Slot(slot.name()),
                None => Compared::Method(self.receiver_member(left.0, EQUALITY)),
            });
        }
        Err(self.not_comparable(name))
    }

    /// Why an object held as `class` does not compare here.
    fn not_comparable(&self, class: &str) -> String {
        let of_class = |asks: fn(&ProjectIndex, &str) -> bool| {
            self.project.is_some_and(|index| asks(index, class))
        };
        if of_class(ProjectIndex::has_type_parameters) {
            format!("`==` on a `{class}`, a class with type parameters, is not supported yet. Compare a field that tells them apart")
        } else if of_class(ProjectIndex::compares_itself) {
            format!("`==` of a `{class}` with a value of another type is not supported yet. Give both the type `{class}`, as in `a == (b as {class})`")
        } else {
            same_object(class)
        }
    }

    /// The comparison of a value held as `Object` with one of type `known`.
    fn held_comparison(&self, is_left: bool, known: Option<&DartType>) -> Result<Compared, String> {
        let known = known.map(|ty| ty.non_nullable().clone());
        let known = known.ok_or_else(|| BOTH_HELD.to_owned())?;
        let is_enum = |name| {
            self.project
                .is_some_and(|index| index.enum_members.contains_key(name))
        };
        if scalar_name(&known).is_some() || is_float(Some(&known)) {
            return Ok(Compared::Held(is_left, known));
        }
        match class_of(Some(&known)) {
            Some(name) if is_enum(name) => Ok(Compared::Held(is_left, known)),
            Some(name) => Err(self.not_comparable(name)),
            None => Err(BOTH_HELD.to_owned()),
        }
    }

    /// Both operands, in Dart's order and once each, then their comparison.
    fn lower_comparison(
        &mut self,
        left: &Operand<'_>,
        right: &Operand<'_>,
        compared: &Compared,
        pos: Position,
    ) -> Expr {
        let (left_null, right_null) = (is_nullable(left.1.as_ref()), is_nullable(right.1.as_ref()));
        let mut a = self.lower_expr(left.0);
        let mut b = self.lower_expr(right.0);
        // What only one arm of a `match` reads must have run before it.
        let one_arm = left_null || right_null || matches!(compared, Compared::Held(..));
        let mut ran = Vec::new();
        if one_arm && (self.runs(right.0) || !left_null && self.runs(left.0)) {
            a = self.capture_if_effectful(a, pos, &mut ran);
            b = self.capture_if_effectful(b, pos, &mut ran);
        }
        let same = |a: Expr, b: Expr| self.compared(a, b, compared);
        let bound = || Some(Pattern::Binding(RIGHT.to_owned()));
        let there = || Expr::Identifier(RIGHT.to_owned());
        let value = match (left_null, right_null) {
            (false, false) => same(a, b),
            (true, false) => present_equality(a, b, same),
            (false, true) => match_present(b, bound(), same(a, there()), Expr::Bool(false)),
            (true, true) => {
                let both = Expr::Identifier(LEFT.to_owned());
                let both =
                    match_present(b.clone(), bound(), same(both, there()), Expr::Bool(false));
                let neither = match_present(
                    b,
                    Some(Pattern::Wildcard),
                    Expr::Bool(false),
                    Expr::Bool(true),
                );
                match_present(a, Some(Pattern::Binding(LEFT.to_owned())), both, neither)
            }
        };
        super::lower_expr::finish_block(ran, Some(value), pos)
    }

    /// `a == b` for two values that are there.
    fn compared(&self, a: Expr, b: Expr, compared: &Compared) -> Expr {
        match compared {
            Compared::Plain => bin_op("==", a, b, None),
            Compared::Label => key_label_eq(a, b),
            Compared::Content => positional_call("structuralEquals", vec![a, b]),
            Compared::Method(method) => Expr::MethodCall {
                target: Box::new(a),
                method: method.clone(),
                arguments: vec![b],
                named_arguments: Vec::new(),
            },
            Compared::Slot(slot) => Expr::Call {
                function: Box::new(Expr::FieldAccess {
                    target: Box::new(a),
                    field: slot.clone(),
                }),
                arguments: vec![b],
                named_arguments: Vec::new(),
            },
            Compared::Held(true, ty) => self.held_equality(a, &b, ty),
            Compared::Held(false, ty) => self.held_equality(b, &a, ty),
        }
    }

    /// Whether `held` is the value `known` of type `ty`. Dart's numbers compare
    /// across `int` and `double`.
    fn held_equality(&self, held: Expr, known: &Expr, ty: &DartType) -> Expr {
        let to_float = |value: Expr| positional_call("toFloat", vec![value]);
        let read = || Expr::Identifier(HELD.to_owned());
        let same = |a, b| bin_op("==", a, b, None);
        let known = || known.clone();
        let (int, double) = (named_type("int"), named_type("double"));
        let cases = if is_float(Some(ty)) {
            vec![
                (double, same(read(), known())),
                (int, same(to_float(read()), known())),
            ]
        } else if scalar_name(ty) == Some("int") {
            vec![
                (int, same(read(), known())),
                (double, same(read(), to_float(known()))),
            ]
        } else {
            vec![(ty.clone(), same(read(), known()))]
        };
        let mut arms: Vec<MatchArm> = cases
            .into_iter()
            .map(|(ty, body)| {
                let name = HELD.to_owned();
                let ty = self.lower_type(&ty);
                let pattern = Pattern::TypeAnnotated { name, ty };
                MatchArm { pattern, body }
            })
            .collect();
        arms.push(MatchArm {
            pattern: Pattern::Wildcard,
            body: Expr::Bool(false),
        });
        Expr::Match {
            value: Box::new(held),
            arms,
        }
    }

    /// `super == right`, by the `==` of a class above.
    fn lower_super_equality(&mut self, right: &DartExpr, pos: Position) -> Expr {
        let class = self.class_scope.map(|class| class.name.as_str());
        let class = class.unwrap_or_default();
        let above = self
            .project
            .is_some_and(|index| index.has_equality_above(class));
        if !above {
            return self.refuse(&same_object(class), pos);
        }
        let callee = DartExpr::Field {
            target: Box::new(DartExpr::Ident("super".to_owned())),
            field: EQUALITY.to_owned(),
        };
        self.lower_expr(&DartExpr::Call {
            callee: Box::new(callee),
            type_args: Vec::new(),
            args: vec![DartArg {
                name: None,
                value: right.clone(),
            }],
            pos,
        })
    }

    /// `identical(a, b)`: whole numbers, booleans and enum cases are the same
    /// object when they are equal, and only `null` is `null`.
    pub(super) fn lower_identical(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let (DartExpr::Ident(name), [a, b]) = (callee, args) else {
            return None;
        };
        if name != "identical" || self.shadows_core(name) {
            return None;
        }
        let one_of_a_kind = |operand: &DartArg| {
            let ty = self.expression_type_hint(&operand.value);
            let Some(name) = class_of(ty.as_ref()) else {
                return false;
            };
            matches!(name, "int" | "bool")
                || self
                    .project
                    .is_some_and(|index| index.enum_members.contains_key(name))
        };
        let has_null = [a, b]
            .iter()
            .any(|operand| matches!(operand.value, DartExpr::Null));
        let answers = has_null || (one_of_a_kind(a) && one_of_a_kind(b));
        if !answers {
            return Some(self.refuse(IDENTICAL, pos));
        }
        Some(self.lower_expr(&DartExpr::Binary {
            op: "==".to_owned(),
            left: Box::new(a.value.clone()),
            right: Box::new(b.value.clone()),
            pos,
        }))
    }
}

const BOTH_HELD: &str = "`==` on two values held as `Object` is not supported yet, because their types are not known here. Give one of them its type, as in `a == (b as String)`";
const COLLECTIONS: &str = "`==` on two collections asks if they are the same collection, not if they hold the same, which is not supported yet. Compare their elements";
const IDENTICAL: &str = "`identical` on these values asks if they are the same object, which is not supported yet. Compare them with `==`, or compare a field that tells them apart";

fn same_object(class: &str) -> String {
    format!("`==` on a `{class}` asks if both are the same object, which is not supported yet. Declare `operator ==` in `{class}`, or compare a field")
}
