//! Normal completion, control answers, and resumption have distinct paths.
//! Implements [EFFECTS-HANDLER-ARMS] and [EFFECTS-RESUME].

use super::effect_execution;

use effect_execution::assert_flavored_output;

fn assert_both(name: &str, default: &str, ml: &str, expected: &str) {
    assert_flavored_output(name, "osp", default, expected);
    assert_flavored_output(name, "ospml", ml, expected);
}

#[test]
fn return_clauses_transform_completion_and_resume_but_not_control_answers() {
    assert_flavored_output(
        "handler_returns",
        "osp",
        include_str!("../../../../../osprey/examples/handlers/returns.osp"),
        include_str!("../../../../../osprey/examples/handlers/returns.expectedoutput"),
    );
    assert_flavored_output(
        "handler_returns",
        "ospml",
        include_str!("../../../../../osprey/examples/handlers/returns.ospml"),
        include_str!("../../../../../osprey/examples/handlers/returns.expectedoutput"),
    );
}

#[test]
fn return_requests_forward_outside_their_own_activation() {
    assert_both(
        "return_forward",
        r#"
effect Read { value: fn() -> int }
effect Ask { control value: fn() -> int }
let outer = handler Read { value => 41 }
let inner = handler Read {
    value => 1
    return n => satAdd(n, perform Read.value())
}
let controlOuter = handler Ask { value => resume(41) }
let controlInner = handler Ask {
    value => resume(1)
    return n => "${n}:${perform Ask.value()}"
}
print(outer(|| => inner(|| => perform Read.value())))
print(controlOuter(|| => controlInner(|| => perform Ask.value())))
"#,
        r#"
effect Read
    value : Unit => int
effect Ask
    control value : Unit => int
outer = handler Read
    value => 41
inner = handler Read
    value => 1
    return n => satAdd n (perform Read.value ())
controlOuter = handler Ask
    value => resume 41
controlInner = handler Ask
    value => resume 1
    return n => "${n}:${perform Ask.value ()}"
print (outer (\() => inner (\() => perform Read.value ())))
print (controlOuter (\() => controlInner (\() => perform Ask.value ())))
"#,
        "42\n1:41\n",
    );
}

#[test]
fn repeated_deep_resume_and_value_dispatch_transform_completion_once() {
    assert_both(
        "return_deep",
        r#"
effect Mixed { plain: fn() -> int control ask: fn() -> int }
fn work() = {
    let a = perform Mixed.ask()
    let b = perform Mixed.ask()
    satAdd(satAdd(a, b), perform Mixed.plain())
}
let h = handler Mixed {
    plain => 1
    ask => "${resume(20)}!"
    return n => "done=${n}"
}
print(h(work))
print(h(|| => 7))
"#,
        r#"
effect Mixed
    plain : Unit => int
    control ask : Unit => int
work () =
    a = perform Mixed.ask ()
    b = perform Mixed.ask ()
    satAdd (satAdd a b) (perform Mixed.plain ())
h = handler Mixed
    plain => 1
    ask => "${resume 20}!"
    return n => "done=${n}"
print (h work)
print (h (\() => 7))
"#,
        "done=41!!\ndone=7\n",
    );
}

#[test]
fn managed_body_answers_transfer_ownership_to_return_clauses() {
    assert_both(
        "return_managed",
        r#"
effect Text { control read: fn() -> string }
let h = handler Text {
    read => resume("hello")
    return text => "${text}!"
}
print(h(|| => "${perform Text.read()} world"))
"#,
        r#"
effect Text
    control read : Unit => string
h = handler Text
    read => resume "hello"
    return text => "${text}!"
print (h (\() => "${perform Text.read ()} world"))
"#,
        "hello world!\n",
    );
}

#[test]
fn static_handler_values_preserve_return_types_and_captures() {
    assert_both(
        "return_static",
        r#"
effect Read { value: fn() -> int }
let n = "done="
let h = handler static Read {
    value => 42
    return answer => "${n}${answer}"
}
let selected = h
let result = selected(|| => {
    let n = 7
    satAdd(perform Read.value(), n)
})
print(result)
"#,
        r#"
effect Read
    value : Unit => int
n = "done="
h = handler static Read
    value => 42
    return answer => "${n}${answer}"
work () =
    n = 7
    satAdd (perform Read.value ()) n
selected = h
result = selected work
print result
"#,
        "done=49\n",
    );
}

