//! `ArgumentError.value`, `RangeError.range` and the checks `dart:core` builds
//! on them ([FLAVOR-DART-THROW]): the error's text names the argument, says
//! what is wrong with it and shows its value.
use super::ast::{DartArg, DartExpr, DartType};
use super::built::{binary, call, ident, member};
use super::lower::Lowerer;
use super::lower_forms::{let_stmt, positional_call};
use super::nullable::{lift, match_some, null_expr};
use osprey_ast::{Expr, Position};

/// The Osprey side: one constructor function for each Dart one. `value` is the
/// text of the argument.
pub(super) const FACTORIES_SOURCE: &str = r#"
    fn dartNamedArgument(title: string, name: Option<string>) -> string = match name {
        Some { value: given } => title + " (" + given + ")"
        None => title
    }
    fn dartGiven(message: Option<string>, otherwise: string) -> string = match message {
        Some { value: given } => given
        None => otherwise
    }
    export fn dartSafeText(value: any) -> string = match value {
        text: string => "\"" + text + "\""
        _ => dartShow(value)
    }
    export fn ArgumentError_value(value: string, name: Option<string>, message: Option<string>) -> ArgumentError = {
        let said = match message {
            Some { value: given } => ": " + given
            None => ""
        }
        ArgumentError_of(dartGiven(message, ""), dartNamedArgument("Invalid argument", name) + said + ": " + value)
    }
    export fn ArgumentError_notNull(name: Option<string>) -> ArgumentError =
        ArgumentError_of("Must not be null", dartNamedArgument("Invalid argument(s)", name) + ": Must not be null")
    fn dartRangeError(name: Option<string>, message: string, note: string, value: string) -> RangeError =
        RangeError_of(message, dartNamedArgument("RangeError", name) + ": " + message + note + ": " + value)
    export fn RangeError_value(value: string, name: Option<string>, message: Option<string>) -> RangeError =
        dartRangeError(name, dartGiven(message, "Value not in range"), "", value)
    export fn RangeError_range(value: string, low: Option<int>, high: Option<int>, name: Option<string>, message: Option<string>) -> RangeError = {
        let note = match low {
            None => match high {
                Some { value: most } => ": Not less than or equal to " + toString(most)
                None => ""
            }
            Some { value: least } => match high {
                None => ": Not greater than or equal to " + toString(least)
                Some { value: most } => match most > least {
                    true => ": Not in inclusive range " + toString(least) + ".." + toString(most)
                    false => match most == least {
                        true => ": Only valid value is " + toString(least)
                        false => ": Valid value range is empty"
                    }
                }
            }
        }
        dartRangeError(name, dartGiven(message, "Invalid value"), note, value)
    }
    export fn RangeError_index(index: int, length: int, name: Option<string>, message: Option<string>) -> RangeError = {
        let note = match index < 0 {
            true => ": index must not be negative"
            false => match length == 0 {
                true => ": no indices are valid"
                false => ": index should be less than " + toString(length)
            }
        }
        dartRangeError(name, dartGiven(message, "Index out of range"), note, toString(index))
    }
"#;

/// An argument a check reads more than once.
const CHECKED: &str = "__dart#checked";
/// The end a range check was given, which may be `null`.
const CHECKED_END: &str = "__dart#checkedEnd";
/// The length a range or an index is checked against.
const CHECKED_LENGTH: &str = "__dart#checkedLength";

/// `throw RangeError.<factory>(args)`.
fn out_of_range(factory: &str, args: Vec<DartExpr>) -> DartExpr {
    let error = call(member(ident("RangeError"), factory), args);
    DartExpr::Throw(Box::new(error))
}

fn choose(cond: DartExpr, then_expr: DartExpr, else_expr: DartExpr) -> DartExpr {
    DartExpr::Ternary {
        cond: Box::new(cond),
        then_expr: Box::new(then_expr),
        else_expr: Box::new(else_expr),
    }
}

/// `value` when it is in `low..=high`, else the error of a range check.
fn within(value: &str, [low, high]: [DartExpr; 2], name: DartExpr, message: DartExpr) -> DartExpr {
    let read = || ident(value);
    let outside = binary(
        "||",
        binary("<", read(), low.clone()),
        binary(">", read(), high.clone()),
    );
    let error = out_of_range("range", vec![read(), low, high, name, message]);
    choose(outside, error, read())
}

/// The arguments of a factory, read by where they stand.
struct Given<'a>(&'a [DartArg]);

impl Given<'_> {
    fn at(&self, index: usize) -> DartExpr {
        self.0
            .get(index)
            .map_or(DartExpr::Null, |arg| arg.value.clone())
    }

    fn or(&self, index: usize, otherwise: &str) -> DartExpr {
        match self.at(index) {
            DartExpr::Null => DartExpr::Str(otherwise.to_owned()),
            given => given,
        }
    }
}

