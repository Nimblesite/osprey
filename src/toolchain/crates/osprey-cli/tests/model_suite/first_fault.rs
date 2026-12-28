//! The first fault ends the expression, nothing after it runs, and its kind
//! reaches the `try` around the call. [ERR-MODEL-SEVEN], [ARITH-CHECKED]
//!
//! Random expressions note some of their operands in a trail. The model runs
//! the same expression from left to right and stops where the first operator
//! has no answer. Trail and answer must both agree.
use crate::dice::Dice;
use crate::fault::Fault;
use crate::integers::{Operator, INT, LETTER, OPERATORS};
use std::fmt::Write as _;

enum Tree {
    Number(i128),
    /// One of the function's two parameters.
    Given(usize),
    Operator(Operator, Box<Tree>, Box<Tree>),
    Negated(Box<Tree>),
    /// Puts its number in the trail and answers it.
    Noted(usize, Box<Tree>),
    /// Handed to a function, or to a closure, that works on it.
    Handed(Way, Box<Tree>),
    /// Both arguments of one call.
    Pair(Box<Tree>, Box<Tree>),
    /// `if a < b { c } else { d }`.
    Chosen(Box<[Tree; 4]>),
    /// `try (a) ?: b`.
    OrElse(Box<Tree>, Box<Tree>),
    /// A fault caught here is a number from then on.
    Caught(Box<Tree>),
    /// The sum of a list of three, each worked out before the list exists.
    Listed(Box<[Tree; 3]>),
}

#[derive(Clone, Copy)]
enum Way {
    /// A function adds one to it, checked.
    Function,
    /// A closure that captured the parameters does.
    Closure,
    /// A function that fails only after its own call has come back.
    Deep,
    /// Two functions that call each other, each with faults of its own.
    Turns,
}

const WAYS: &[(Way, &str)] = &[
    (Way::Function, "added"),
    (Way::Closure, "held"),
    (Way::Deep, "deep"),
    (Way::Turns, "turns"),
];

/// What `turns` answers: `there` at odd depths and `back` at even ones.
fn turns(number: i128, left: i128) -> Result<i128, Fault> {
    if left == 0 {
        return Operator::Divide.answer(INT, 100, number);
    }
    if left % 2 == 1 {
        let inner = turns(INT.fitted(number - 1)?, left - 1)?;
        Operator::Remainder.answer(INT, inner, number)
    } else {
        let inner = turns(number, left - 1)?;
        INT.fitted(inner * number)
    }
}

const NUMBERS: &[i128] = &[0, 1, -1, 2, 3, 7, INT.most, INT.least, 3_037_000_500];

fn tree(dice: &mut Dice, depth: usize) -> Tree {
    if depth == 0 {
        return match dice.roll(3) {
            0 => Tree::Given(dice.roll(2)),
            _ => Tree::Number(dice.pick(NUMBERS, 0)),
        };
    }
    let below = |dice: &mut Dice| tree(dice, depth - 1);
    let boxed = |dice: &mut Dice| Box::new(tree(dice, depth - 1));
    match dice.roll(14) {
        0..=4 => {
            let operator = dice.pick(OPERATORS, Operator::Add);
            Tree::Operator(operator, boxed(dice), boxed(dice))
        }
        5 => Tree::Negated(boxed(dice)),
        6..=7 => Tree::Noted(dice.roll(100), boxed(dice)),
        8 => Tree::Handed(dice.pick(WAYS, (Way::Function, "added")).0, boxed(dice)),
        9 => Tree::Pair(boxed(dice), boxed(dice)),
        10 => Tree::Chosen(Box::new([
            below(dice),
            below(dice),
            below(dice),
            below(dice),
        ])),
        11 => Tree::OrElse(boxed(dice), boxed(dice)),
        12 => Tree::Caught(boxed(dice)),
        _ => Tree::Listed(Box::new([below(dice), below(dice), below(dice)])),
    }
}

/// One run of the model: the parameters, and what was noted so far.
struct Run {
    given: [i128; 2],
    trail: String,
}

impl Run {
    fn answer(&mut self, tree: &Tree) -> Result<i128, Fault> {
        match tree {
            Tree::Number(number) => Ok(*number),
            Tree::Given(at) => Ok(self.given.get(*at).copied().unwrap_or_default()),
            Tree::Operator(operator, left, right) => {
                let (left, right) = (self.answer(left)?, self.answer(right)?);
                operator.answer(INT, left, right)
            }
            Tree::Negated(inner) => {
                let number = self.answer(inner)?;
                INT.fitted(-number)
            }
            Tree::Noted(mark, inner) => {
                let number = self.answer(inner)?;
                self.trail.push_str(&mark.to_string());
                self.trail.push(';');
                Ok(number)
            }
            Tree::Handed(way, inner) => {
                let number = self.answer(inner)?;
                match way {
                    Way::Function => INT.fitted(number + 1),
                    Way::Closure => INT.fitted(number + self.given[0]),
                    Way::Deep => INT.fitted(number + 3),
                    Way::Turns => turns(number, 3),
                }
            }
            Tree::Pair(left, right) => {
                let (left, right) = (self.answer(left)?, self.answer(right)?);
                INT.fitted(left - right)
            }
            Tree::Chosen(parts) => {
                let [a, b, yes, no] = parts.as_ref();
                let less = self.answer(a)? < self.answer(b)?;
                self.answer(if less { yes } else { no })
            }
            Tree::OrElse(first, second) => self.answer(first).or_else(|_| self.answer(second)),
            Tree::Caught(inner) => Ok(self.answer(inner).unwrap_or_else(|fault| match fault {
                Fault::Overflow => 11,
                Fault::DivideByZero => 12,
                Fault::RemainderByZero => 13,
            })),
            Tree::Listed(parts) => {
                let [a, b, c] = parts.as_ref();
                let numbers = [self.answer(a)?, self.answer(b)?, self.answer(c)?];
                numbers
                    .into_iter()
                    .try_fold(0, |sum, number| INT.fitted(sum + number))
            }
        }
    }
}

