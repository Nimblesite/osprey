//! What a Clojure value is, how one fails, and how a file runs step by step.
//! Implements [FLAVOR-CLOJURE-VALUES].

pub(super) const SOURCE: &str = r#"type CljNil = { nil: int }
type CljKeyword = { name: string }
type CljSymbol = { label: string }
type CljChar = { text: string }
type CljSeq = { items: List<any>, listed: bool }
type CljPair = { key: any, val: any }
type CljTable = { entries: Map<string, CljPair> }
type CljSet = { members: Map<string, any> }
type CljFun = { call: fn(List<any>) -> any !CljRaise }
type CljThrown = { class: string, message: any, data: any, cause: any }
type CljReduced = { done: any }
type CljFault = { why: any }
// Values

fn clj_held(value: any) -> any = value
fn clj_nil() -> any = CljNil { nil: 0 }
fn clj_keyword(name: string) -> any = CljKeyword { name: name }
fn clj_symbol(label: string) -> any = CljSymbol { label: label }
fn clj_character(text: string) -> any = CljChar { text: text }
fn clj_vector(items: List<any>) -> any = items
fn clj_sequence(items: List<any>) -> any = CljSeq { items: items, listed: false }
fn clj_listOf(items: List<any>) -> any = CljSeq { items: items, listed: true }
fn clj_function(call) -> any = CljFun { call: call }
fn clj_truthy(value: any) -> bool = match value {
    flag: bool => flag
    _v: CljNil => false
    _ => true
}

// Errors

fn clj_fail(class: string, message: string) -> any =
    perform CljRaise.raise(CljThrown { class: class, message: message, data: clj_nil(), cause: clj_nil() })
fn clj_arity(name: string, args: List<any>) -> any =
    clj_fail("ArityException", "Wrong number of args (${length(args)}) passed to: ${name}")
fn clj_notNumber(value: any) -> any = clj_notA("a number", value)
fn clj_notA(wanted: string, value: any) -> any =
    clj_fail(clj_wrongKind(value), "${clj_kindName(value)} is not ${wanted}: ${clj_written(value)}")
fn clj_wrongKind(value: any) -> string = match value {
    _v: CljNil => "NullPointerException"
    _ => "ClassCastException"
}
fn clj_info(message: any, data: any, cause: any) -> any =
    CljThrown { class: "ExceptionInfo", message: message, data: data, cause: cause }
fn clj_exception(class: string, message: any) -> any =
    CljThrown { class: class, message: message, data: clj_nil(), cause: clj_nil() }
fn clj_throwIt(value: any) -> any = match value {
    _v: CljThrown => perform CljRaise.raise(value)
    _ => clj_notA("an exception", value)
}
fn clj_exMessage(value: any) -> any = match value {
    t: CljThrown => t.message
    _ => clj_nil()
}
fn clj_exData(value: any) -> any = match value {
    t: CljThrown => t.data
    _ => clj_nil()
}
fn clj_exCause(value: any) -> any = match value {
    t: CljThrown => t.cause
    _ => clj_nil()
}
fn clj_isThrown(value: any, class: string) -> bool = match value {
    t: CljThrown => class == "" || t.class == class || clj_above(t.class) == class
    _ => false
}
// The class a more exact one is caught as.
fn clj_above(class: string) -> string = match class {
    "ArityException" => "IllegalArgumentException"
    "NumberFormatException" => "IllegalArgumentException"
    "StringIndexOutOfBoundsException" => "IndexOutOfBoundsException"
    _ => class
}
fn clj_thrownText(value: any) -> string = match value {
    t: CljThrown => "${t.class}: ${clj_shown(t.message)}"
    _ => clj_shown(value)
}

// Running a file: each top-level form runs once, in order, until one fails

fn clj_step(before: any, work) -> any = match before {
    _v: CljFault => before
    _ => clj_caught(work)
}
// What `work` answers, or the fault that stopped it.
fn clj_caught(work) -> any = {
    handle CljRaise { raise why => {
        let fault: any = CljFault { why: why }
        fault
    } }
    work(0)
}
fn clj_finish(last: any) -> int = match last {
    fault: CljFault => {
        print("Execution error (${clj_thrownClass(fault.why)}): ${clj_thrownMessage(fault.why)}")
        1
    }
    _ => 0
}
fn clj_thrownClass(value: any) -> string = match value {
    t: CljThrown => t.class
    _ => "Error"
}
fn clj_thrownMessage(value: any) -> string = match value {
    t: CljThrown => clj_shown(t.message)
    _ => clj_shown(value)
}
"#;
