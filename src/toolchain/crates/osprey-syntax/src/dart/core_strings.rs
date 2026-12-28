//! The methods of Dart's `String` that find, cut out or replace a part of one
//! ([FLAVOR-DART-CORE]). A range outside the string throws what Dart throws.
//! Dart counts UTF-16 code units where an Osprey string counts bytes
//! ([FLAVOR-DART-STRINGS]).
use super::ast::{DartArg, DartExpr};
use super::lower::Lowerer;
use super::lower_forms::{match_result, positional_call};
use osprey_ast::{Expr, Position};

/// The Osprey side of the methods no builtin answers as Dart does.
pub(super) const STRINGS_SOURCE: &str = r#"
    export fn dartLength(text: string) -> int = __utf16Length(text, 9223372036854775807)
    export fn dartSubstring(text: string, start: int, end: int) -> Result<string, string> =
        __utf16Substring(text, start, end)
    fn dartHalved(at: int, name: string) -> RangeError =
        RangeError_value(toString(at), Some { value: name }, Some { value: "Cannot cut a character in half" })
    fn dartEndFault(text: string, start: int, end: int) -> RangeError = match __utf16Offset(text, end) == -2 {
        true => dartHalved(end, "end")
        false => RangeError_range(toString(end), Some { value: start }, Some { value: dartLength(text) }, Some { value: "end" }, None)
    }
    export fn dartRangeFault(text: string, start: int, end: int) -> RangeError = {
        let at = __utf16Offset(text, start)
        match at >= 0 {
            true => dartEndFault(text, start, end)
            false => match at == -2 {
                true => dartHalved(start, "start")
                false => RangeError_range(toString(start), Some { value: 0 }, Some { value: dartLength(text) }, Some { value: "start" }, None)
            }
        }
    }
    export fn dartIndexOf(text: string, pattern: string) -> int = match indexOf(text, pattern) {
        Error { message: _ } => -1
        Success { value: at } => __utf16Length(text, at)
    }
    export fn dartIndexAfter(from: int, found: int) -> int = match found < 0 {
        true => -1
        false => wrapAdd(from, found)
    }
    export fn dartReplaceFirst(text: string, from: string, to: string) -> string = match indexOf(text, from) {
        Error { message: _ } => text
        Success { value: at } => {
            let before = substring(text, 0, at) ?: ""
            let after = substring(text, wrapAdd(at, length(from)), length(text)) ?: ""
            before + to + after
        }
    }
    fn dartLastFrom(text: string, pattern: string, at: int) -> int = match at > -1 {
        true => match startsWith(substring(text, at, length(text)) ?: "", pattern) {
            true => at
            false => dartLastFrom(text, pattern, wrapSub(at, 1))
        }
        false => -1
    }
    export fn dartLastIndexOf(text: string, pattern: string) -> int = {
        let at = dartLastFrom(text, pattern, wrapSub(length(text), length(pattern)))
        match at < 0 {
            true => -1
            false => __utf16Length(text, at)
        }
    }
    // No character starts at a byte inside another one.
    fn dartPieces(text: string, at: int, end: int, found: List<string>) -> List<string> = match at < end {
        true => match codePointAt(text, at) {
            Error { message: _ } => dartPieces(text, wrapAdd(at, 1), end, found)
            Success { value: point } =>
                dartPieces(text, wrapAdd(at, 1), end, listAppend(found, fromCodePoint(point) ?: ""))
        }
        false => found
    }
    export fn dartSplit(text: string, separator: string) -> List<string> = match separator == "" {
        true => dartPieces(text, 0, byteLength(text), [])
        false => split(text, separator) ?: []
    }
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
            ("indexOf", [_]) => "dartIndexOf",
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
        let length = || positional_call("dartLength", vec![read(TEXT)]);
        let (text, start) = (self.lower_expr(text), self.lower_expr(start));
        let end = end.map_or_else(length, |end| self.lower_expr(end));
        let range = vec![read(TEXT), read(START), read(END)];
        let fault = positional_call("dartRangeFault", vec![read(TEXT), read(START), read(END)]);
        let raised = super::thrown::raise_core_error(read(FAULT));
        let raised = self.let_block(FAULT, fault, raised, pos);
        let cut = match_result(
            positional_call("dartSubstring", range),
            vec!["value".to_owned()],
            read("value"),
            raised,
        );
        let cut = self.let_block(END, end, cut, pos);
        self.let2_block((TEXT, text), (START, start), cut, pos)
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
        let found = positional_call("dartIndexOf", vec![rest, self.lower_expr(pattern)]);
        let found = positional_call("dartIndexAfter", vec![read(FROM), found]);
        let at = self.lower_expr(at);
        self.let_block(FROM, at, found, pos)
    }
}
