//! A chain of row-declared methods on a receiver whose type is inferred
//! ([EFFECTS-FIELD-ROWS]): each link is a call through a field whose row its
//! declaration writes, so the chain is proven as one link is.
use crate::effect_rows_tests::{assert_accepted, assert_rejected_with};

/// A reply whose methods each answer another reply, as a response builder's do.
const REPLY: &str = "type Reply = { code: int, status: fn(int) -> Reply ![], send: fn(string) -> Reply ![] }\n\
    fn reply(code) = Reply { code: code, status: fn(c) => reply(c), send: fn(text) => reply(code) }\n\
    fn route(handler) = handler(reply(200))\n";

const UNTRACKED: &str = "a function value is called whose effects cannot be tracked";

#[test]
fn a_method_chain_on_an_unannotated_parameter_is_proven_as_one_call_is() {
    for handler in [
        "fn named(res) = res.send(\"absent\")",
        "fn named(res: Reply) = res.status(404).send(\"absent\")",
        "fn named(res) = res.status(404).send(\"absent\")",
        "fn named(res) = res.status(404).status(410).send(\"absent\")",
        "fn named(res) = {\n    let refused = res.status(404)\n    refused.send(\"absent\")\n}",
    ] {
        for entry in [
            "print(toString(route(named).code))",
            "print(toString(named(reply(200)).code))",
            "print(toString(route(fn(res) => named(res)).code))",
        ] {
            assert_accepted(&format!("{REPLY}{handler}\n{entry}\n"));
        }
    }
}

#[test]
fn a_chain_continued_by_the_caller_is_proven() {
    assert_accepted(&format!(
        "{REPLY}fn refuse(res) = res.status(404)\nprint(toString(route(refuse).send(\"absent\").code))\n"
    ));
    assert_accepted(&format!(
        "{REPLY}print(toString(reply(200).status(404).send(\"absent\").code))\n"
    ));
}

/// The row is what is trusted, never the chain: a link whose field declares no
/// row and whose value is lost stays unproven.
#[test]
fn a_chain_through_a_field_with_no_written_row_stays_unproven() {
    let unwritten =
        "type Loose = { code: int, next: fn(int) -> Loose, send: fn(string) -> Loose }\n\
        extern fn foreign() -> Loose\n\
        fn route(handler) = handler(foreign())\n\
        fn named(res) = res.next(404).send(\"absent\")\n\
        print(toString(route(named).code))\n";
    assert_rejected_with(unwritten, &[UNTRACKED]);
}

/// A link's declared row is still charged: a method that performs is refused
/// at entry for the operation its row names.
#[test]
fn a_chain_link_with_a_declared_effect_is_still_charged() {
    let performing = "effect Audit { note: fn(string) -> Unit }\n\
        type Noted = { code: int, status: fn(int) -> Noted ![Audit], send: fn(string) -> Noted ![] }\n\
        fn noted(code) = Noted { code: code, status: fn(c) => { perform Audit.note(\"s\")\n noted(c) }, send: fn(text) => noted(code) }\n\
        fn route(handler) = handler(noted(200))\n\
        fn named(res) = res.status(404).send(\"absent\")\n\
        print(toString(route(named).code))\n";
    assert_rejected_with(performing, &["Audit.note"]);
}
