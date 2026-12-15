use osprey_types::{names, Type};

#[test]
fn first_order_result_sharing_ignores_the_phantom_error_channel() {
    let result = Type::con(names::RESULT, vec![Type::con("Term", vec![]), Type::Var(0)]);
    assert!(super::closed_first_order(&result));
}

#[test]
fn result_sharing_still_requires_a_concrete_first_order_success_value() {
    let unresolved = Type::con(names::RESULT, vec![Type::Var(0), Type::Var(1)]);
    let closure = Type::Fun {
        params: vec![],
        ret: Box::new(Type::con(names::INT, vec![])),
    };
    let higher_order = Type::con(names::RESULT, vec![closure, Type::Var(0)]);
    let fiber = Type::con(names::FIBER, vec![Type::con(names::STRING, vec![])]);
    assert!(!super::closed_first_order(&unresolved));
    assert!(!super::closed_first_order(&higher_order));
    assert!(!super::closed_first_order(&fiber));
}

pub(crate) fn fanout_helpers() -> String {
    use std::fmt::Write;
    (1..=8).fold(String::new(), |mut source, depth| {
        let previous = if depth == 1 {
            "leaf".into()
        } else {
            format!("l{}", depth - 1)
        };
        writeln!(
            source,
            "fn l{depth}(x) = \"${{{previous}(x)}}${{{previous}(x)}}\""
        )
        .expect("in-memory source");
        source
    })
}

#[test]
fn result_fanout_shares_after_budget_and_preserves_higher_order_calls() {
    let source = format!(
        "fn leaf(x) = x\n{}fn checked(x) = Success {{ value: trim(x) }}\nfn apply(f, x) = f(x)\nlet warm = l8(\"z\")\nlet a = checked(\" one \")\nlet b = checked(\" two \")\nlet c = apply(|x| => x + \"!\", \"three\")\nprint(\"${{warm}} ${{a ?: \"error\"}} ${{b ?: \"error\"}} ${{c}}\")\n",
        fanout_helpers()
    );
    let parsed = osprey_syntax::parse_program_for_path("result-fanout.osp", &source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let ir = crate::compile_program(&parsed.program).expect("Result fanout must compile");
    let definitions = symbol_lines(&ir, "define ", "@checked$mono");
    let calls = symbol_lines(&ir, "call ", "@checked$mono");
    assert_eq!(definitions, 1, "one shared checked body: {ir}");
    assert_eq!(calls, 2, "both calls reuse the same checked body: {ir}");
    assert!(
        !ir.contains("@apply$mono"),
        "higher-order aliases remain inline: {ir}"
    );
}

#[test]
fn curried_mutual_recursion_specializes_when_return_type_is_concrete() {
    let source = "\
fn ping(x) = fn(y) => match y {
    0 => listLength(x)
    _ => pong(x)(wrapSub(y, 1))
}
fn pong(x) = fn(y) => ping(x)(y)
fn main() = print(\"${ping([])(2)}\")
";
    let parsed = osprey_syntax::parse_program_for_path("curried-mutual-ok.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let errors = osprey_types::check_program(&parsed.program);
    assert!(errors.is_empty(), "{errors:?}");
    let ir = crate::compile_program(&parsed.program)
        .expect("curried mutual recursion with concrete return specializes");
    assert!(
        ir.contains("@ping$mono"),
        "expected @ping$mono in IR:\n{ir}"
    );
}

#[test]
fn curried_mutual_recursion_with_untyped_return_fails_closed_via_monofn() {
    let source = "\
fn ping(x) = fn(y) => match y {
    0 => x
    _ => pong(x)(wrapSub(y, 1))
}
fn pong(x) = fn(y) => ping(x)(y)
fn main() = print(\"${listLength(ping([])(2))}\")
";
    let parsed = osprey_syntax::parse_program_for_path("curried-mutual-err.osp", source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let errors = osprey_types::check_program(&parsed.program);
    assert!(errors.is_empty(), "{errors:?}");
    let err = crate::compile_program(&parsed.program)
        .expect_err("untyped curried mutual recursion must still fail closed");
    assert!(
        err.to_string()
            .contains("is recursive and its return type is not inferred"),
        "unexpected diagnostic: {err}"
    );
}

fn symbol_lines(ir: &str, operation: &str, symbol: &str) -> usize {
    ir.lines()
        .filter(|line| line.contains(operation) && line.contains(symbol))
        .count()
}
