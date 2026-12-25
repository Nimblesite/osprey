//! The methods of Dart's `String` that find, cut out or replace a part of one
//! ([FLAVOR-DART-CORE]). A range outside the string throws what Dart throws.
use super::ast::{DartArg, DartExpr};
use super::lower::Lowerer;
use super::lower_forms::{match_result, positional_call};
use osprey_ast::{Expr, Position};

/// The Osprey side of the methods no builtin answers as Dart does.
pub(super) const STRINGS_SOURCE: &str = r#"
    export fn dartRangeFault(start: int, end: int, length: int) -> RangeError = match start < 0 || start > length {
        true => RangeError_range(toString(start), Some { value: 0 }, Some { value: length }, Some { value: "start" }, None)
        false => RangeError_range(toString(end), Some { value: start }, Some { value: length }, Some { value: "end" }, None)
    }
    export fn dartReplaceFirst(text: string, from: string, to: string) -> string = match indexOf(text, from) {
        Error { message: _ } => text
        Success { value: at } => {
            let before = substring(text, 0, at) ?: ""
            let after = substring(text, wrapAdd(at, length(from)), length(text)) ?: ""
            before + to + after
        }
    }
    fn dartLastFrom(text: string, pattern: string, at: int) -> int = match at < 0 {
        true => -1
        false => match startsWith(substring(text, at, length(text)) ?: "", pattern) {
            true => at
            false => dartLastFrom(text, pattern, wrapSub(at, 1))
        }
    }
    export fn dartLastIndexOf(text: string, pattern: string) -> int =
        dartLastFrom(text, pattern, wrapSub(length(text), length(pattern)))
"#;

const TEXT: &str = "__dart#text";
const START: &str = "__dart#start";
const END: &str = "__dart#end";
const FAULT: &str = "__dart#fault";

fn read(name: &str) -> Expr {
    Expr::Identifier(name.to_owned())
}

impl Lowerer<'_> {
    /// `text.method(args)` of a `String`. `None` for a method `dart:core` has
    /// and this does not.
    pub(super) fn lower_string_call(
        &mut self,
        text: &DartExpr,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        if let Some(refused) = self.refuse_pattern(method, args, pos) {
            return Some(refused);
        }
        let given: Vec<&DartExpr> = args.iter().map(|arg| &arg.value).collect();
        let function = match (method, given.as_slice()) {
            ("substring", [start]) => return Some(self.lower_substring(text, start, None, pos)),
            ("substring", [start, end]) => {
                return Some(self.lower_substring(text, start, Some(end), pos));
            }
            ("startsWith", [pattern, at]) => {
                let rest = self.lower_substring(text, at, None, pos);
                return Some(positional_call(
                    "startsWith",
                    vec![rest, self.lower_expr(pattern)],
                ));
            }
            ("indexOf", [pattern]) => return Some(self.lower_index_in(text, pattern)),
            ("indexOf", [pattern, at]) => {
                return Some(self.lower_index_from(text, pattern, at, pos))
            }
            ("lastIndexOf", [_]) => "dartLastIndexOf",
            ("lastIndexOf", _) => {
                return Some(self.unlowered("`lastIndexOf` with where to start", pos));
            }
            ("replaceFirst", [_, _]) => "dartReplaceFirst",
            ("replaceFirst", _) => {
                return Some(self.unlowered("`replaceFirst` with where to start", pos));
            }
            ("replaceAll", [_, _]) => "replace",
            ("split", [_]) => "dartSplit",
            ("trimLeft", []) => "trimStart",
            ("trimRight", []) => "trimEnd",
            _ => return None,
        };
        let operands = std::iter::once(text).chain(given);
        let operands = operands.map(|operand| self.lower_expr(operand)).collect();
        Some(positional_call(function, operands))
    }

    /// Refuses a method given a `RegExp`, which nothing here can match.
    fn refuse_pattern(&mut self, method: &str, args: &[DartArg], pos: Position) -> Option<Expr> {
        let pattern = &args.first()?.value;
        self.has_type_named(pattern, "RegExp").then(|| {
            let problem = format!(
                "`{method}` with a `RegExp` is not supported yet. Give it a `String` instead"
            );
            self.refuse(&problem, pos)
        })
    }

    /// `text.substring(start, end)`, to the end of the text without `end`.
    fn lower_substring(
        &mut self,
        text: &DartExpr,
        start: &DartExpr,
        end: Option<&DartExpr>,
        pos: Position,
    ) -> Expr {
        self.raises_null_check = true;
        let length = || positional_call("length", vec![read(TEXT)]);
        let (text, start) = (self.lower_expr(text), self.lower_expr(start));
        let end = end.map_or_else(length, |end| self.lower_expr(end));
        let range = vec![read(TEXT), read(START), read(END)];
        let fault = positional_call("dartRangeFault", vec![read(START), read(END), length()]);
        let raised = super::thrown::raise_core_error(read(FAULT));
        let raised = self.let_block(FAULT, fault, raised, pos);
        let cut = match_result(
            positional_call("substring", range),
            vec!["value".to_owned()],
            read("value"),
            raised,
        );
        let cut = self.let_block(END, end, cut, pos);
        self.let2_block((TEXT, text), (START, start), cut, pos)
    }

    /// `text.indexOf(pattern)`.
    fn lower_index_in(&mut self, text: &DartExpr, pattern: &DartExpr) -> Expr {
        let found = [text, pattern].map(|operand| self.lower_expr(operand));
        crate::desugar::result_default(positional_call("indexOf", found.into()), Expr::Integer(-1))
    }

    /// `text.indexOf(pattern, at)`: found in the rest of the text, counted from
    /// its start.
    fn lower_index_from(
        &mut self,
        text: &DartExpr,
        pattern: &DartExpr,
        at: &DartExpr,
        pos: Position,
    ) -> Expr {
        const FROM: &str = "__dart#from";
        let from = DartExpr::Ident(FROM.to_owned());
        let rest = self.lower_substring(text, &from, None, pos);
        let found = positional_call("indexOf", vec![rest, self.lower_expr(pattern)]);
        let shifted = positional_call("wrapAdd", vec![read("value"), read(FROM)]);
        let found = super::lower_forms::match_success(found, None, shifted, Expr::Integer(-1));
        let at = self.lower_expr(at);
        self.let_block(FROM, at, found, pos)
    }
}