#[test]
fn return_clauses_keep_outer_obligations_and_check_answer_types() {
    use osprey_syntax::{parse_program_with_flavor, Flavor};
    for (source, expected) in [
        (
            "effect E { op: fn() -> int }\nlet h = handler E { op => 1 return n => perform E.op() }\nprint(h(|| => 0))",
            "Nothing handles `E.op` at program entry. Put the code that performs it inside a handler for `E` with an arm for `op`.",
        ),
        (
            "effect E { control op: fn() -> int }\nlet h = handler E { op => 1 return n => \"text\" }\nprint(h(|| => perform E.op()))",
            "control arm",
        ),
        (
            "effect E { control op: fn() -> int }\nlet h = handler E { op => resume(1) return n => resume(n) }\nprint(h(|| => perform E.op()))",
            "resume",
        ),
    ] {
        let parsed = parse_program_with_flavor(source, Flavor::Default);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let errors = osprey_types::check_program(&parsed.program);
        assert!(format!("{errors:?}").contains(expected), "{errors:?}");
    }
}

#[test]
fn return_clauses_preserve_callable_body_and_answer_types() {
    assert_both(
        "return_callable",
        r#"
effect Ask { control value: fn() -> int }
let f = || => 7
let produce = handler Ask {
    value => resume(42)
    return n => || => "done=${n}"
}
let consume = handler Ask {
    value => resume(42)
    return f => f()
}
let result = produce(|| => perform Ask.value())
fn work() = {
    let n = perform Ask.value()
    let make = || => "used=${n}"
    make
}
print("${result()}\n${consume(work)}\n${f()}")
"#,
        r#"
effect Ask
    control value : Unit => int
f = \() => 7
produce = handler Ask
    value => resume 42
    return n => \() => "done=${n}"
consume = handler Ask
    value => resume 42
    return f => f ()
result = produce (\() => perform Ask.value ())
work () =
    n = perform Ask.value ()
    \() => "used=${n}"
print "${result ()}\n${consume work}\n${f ()}"
"#,
        "done=42\nused=42\n7\n",
    );
}

/// A file-scope handler value whose arms and return clause read file-scope
/// `let`s, applied inside a function, for a value and a control operation. It
/// failed with "codegen: unknown name `base`": the handler is inlined into the
/// function, and nothing gave the bindings its body reads module storage.
#[test]
fn file_scope_handler_values_read_file_scope_bindings_inside_functions() {
    assert_both(
        "file_scope_reads",
        r#"
effect Ask { value: fn() -> int }
effect Pick { control value: fn() -> int }
let base = 41
let prefix = "done="
let tagged = handler Ask {
    value => base
    return n => "${prefix}${n}"
}
let resumed = handler Pick {
    value => resume(base)
    return n => "${prefix}${n}!"
}
fn report() = "${tagged(|| => perform Ask.value())} ${resumed(|| => perform Pick.value())}"
print(report())
"#,
        r#"
effect Ask
    value : Unit => int
effect Pick
    control value : Unit => int
base = 41
prefix = "done="
tagged = handler Ask
    value => base
    return n => "${prefix}${n}"
resumed = handler Pick
    value => resume base
    return n => "${prefix}${n}!"
report () = "${tagged (\() => perform Ask.value ())} ${resumed (\() => perform Pick.value ())}"
print (report ())
"#,
        "done=41 done=41!\n",
    );
}

/// A handler value's clauses close over the bindings in scope where it is
/// DEFINED. Applying it where a parameter, a local or a block binding shadows
/// one of those names must not rebind it: the program exited zero printing
/// `param41 local41 block41` — the caller's values, silently.
#[test]
fn file_scope_handler_values_ignore_a_callers_shadowing_bindings() {
    assert_both(
        "shadowed_reads",
        r#"
effect Ask { value: fn() -> int }
let prefix = "file"
let tagged = handler Ask {
    value => 41
    return n => "${prefix}${n}"
}
fn label() = "file"
let taggedCall = handler Ask {
    value => 41
    return n => "${label()}${n}"
}
fn viaParameter(prefix) = tagged(|| => perform Ask.value())
fn viaLocal() = {
    let prefix = "local"
    tagged(|| => perform Ask.value())
}
fn viaShadow() = {
    let prefix = "local"
    let tagged = handler Ask {
        value => 99
        return n => "${prefix}${n}"
    }
    tagged(|| => perform Ask.value())
}
fn viaShadowedCall() = {
    let label = || => "local"
    let local = label()
    "${taggedCall(|| => perform Ask.value())}${local}"
}
let inBlock = {
    let prefix = "block"
    tagged(|| => perform Ask.value())
}
print("${viaParameter("param")} ${viaLocal()} ${inBlock} ${viaShadow()} ${viaShadowedCall()}")
"#,
        r#"
effect Ask
    value : Unit => int
prefix = "file"
tagged = handler Ask
    value => 41
    return n => "${prefix}${n}"
label () = "file"
taggedCall = handler Ask
    value => 41
    return n => "${label ()}${n}"
viaParameter prefix = tagged (\() => perform Ask.value ())
viaLocal () =
    prefix = "local"
    tagged (\() => perform Ask.value ())
viaShadow () =
    prefix = "local"
    tagged = handler Ask
        value => 99
        return n => "${prefix}${n}"
    tagged (\() => perform Ask.value ())
viaShadowedCall () =
    label = \() => "local"
    local = label ()
    "${taggedCall (\() => perform Ask.value ())}${local}"
inBlock =
    prefix = "block"
    tagged (\() => perform Ask.value ())
print "${viaParameter "param"} ${viaLocal ()} ${inBlock} ${viaShadow ()} ${viaShadowedCall ()}"
"#,
        "file41 file41 file41 local99 file41local\n",
    );
}

