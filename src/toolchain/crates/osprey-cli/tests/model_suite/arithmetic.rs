//! Every operator answers the exact number or raises the right fault, for
//! every pair of edge values at every width, and for every pair at all of the
//! 8-bit types. [ARITH-EFFECT-OPS], [TYPE-NUMERIC-ARITH-WIDTH]
use crate::fault::Fault;
use crate::integers::{Operator, Width, INT, LETTER, OPERATORS, WIDTHS};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Numbers where a width, a sign or a product changes its answer.
fn edges(width: Width) -> Vec<i128> {
    let root = if width.most > 1 << 40 {
        3_037_000_499
    } else {
        181
    };
    let near = [width.least, 0, width.most, root, -root, 10, -10];
    let halves = [
        width.least / 2,
        width.most / 2,
        width.most / 3,
        1 << 31,
        1 << 32,
    ];
    let all: BTreeSet<i128> = near
        .into_iter()
        .chain(halves)
        .flat_map(|at| [at - 1, at, at + 1])
        .filter(|at| width.fitted(*at).is_ok())
        .collect();
    all.into_iter().collect()
}

fn shown(answer: Result<i128, Fault>) -> String {
    answer.map_or_else(
        |fault| fault.letter().to_owned(),
        |number| number.to_string(),
    )
}

fn row(lefts: &[i128], answer: impl Fn(i128) -> Result<i128, Fault>) -> String {
    let answers: Vec<String> = lefts.iter().map(|left| shown(answer(*left))).collect();
    answers.join(" ")
}

const SHOWN: &str = "fn shown(r) = match r {\n Success { value } => \"${value}\"\n Error { message } => letter(message)\n}\n";

/// A program and the lines it must print.
struct Written {
    source: String,
    expected: Vec<String>,
}

impl Written {
    fn new() -> Self {
        Self {
            source: format!("{LETTER}{SHOWN}"),
            expected: Vec::new(),
        }
    }

    fn add(&mut self, code: &str) {
        let written = writeln!(self.source, "{code}");
        assert!(written.is_ok(), "a string takes any text");
    }

    fn numbers(&mut self, name: &str, width: Width, numbers: &[i128]) {
        let numbers: Vec<String> = numbers.iter().map(ToString::to_string).collect();
        self.add(&format!(
            "let {name}: List<{}> = [{}]",
            width.name,
            numbers.join(", ")
        ));
    }

    /// Each operator on two operands that only the run knows.
    fn operands(&mut self, width: Width, numbers: &[i128]) {
        let ty = width.name;
        self.numbers(&format!("all_{ty}"), width, numbers);
        for operator in OPERATORS {
            let name = format!("{operator:?}_{ty}");
            self.add(&format!(
                "fn go{name}(a: {ty}, b: {ty}) = shown(try {})\nlet _p{name} = mapList(all_{ty}, fn(b) => print(join(mapList(all_{ty}, fn(a) => go{name}(a, b)), \" \")))",
                operator.written("a", "b")
            ));
            for right in numbers {
                let answer = |left| operator.answer(width, left, *right);
                self.expected.push(row(numbers, answer));
            }
        }
    }

    /// Each operator with one operand written in the program, which the
    /// compiler may use to leave a check out.
    fn literal(&mut self, width: Width, numbers: &[i128], literal: i128) {
        let at = self.expected.len();
        let ty = width.name;
        for (side, operator) in OPERATORS
            .iter()
            .enumerate()
            .flat_map(|one| [(true, one), (false, one)])
            .map(|(right, (nth, op))| ((right, nth), *op))
        {
            let (right, nth) = side;
            let fixed = literal.to_string();
            let written = if right {
                operator.written("a", &fixed)
            } else {
                operator.written(&fixed, "a")
            };
            let name = format!("{at}_{nth}_{right}");
            self.add(&format!(
                "fn lit{name}(a: {ty}) = shown(try {written})\nprint(join(mapList(all_{ty}, lit{name}), \" \"))"
            ));
            self.expected.push(row(numbers, |other| {
                if right {
                    operator.answer(width, other, literal)
                } else {
                    operator.answer(width, literal, other)
                }
            }));
        }
    }

    fn one_operand(&mut self, width: Width, numbers: &[i128]) {
        let ty = width.name;
        self.add(&format!(
            "fn neg_{ty}(a: {ty}) = shown(try (-a))\nprint(join(mapList(all_{ty}, neg_{ty}), \" \"))\nfn abs_{ty}(a: {ty}) = shown(try abs(a))\nprint(join(mapList(all_{ty}, abs_{ty}), \" \"))"
        ));
        self.expected
            .push(row(numbers, |a| Operator::Subtract.answer(width, 0, a)));
        self.expected.push(row(numbers, |a| width.fitted(a.abs())));
    }
}

#[test]
fn every_operator_is_exact_or_faults_on_every_pair_of_edge_values() {
    let mut program = Written::new();
    for width in WIDTHS {
        let numbers = edges(*width);
        program.operands(*width, &numbers);
        program.one_operand(*width, &numbers);
    }
    crate::prints::assert_prints("arithmetic_edges", &program.source, &program.expected);
}

#[test]
fn every_operator_is_exact_or_faults_with_an_operand_the_compiler_can_see() {
    let mut program = Written::new();
    for width in WIDTHS {
        let numbers = edges(*width);
        program.numbers(&format!("all_{}", width.name), *width, &numbers);
        for literal in [width.least, -1, 0, 1, 2, width.most] {
            if width.fitted(literal).is_ok() {
                program.literal(*width, &numbers, literal);
            }
        }
    }
    crate::prints::assert_prints("arithmetic_literals", &program.source, &program.expected);
}

/// All 65,536 pairs of each 8-bit type, for each operator.
#[test]
fn every_operator_is_exact_or_faults_on_every_pair_of_bytes() {
    let mut program = Written::new();
    for width in WIDTHS.iter().filter(|width| width.most < 256) {
        let numbers: Vec<i128> = (width.least..=width.most).collect();
        program.operands(*width, &numbers);
    }
    assert_eq!(
        program.expected.len(),
        2 * 5 * 256,
        "both 8-bit types were tried"
    );
    crate::prints::assert_prints("arithmetic_bytes", &program.source, &program.expected);
}

/// The model itself, on answers worked out by hand.
#[test]
fn the_model_agrees_with_answers_worked_out_by_hand() {
    let least = INT.least;
    let known = [
        (Operator::Add, INT.most, 1, Err(Fault::Overflow)),
        (Operator::Subtract, least, 1, Err(Fault::Overflow)),
        (
            Operator::Multiply,
            3_037_000_500,
            3_037_000_500,
            Err(Fault::Overflow),
        ),
        (
            Operator::Multiply,
            -3_037_000_499,
            3_037_000_499,
            Ok(-9_223_372_030_926_249_001),
        ),
        (Operator::Divide, -7, 2, Ok(-3)),
        (Operator::Divide, least, -1, Err(Fault::Overflow)),
        (Operator::Divide, 0, 0, Err(Fault::DivideByZero)),
        (Operator::Remainder, -7, 2, Ok(-1)),
        (Operator::Remainder, least, -1, Ok(0)),
        (Operator::Remainder, 5, 0, Err(Fault::RemainderByZero)),
    ];
    for (operator, left, right, answer) in known {
        assert_eq!(
            operator.answer(INT, left, right),
            answer,
            "{operator:?} {left} {right}"
        );
    }
}
