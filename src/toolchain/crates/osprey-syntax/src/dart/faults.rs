//! The errors Dart raises itself ([FLAVOR-DART-THROW]): `[1][4]` throws a
//! `RangeError`, `n!` a `TypeError`, `int.parse('x')` a `FormatException`. The
//! throw carries the error's text alone, which is what a handler in another
//! flavor reads. A `catch` makes the object of its class from it, so an `on`
//! clause and `is` find it as they find one the program throws. `Faults` holds
//! the texts, so the user's file never carries the compiler's own literal
//! (#744).
use super::nullable::raise_call;
use osprey_ast::{Expr, Position, SymbolPath, TypeExpr};

/// Dart's message for `e!` on `null`.
pub(super) const NULL_CHECK: &str = "Null check operator used on a null value";
pub(super) const CAST: &str = "type cast failed";
/// How the text of a `late` variable read too early starts.
pub(super) const LATE: &str = "LateInitializationError: ";
/// How the text of an `assert` with a message starts.
pub(super) const ASSERTED: &str = "Failed assertion: ";
pub(super) const NO_ELEMENT: &str = "Bad state: No element";
const MODULE: [&str; 2] = ["dart_core", "Faults"];

/// What the lowering throws where Dart would: its text, the core error it is,
/// and that error's `message`. One with no class is a fault of the lowering.
struct Fault {
    text: &'static str,
    class: Option<&'static str>,
    message: &'static str,
}

impl Fault {
    /// The error's `message`, as Osprey source that may read `text`.
    fn said(&self) -> String {
        if self.message == self.text {
            "text".to_owned()
        } else {
            format!("{:?}", self.message)
        }
    }
}

const fn fault(text: &'static str, class: &'static str, message: &'static str) -> Fault {
    Fault {
        text,
        class: Some(class),
        message,
    }
}

const fn internal(text: &'static str) -> Fault {
    Fault {
        text,
        class: None,
        message: "",
    }
}

const FAULTS: [Fault; 17] = [
    internal("unreachable: every path returned"),
    internal("Invalid mutable object handle"),
    internal(super::definite_assignment::UNSET_MESSAGE),
    internal(super::map_keys::UNNAMED),
    internal(super::show::NO_TEXT),
    internal(super::iterables::LONG),
    fault("Failed assertion", "AssertionError", ""),
    fault(
        "Negative shift count",
        "ArgumentError",
        "Negative shift count",
    ),
    fault(NULL_CHECK, "TypeError", NULL_CHECK),
    fault(CAST, "TypeError", CAST),
    fault(NO_ELEMENT, "StateError", "No element"),
    fault(
        "Bad state: Too many elements",
        "StateError",
        "Too many elements",
    ),
    fault(
        "RangeError: index out of range",
        "RangeError",
        "Index out of range",
    ),
    fault("RangeError: list is empty", "RangeError", "List is empty"),
    fault(
        "List index out of range",
        "RangeError",
        "List index out of range",
    ),
    fault(
        "FormatException: Invalid radix-10 number",
        "FormatException",
        "Invalid radix-10 number",
    ),
    fault(
        super::numbers::NOT_FINITE,
        "UnsupportedError",
        "Infinity or NaN toInt",
    ),
];

/// Errors whose text the program decides part of: how the text starts, and the
/// object a `catch` makes of it, as Osprey source.
const STARTS: [(&str, &str); 3] = [
    (
        ASSERTED,
        "Core::AssertionError_of(Some { value: substring(text, length(start0()), length(text)) ?: text }, text)",
    ),
    (LATE, "Core::LateError_of(text, text)"),
    (CAST, "Core::TypeError_of(text, text)"),
];

/// The module `dart_core::Faults`: `fault<i>()` throws the text `text<i>()`,
/// `caught` is the object a `throw` stands for, and `carried` is what `throw`
/// gives for a text of the program's own.
pub(super) fn module_source() -> String {
    let mut source = String::from("namespace dart_core;\n\nmodule Faults {\n");
    let (mut object, mut own) = ("whole".to_owned(), "false".to_owned());
    for (index, (start, made)) in STARTS.iter().enumerate() {
        let read = format!(
            "    fn start{index}() -> string = {start:?}\n    \
                 fn made{index}(text: string) -> any = {made}\n"
        );
        source.push_str(&read);
        let test = format!("startsWith(text, start{index}())");
        object = choose(&test, &format!("made{index}(text)"), &object);
        own = choose(&test, "true", &own);
    }
    for (index, fault) in FAULTS.iter().enumerate() {
        let made = match fault.class {
            None => "text".to_owned(),
            Some("AssertionError") => "Core::AssertionError_of(None, text)".to_owned(),
            Some(class) => format!("Core::{class}_of({}, text)", fault.said()),
        };
        let read = format!(
            "    fn text{index}() -> string = {:?}\n    \
                 fn error{index}(text: string) -> any = {made}\n    \
                 export fn fault{index}<T>() -> T !Errors::DartThrow = Errors::raise(text{index}())\n",
            fault.text
        );
        source.push_str(&read);
        let test = format!("text == text{index}()");
        object = choose(&test, &format!("error{index}(text)"), &object);
        own = choose(&test, "true", &own);
    }
    let last = format!(
        "    fn errorOf(text: string, whole: any) -> any = {object}\n    \
             fn isError(text: string) -> bool = {own}\n    \
             export fn caught(payload: any) -> any = match payload {{\n        \
                 text: string => errorOf(text, payload)\n        \
                 _ => Errors::unwrapped(payload)\n    }}\n    \
             export fn carried(value: any) -> any = match value {{\n        \
                 text: string => match isError(text) {{\n            \
                     true => Errors::thrown(value, \"String\", text)\n            \
                     false => value\n        }}\n        \
                 _ => value\n    }}\n}}\n"
    );
    source + &last
}

fn choose(test: &str, then: &str, otherwise: &str) -> String {
    format!("match {test} {{ true => {then} false => {otherwise} }}")
}

fn call(name: &str, argument: Expr) -> Expr {
    Expr::Call {
        function: Box::new(function(name.to_owned())),
        arguments: vec![argument],
        named_arguments: Vec::new(),
    }
}

/// The object `payload`, what a `throw` carried, stands for.
pub(super) fn caught(payload: Expr) -> Expr {
    call("caught", payload)
}

/// What `throw value` carries for a value that may be a text.
pub(super) fn carried(value: Expr) -> Expr {
    call("carried", value)
}

/// Whether `path` names a function that only throws.
pub(super) fn throws(path: &SymbolPath) -> bool {
    path.segments.len() == 3 && path.segments.iter().zip(MODULE).all(|(at, own)| at == own)
}

fn function(name: String) -> Expr {
    let [namespace, module] = MODULE.map(str::to_owned);
    Expr::Path(SymbolPath::new([namespace, module, name]))
}

/// Throws the fault whose text is `text`, standing in for a value of type `ty`.
pub(super) fn raise_as(text: &str, ty: Option<(TypeExpr, Position)>) -> Expr {
    match FAULTS.iter().position(|fault| fault.text == text) {
        Some(index) => raise_call(function(format!("fault{index}")), Vec::new(), ty),
        None => raise_call(
            Expr::Path(SymbolPath::new(super::nullable::RAISE_PATH)),
            vec![Expr::Str(text.to_owned())],
            ty,
        ),
    }
}

/// Throws the fault whose text is `text`.
pub(super) fn raise(text: &str) -> Expr {
    raise_as(text, None)
}
