use super::*;

/// Each operator, and LLVM's name for it on two signed words.
const OPERATORS: [(&str, &str); 6] = [
    ("==", "eq"),
    ("!=", "ne"),
    ("<", "slt"),
    ("<=", "sle"),
    (">", "sgt"),
    (">=", "sge"),
];

/// The number stands where the program has it, whichever side that is, and both ends of `int` come through whole.
/// Implements [INT-COMPARE-CODE].
#[test]
fn a_comparison_names_the_number_that_the_program_writes() {
    let numbers = [
        "0",
        "7",
        "-1",
        "9223372036854775807",
        "-9223372036854775807",
    ];
    for (operator, code) in OPERATORS {
        for number in numbers {
            let ir = module(&format!(
                "fn right(x: int) -> bool = x {operator} ({number})\n\
                 fn left(x: int) -> bool = ({number}) {operator} x\n\
                 fn both(x: int) -> bool = ({number}) {operator} 5\n"
            ));
            for (function, operands) in [
                ("right", format!("%$p0, {number}")),
                ("left", format!("{number}, %$p0")),
                ("both", format!("{number}, 5")),
            ] {
                let body = function_body(&ir, &format!("@{function}(i64 %$p0)"));
                shows(&body, &[&format!("icmp {code} i64 {operands}\n")]);
            }
        }
    }
}

/// What the generated code is not about keeps its own comparison: another width, no sign, a `float`, and two variables.
#[test]
fn a_comparison_of_anything_else_is_not_one_of_two_words() {
    for (ty, number, wanted) in [
        ("int32", "5", "icmp slt i32 "),
        ("uint32", "5", "icmp ult i32 "),
        ("float", "5.0", "fcmp olt double "),
    ] {
        let ir = module(&format!("fn below(x: {ty}) -> bool = x < {number}\n"));
        shows(&ir, &[wanted]);
    }
    let ir = module("fn below(x: int, y: int) -> bool = x < y\n");
    shows(&ir, &["icmp slt i64 %$p0, %$p1\n"]);
}

/// A side that is worked out first is compared from its register.
#[test]
fn a_worked_out_side_is_compared_from_its_register() {
    let ir = module("fn far(x: int) -> bool = abs(x) > 41\n");
    let body = function_body(&ir, "@far(");
    let line = body
        .lines()
        .find(|line| line.contains("icmp sgt i64 %"))
        .unwrap_or_default();
    assert!(line.ends_with(", 41"), "{body}");
}