fn written(tree: &Tree) -> String {
    match tree {
        // The checker works out constants and refuses one that overflows.
        Tree::Number(number) if number.abs() > 9 => format!("big({number})"),
        Tree::Number(number) => format!("({number})"),
        Tree::Given(at) => format!("g{at}"),
        Tree::Operator(operator, left, right) => operator.written(&written(left), &written(right)),
        Tree::Negated(inner) => format!("(-{})", written(inner)),
        Tree::Noted(mark, inner) => format!("noted({}, {mark})", written(inner)),
        Tree::Handed(way, inner) => {
            let name = match way {
                Way::Function => "added",
                Way::Closure => "held",
                Way::Deep => "deep",
                Way::Turns => "turns",
            };
            format!("{name}({})", written(inner))
        }
        Tree::Pair(left, right) => format!("apart({}, {})", written(left), written(right)),
        Tree::Chosen(parts) => {
            let [a, b, yes, no] = parts.each_ref().map(written);
            format!("(if {a} < {b} {{ {yes} }} else {{ {no} }})")
        }
        Tree::OrElse(first, second) => format!("((try {}) ?: {})", written(first), written(second)),
        Tree::Caught(inner) => format!("caught(try {})", written(inner)),
        Tree::Listed(parts) => {
            let [a, b, c] = parts.each_ref().map(written);
            format!("total([{a}, {b}, {c}])")
        }
    }
}

/// `deep` adds one three times, each after the call inside it came back.
const HELPERS: &str = "effect Trail { note: fn(int) -> Unit }\n\
fn noted(k, mark) = {\n perform Trail.note(mark)\n k\n}\n\
fn big(k) = k\n\
fn added(k) = k + 1\n\
fn rising(k, left) = if left > 0 { rising(k, left - 1) + 1 } else { k }\n\
fn deep(k) = rising(k, 3)\n\
fn there(k, left) = back(k - 1, left - 1) % k\n\
fn back(k, left) = if left > 0 { there(k, left - 1) * k } else { intDiv(100, k) }\n\
fn turns(k) = there(k, 3)\n\
fn apart(a, b) = a - b\n\
fn total(numbers) = foldList(numbers, 0, fn(sum, k) => sum + k)\n\
fn caught(r) = match r {\n Success { value } => value\n Error { message } => match message.kind {\n  Overflow => 11\n  DivideByZero => 12\n  RemainderByZero => 13\n }\n}\n\
fn shown(r) = match r {\n Success { value } => \"${value}\"\n Error { message } => letter(message)\n}\n\
fn recorded(work) = {\n mut trail = \"\"\n handle Trail { note mark => { trail = \"${trail}${mark};\" } }\n let answer = shown(try work())\n \"${trail} ${answer}\"\n}\n";

const GIVEN: &[[i128; 2]] = &[[0, 1], [5, -3], [INT.most, 2], [INT.least, -1]];

/// A program of `count` random expressions, each run on every pair of [`GIVEN`].
fn program(seed: u64, count: usize) -> (String, Vec<String>) {
    let mut dice = Dice(seed);
    let mut source = format!("{LETTER}{HELPERS}");
    let mut expected = Vec::new();
    for at in 0..count {
        let tree = tree(&mut dice, 4);
        let wrote = writeln!(
            source,
            "fn work{at}(g0: int, g1: int) = {{\n let held = fn(k) => k + g0\n {}\n}}\nfn show{at}() = {{",
            written(&tree)
        );
        assert!(wrote.is_ok(), "a string takes any text");
        for given in GIVEN {
            let mut run = Run {
                given: *given,
                trail: String::new(),
            };
            let answer = run.answer(&tree);
            let answer = answer.map_or_else(
                |fault| fault.letter().to_owned(),
                |number| number.to_string(),
            );
            expected.push(format!("{} {answer}", run.trail));
            let wrote = writeln!(
                source,
                " print(recorded(fn() => work{at}({}, {})))",
                given[0], given[1]
            );
            assert!(wrote.is_ok(), "a string takes any text");
        }
        let wrote = writeln!(source, "}}\nshow{at}()");
        assert!(wrote.is_ok(), "a string takes any text");
    }
    (source, expected)
}

#[test]
fn the_first_fault_ends_a_random_expression_and_its_kind_arrives() {
    let (source, expected) = program(0x5DEE_CE66_D1CE_4E5B, 250);
    let ends = |letter: &str| {
        expected
            .iter()
            .filter(|line| line.ends_with(letter))
            .count()
    };
    for letter in ["O", "D", "R"] {
        assert!(
            ends(letter) > 20,
            "only {} runs end with {letter}",
            ends(letter)
        );
    }
    crate::prints::assert_prints("first_fault", &source, &expected);
}