/// Default-flavor source of the dropped-continuation scenario below.
const DROP_RESUMED_OSP: &str = r#"
effect Fail {
    control abort fail: fn(string) -> never
}
effect Tell {
    control tell: fn(string) -> string
}
effect Ask {
    control ask: fn(string) -> string
}

fn asked(tag, items) = {
    handle Ask {
        ask q => {
            let rest = resume("${q}!")
            "wrapped ${rest}"
        }
        finally => print("finally ${tag} ${items}")
    }
    let got = perform Ask.ask(tag)
    perform Tell.tell("after ${got}")
}

effect Store {
    get: fn() -> int
}

fn failing(tag) = {
    handle Ask {
        ask q => perform Fail.fail("arm ${q}")
        finally => print("finally ${tag}")
    }
    handle Store {
        get => 1
        finally => match (try intDiv(10, 0)) {
            Success { value } => print("bad ${value}")
            Failure { error: _ } => print("recovered ${tag}")
        }
    }
    let _ = perform Store.get()
    perform Ask.ask(tag)
}

fn told(tag) = {
    handle Tell {
        tell why => resume("told ${why}")
    }
    asked(tag, [tag])
}

fn dropped(tag) = {
    handle Tell {
        tell why => "dropped ${why}"
    }
    asked(tag, [tag, tag])
}

fn caught(tag) = {
    handle Fail {
        fail why => "caught ${why}"
    }
    "${failing(tag)} never"
}

print("${told("a")} | ${dropped("b")} | ${caught("c")} | ${dropped("d")}")
"#;

/// ML-flavor twin of [`DROP_RESUMED_OSP`].
const DROP_RESUMED_OSPML: &str = r#"
effect Fail
    control abort fail : string => never
effect Tell
    control tell : string => string
effect Ask
    control ask : string => string

asked (tag, items) =
    handle Ask
        ask q =>
            rest = resume "${q}!"
            "wrapped ${rest}"
        finally => print "finally ${tag} ${items}"
    got = perform Ask.ask tag
    perform Tell.tell "after ${got}"

effect Store
    get : Unit => int

failing tag =
    handle Ask
        ask q => perform Fail.fail "arm ${q}"
        finally => print "finally ${tag}"
    handle Store
        get => 1
        finally => match (try intDiv 10 0)
            Success value => print "bad ${value}"
            Failure _ => print "recovered ${tag}"
    _ = perform Store.get ()
    perform Ask.ask tag

told tag =
    handle Tell
        tell why => resume "told ${why}"
    asked (tag, [tag])

dropped tag =
    handle Tell
        tell why => "dropped ${why}"
    asked (tag, [tag, tag])

caught tag =
    handle Fail
        fail why => "caught ${why}"
    "${failing tag} never"

print "${told "a"} | ${dropped "b"} | ${caught "c"} | ${dropped "d"}"
"#;

/// An outer arm that drops a continuation an inner arm resumed, or an abort
/// raised in an inner arm, unwinds every activation once: each `finally` runs,
/// the inner continuation is freed exactly once (it was freed twice and
/// crashed), and ARC ends with nothing live. [MULTI-COST-ABORT]
/// [EFFECTS-FINALIZATION] [EFFECTS-RESUME-NESTING]
#[test]
fn dropping_a_continuation_an_inner_arm_resumed_unwinds_every_activation_once() {
    assert_both(
        "drop_resumed_continuation",
        DROP_RESUMED_OSP,
        DROP_RESUMED_OSPML,
        "finally a [\"a\"]\nfinally b [\"b\", \"b\"]\nrecovered c\nfinally c\nfinally d [\"d\", \"d\"]\n\
         wrapped told after a! | dropped after b! | caught arm c | dropped after d!\n",
    );
}
