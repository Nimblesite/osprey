//! [FLAVOR-DART-MATH] `dart:math`'s top-level functions. `import 'dart:math'`
//! and `import 'dart:math' as math` bring in no module: each call lowers to
//! the Osprey builtin of the same meaning (`log` is `ln`), named bare or
//! through the import's prefix. Every float function returns a `double`, so an
//! `int` beside it in arithmetic widens as it would beside any `double`
//! (#731). Its constants (`pi`, `e`, `ln2`, `sqrt2`, …) are `double`
//! literals, named the same two ways (#729).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position};

/// Each `dart:math` float function and the Osprey builtin it lowers to.
const FLOAT_FUNCTIONS: [(&str, &str); 11] = [
    ("pow", "pow"),
    ("sqrt", "sqrt"),
    ("exp", "exp"),
    ("log", "ln"),
    ("sin", "sin"),
    ("cos", "cos"),
    ("tan", "tan"),
    ("asin", "asin"),
    ("acos", "acos"),
    ("atan", "atan"),
    ("atan2", "atan2"),
];

/// Each `dart:math` constant and its value.
const CONSTANTS: [(&str, f64); 8] = [
    ("pi", std::f64::consts::PI),
    ("e", std::f64::consts::E),
    ("ln2", std::f64::consts::LN_2),
    ("ln10", std::f64::consts::LN_10),
    ("log2e", std::f64::consts::LOG2_E),
    ("log10e", std::f64::consts::LOG10_E),
    ("sqrt2", std::f64::consts::SQRT_2),
    ("sqrt1_2", std::f64::consts::FRAC_1_SQRT_2),
];

/// The Osprey builtin a `dart:math` float function lowers to.
fn builtin(name: &str) -> Option<&'static str> {
    FLOAT_FUNCTIONS
        .iter()
        .find(|(dart, _)| *dart == name)
        .map(|(_, osprey)| *osprey)
}

impl Lowerer<'_> {
    /// Remember a `dart:math` import: its prefix, or that it is unprefixed.
    pub(super) fn note_math_import(&mut self, alias: Option<&str>) {
        match alias {
            Some(prefix) => drop(self.math_aliases.insert(prefix.to_owned())),
            None => self.math_unprefixed = true,
        }
    }

    /// The `dart:math` function `callee` names: `alias.f` through a
    /// `dart:math` prefix, or a bare `f` the program does not itself define
    /// when `dart:math` is imported unprefixed.
    fn math_function<'e>(&self, callee: &'e DartExpr) -> Option<&'e str> {
        match callee {
            DartExpr::Field { target, field } => match target.as_ref() {
                DartExpr::Ident(alias)
                    if self.math_aliases.contains(alias) && !self.bindings.contains_key(alias) =>
                {
                    Some(field.as_str())
                }
                _ => None,
            },
            DartExpr::Ident(name)
                if self.math_unprefixed
                    && !self.bindings.contains_key(name)
                    && !self
                        .project
                        .is_some_and(|p| p.top_fn_returns.contains_key(name)) =>
            {
                Some(name.as_str())
            }
            _ => None,
        }
    }

    /// The value of the `dart:math` constant `expr` names, unless the
    /// program declares that name itself.
    pub(super) fn math_constant(&self, expr: &DartExpr) -> Option<f64> {
        let name = self.math_function(expr)?;
        if matches!(expr, DartExpr::Ident(_))
            && self
                .project
                .is_some_and(|p| p.top_var_types.contains_key(name) || p.top_getters.contains(name))
        {
            return None;
        }
        CONSTANTS
            .iter()
            .find(|(dart, _)| *dart == name)
            .map(|(_, value)| *value)
    }

    /// The `double` a `dart:math` float function call returns.
    pub(super) fn math_call_type(&self, callee: &DartExpr, pos: Position) -> Option<DartType> {
        let name = self.math_function(callee)?;
        builtin(name).map(|_| DartType::Named {
            name: "double".to_owned(),
            args: Vec::new(),
            pos,
        })
    }

    /// A `dart:math` call as its Osprey builtin, `min`/`max` as Dart's.
    pub(super) fn lower_math_call(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let name = self.math_function(callee)?;
        if args.iter().any(|arg| arg.name.is_some()) {
            return None;
        }
        if let ("min" | "max", [first, second]) = (name, args) {
            let a = self.lower_expr(&first.value);
            let b = self.lower_expr(&second.value);
            return Some(self.lower_min_max(a, b, name == "min", pos));
        }
        let function = builtin(name)?;
        let lowered = args.iter().map(|arg| self.lower_expr(&arg.value)).collect();
        Some(super::lower_forms::positional_call(function, lowered))
    }
}