impl Lowerer<'_> {
    /// `owner.method(args)` of `ArgumentError` or `RangeError`. `None` for one
    /// `dart:core` has and this does not.
    pub(super) fn lower_error_factory(
        &mut self,
        owner: &str,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let given = Given(args);
        let lowered = match (owner, method) {
            (_, "value") => {
                let mut lowered = vec![self.safe_text(&given.at(0))];
                lowered.extend([1, 2].map(|index| self.lifted(&given.at(index))));
                lowered
            }
            ("ArgumentError", "notNull") => vec![self.lifted(&given.at(0))],
            ("RangeError", "range") => {
                let mut lowered = vec![self.safe_text(&given.at(0))];
                lowered.extend([1, 2, 3, 4].map(|index| self.lifted(&given.at(index))));
                lowered
            }
            ("RangeError", "index") => {
                let length = match given.at(4) {
                    DartExpr::Null => member(given.at(1), "length"),
                    length => length,
                };
                let mut lowered = [given.at(0), length]
                    .map(|arg| self.lower_expr(&arg))
                    .to_vec();
                lowered.extend([2, 3].map(|index| self.lifted(&given.at(index))));
                lowered
            }
            ("RangeError", "checkNotNegative") => {
                return Some(self.check_not_negative(&given, pos))
            }
            ("RangeError", "checkValidRange") => return Some(self.check_valid_range(&given, pos)),
            ("RangeError", "checkValidIndex") => return Some(self.check_valid_index(&given, pos)),
            _ => return None,
        };
        Some(positional_call(&format!("{owner}_{method}"), lowered))
    }

    fn check_not_negative(&mut self, given: &Given<'_>, pos: Position) -> Expr {
        let read = || ident(CHECKED);
        let error = out_of_range(
            "range",
            vec![
                read(),
                DartExpr::Int(0),
                DartExpr::Null,
                given.or(1, "index"),
                given.at(2),
            ],
        );
        let checked = choose(binary("<", read(), DartExpr::Int(0)), error, read());
        self.checking(&[(CHECKED, given.at(0))], pos, |this| {
            this.lower_expr(&checked)
        })
    }

    fn check_valid_index(&mut self, given: &Given<'_>, pos: Position) -> Expr {
        let length = match given.at(3) {
            DartExpr::Null => member(given.at(1), "length"),
            length => length,
        };
        let read = || ident(CHECKED);
        let outside = binary(
            "||",
            binary("<", read(), DartExpr::Int(0)),
            binary(">=", read(), ident(CHECKED_LENGTH)),
        );
        let error = out_of_range(
            "index",
            vec![
                read(),
                given.at(1),
                given.or(2, "index"),
                given.at(4),
                ident(CHECKED_LENGTH),
            ],
        );
        let checked = choose(outside, error, read());
        let args = [(CHECKED, given.at(0)), (CHECKED_LENGTH, length)];
        self.checking(&args, pos, |this| this.lower_expr(&checked))
    }

    /// `RangeError.checkValidRange(start, end, length)` answers the end, or the
    /// length for an open one.
    fn check_valid_range(&mut self, given: &Given<'_>, pos: Position) -> Expr {
        let message = || given.at(5);
        let length = || ident(CHECKED_LENGTH);
        let zero = DartExpr::Int(0);
        let start = within(CHECKED, [zero, length()], given.or(3, "start"), message());
        let ends = [ident(CHECKED), length()];
        let end = within(CHECKED_END, ends, given.or(4, "end"), message());
        let args = [(CHECKED, given.at(0)), (CHECKED_LENGTH, given.at(2))];
        let written = self.lifted(&given.at(1));
        self.checking(&args, pos, |this| {
            let start = this.lower_expr(&start);
            let end = this.with_promoted(CHECKED_END, &int(pos), |this| this.lower_expr(&end));
            let open = Expr::Identifier(CHECKED_LENGTH.to_owned());
            Expr::Block {
                statements: vec![let_stmt("_", start, None)],
                value: Some(Box::new(match_some(written, CHECKED_END, end, open))),
                position: None,
            }
        })
    }

    /// `body` with each of `args`, an `int`, bound to its name.
    fn checking(
        &mut self,
        args: &[(&str, DartExpr)],
        pos: Position,
        body: impl FnOnce(&mut Self) -> Expr,
    ) -> Expr {
        let saved = self.bindings.clone();
        let mut statements = Vec::new();
        for (name, arg) in args {
            let value = self.lower_expr(arg);
            statements.push(let_stmt(name, value, None));
            drop(self.bindings.insert((*name).to_owned(), Some(int(pos))));
        }
        let value = Some(Box::new(body(self)));
        self.bindings = saved;
        Expr::Block {
            statements,
            value,
            position: Some(pos),
        }
    }

    /// `arg` for an `Option` parameter; one not given is `null`.
    fn lifted(&mut self, arg: &DartExpr) -> Expr {
        if matches!(arg, DartExpr::Null) {
            return null_expr();
        }
        let hint = self.expression_type_hint(arg);
        lift(self.lower_expr(arg), hint.as_ref())
    }

    /// `arg` as an error's text shows it: a `String` in quotes, and an object
    /// by its class alone, whatever its `toString` says.
    fn safe_text(&mut self, arg: &DartExpr) -> Expr {
        let class = match self.expression_type_hint(arg) {
            Some(DartType::Named { name, .. })
                if self
                    .project
                    .is_some_and(|index| index.classes.contains_key(&name)) =>
            {
                Some(name)
            }
            _ => None,
        };
        let value = match arg {
            DartExpr::Null => return Expr::Str("null".to_owned()),
            _ => self.lower_expr(arg),
        };
        match class {
            Some(class) => super::show::evaluated_then(value, format!("Instance of '{class}'")),
            None => positional_call("dartSafeText", vec![value]),
        }
    }
}

fn int(pos: Position) -> DartType {
    super::lower_context::named_dart_type("int", pos)
}
