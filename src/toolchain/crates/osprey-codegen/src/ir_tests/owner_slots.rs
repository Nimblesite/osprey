//! Every edge out of a function names every owner slot it has. So the number
//! of slots, not of statements, decides how fast that code grows (#936).
use super::*;

/// The owner slots of `header` once `count` of `statement` stand in its body.
fn slots(
    head: &str,
    statement: impl Fn(usize) -> String,
    tail: &str,
    header: &str,
    count: usize,
) -> usize {
    let lines: Vec<String> = (0..count).map(statement).collect();
    let ir = module(&format!("{head}\n{}\n{tail}\n", lines.join("\n")));
    function_body(&ir, header).matches("= alloca i8*\n").count()
}

/// Assert that four times the statements take no more slots.
fn slots_stay(head: &str, statement: impl Fn(usize) -> String, tail: &str, header: &str) {
    let few = slots(head, &statement, tail, header, 5);
    let many = slots(head, &statement, tail, header, 20);
    assert!(few > 0, "the statements own nothing, so this shows nothing");
    assert_eq!(few, many, "20 statements take more owner slots than 5");
}

const TWICE: &str =
    "fn twice(work) = \"${work()} ${work()}\"\nfn f(a: int, b: int) = toString(wrapAdd(a, b))";

#[test]
fn a_later_statement_takes_the_slots_an_earlier_one_emptied() {
    let print = |at| format!("print(twice(fn() => f({at}, 1)))");
    slots_stay(TWICE, print, "", "define i32 @main(");
}

#[test]
fn a_binding_leaves_its_slot_after_its_last_use() {
    let bind = |at| format!("let text{at} = f({at}, 1)\nprint(\"${{text{at}}}!\")");
    slots_stay(TWICE, bind, "", "define i32 @main(");
}

#[test]
fn bindings_that_live_on_keep_a_slot_each() {
    let bind = |at| format!("let text{at} = f({at}, 1)");
    let uses: Vec<String> = (0..20).map(|at| format!("${{text{at}}}")).collect();
    let few = slots(
        TWICE,
        bind,
        &format!("print(\"{}\")", uses[..5].join("")),
        "define i32 @main(",
        5,
    );
    let many = slots(
        TWICE,
        bind,
        &format!("print(\"{}\")", uses.join("")),
        "define i32 @main(",
        20,
    );
    assert!(
        many >= few + 15,
        "{many} slots for 20 texts alive at once, {few} for 5"
    );
}
