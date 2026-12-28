//! `use x <- f(a)` is `f(a, fn(x) => <the rest of the block>)` and nothing
//! else. [BLOCK-USE]
//!
//! Random blocks are written twice from one tree: with `use`, and by hand with
//! the callback. Both must read as the same program, so the rest goes to that
//! one call, as its last argument, and to no other place.
use osprey_ast::canonical::without_positions;
use osprey_syntax::{parse_program_with_flavor, Flavor};

/// The block's statements, and its value when it ends in one.
struct Block(Vec<Step>, Option<Box<Term>>);

enum Step {
    Let(usize, Term),
    Do(Term),
    /// The binders and the call before the rest of the block.
    Use(Vec<Option<usize>>, Term),
    /// A handler over the rest of the block.
    Handle(Term),
}

enum Term {
    Name(usize),
    Number(usize),
    /// The function, by number, and its arguments.
    Call(usize, Vec<Term>),
    /// The value a method is called on, and its arguments.
    Method(Box<Term>, Vec<Term>),
    Lambda(usize, Block),
    If(Box<Term>, Block, Block),
    Match(Box<Term>, Block, Block),
    Braces(Block),
}

/// Numbers that look random and are the same on every run (Marsaglia's xorshift).
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u64::try_from(sides).map_or(0, |sides| usize::try_from(self.0 % sides).unwrap_or(0))
    }
}

fn terms(dice: &mut Dice, depth: usize) -> Vec<Term> {
    (0..dice.roll(3)).map(|_| term(dice, depth)).collect()
}

fn call(dice: &mut Dice, depth: usize) -> Term {
    if dice.roll(4) == 0 {
        Term::Method(Box::new(Term::Name(dice.roll(4))), terms(dice, depth))
    } else {
        Term::Call(dice.roll(4), terms(dice, depth))
    }
}

fn term(dice: &mut Dice, depth: usize) -> Term {
    if depth == 0 {
        return match dice.roll(2) {
            0 => Term::Name(dice.roll(4)),
            _ => Term::Number(dice.roll(10)),
        };
    }
    let below = depth - 1;
    match dice.roll(9) {
        0 => Term::Number(dice.roll(10)),
        1 => Term::Name(dice.roll(4)),
        2 => Term::Lambda(dice.roll(4), block(dice, below)),
        3 => Term::If(
            Box::new(term(dice, 0)),
            block(dice, below),
            block(dice, below),
        ),
        4 => Term::Match(
            Box::new(term(dice, 0)),
            block(dice, below),
            block(dice, below),
        ),
        5 => Term::Braces(block(dice, below)),
        _ => call(dice, below),
    }
}

fn block(dice: &mut Dice, depth: usize) -> Block {
    let steps: Vec<Step> = (0..dice.roll(4)).map(|_| step(dice, depth)).collect();
    let needs_a_value = matches!(steps.last(), None | Some(Step::Use(..) | Step::Handle(_)));
    let value = (needs_a_value || dice.roll(4) > 0).then(|| Box::new(ending(dice, depth)));
    Block(steps, value)
}

fn step(dice: &mut Dice, depth: usize) -> Step {
    match dice.roll(6) {
        0 => Step::Let(dice.roll(4), term(dice, depth)),
        1 => Step::Do(call(dice, depth)),
        2 => Step::Handle(term(dice, 0)),
        _ => {
            let binders = (0..dice.roll(3)).map(|at| (dice.roll(5) > 0).then_some(at));
            Step::Use(binders.collect(), call(dice, depth))
        }
    }
}

/// A block's value. One that opens with `{` or `(` would join the line above.
fn ending(dice: &mut Dice, depth: usize) -> Term {
    match term(dice, depth) {
        Term::Braces(_) | Term::Lambda(..) => call(dice, depth),
        other => other,
    }
}

/// How a `use` is written.
#[derive(Clone, Copy, PartialEq)]
enum Spelling {
    Use,
    ByHand,
}

impl Spelling {
    fn block(self, Block(steps, value): &Block) -> String {
        format!("{{\n{}\n}}", self.items(steps, value.as_deref()))
    }

    fn items(self, steps: &[Step], value: Option<&Term>) -> String {
        let Some((first, rest)) = steps.split_first() else {
            return value.map_or_else(String::new, |value| self.term(value));
        };
        let after = self.items(rest, value);
        match first {
            Step::Let(name, given) => format!("let v{name} = {}\n{after}", self.term(given)),
            Step::Do(call) => format!("{}\n{after}", self.term(call)),
            Step::Handle(answer) => {
                format!("handle E {{ ask => {} }}\n{after}", self.term(answer))
            }
            Step::Use(names, call) => self.using(names, call, &after),
        }
    }

    fn using(self, names: &[Option<usize>], call: &Term, after: &str) -> String {
        let names: Vec<String> = names
            .iter()
            .map(|name| name.map_or_else(|| "_".to_owned(), |name| format!("v{name}")))
            .collect();
        let names = names.join(", ");
        if self == Self::Use {
            return format!("use {names} <- {}\n{after}", self.term(call));
        }
        self.called(call, Some(format!("fn({names}) => {{\n{after}\n}}")))
    }

    /// `call` with `last` after its other arguments.
    fn called(self, call: &Term, last: Option<String>) -> String {
        let (head, given) = match call {
            Term::Call(function, given) => (format!("f{function}"), given),
            Term::Method(on, given) => (format!("{}.go", self.term(on)), given),
            other => return self.term(other),
        };
        let given = given.iter().map(|one| self.term(one)).chain(last);
        format!("{head}({})", given.collect::<Vec<_>>().join(", "))
    }

    fn term(self, term: &Term) -> String {
        match term {
            Term::Name(name) => format!("v{name}"),
            Term::Number(number) => number.to_string(),
            Term::Call(..) | Term::Method(..) => self.called(term, None),
            Term::Lambda(name, body) => format!("fn(v{name}) => {}", self.block(body)),
            Term::If(asked, yes, no) => {
                format!(
                    "if {} {} else {}",
                    self.term(asked),
                    self.block(yes),
                    self.block(no)
                )
            }
            Term::Match(on, one, other) => format!(
                "match {} {{\n1 => {}\n_ => {}\n}}",
                self.term(on),
                self.block(one),
                self.block(other)
            ),
            Term::Braces(inner) => self.block(inner),
        }
    }
}

fn read(block: &str) -> String {
    let source = format!("fn go(v0, v1, v2, v3) = {block}\n");
    let parsed = parse_program_with_flavor(&source, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}\n{source}", parsed.errors);
    without_positions(&parsed.program)
}

#[test]
fn the_rest_of_a_block_goes_to_the_call_as_its_last_argument_and_nowhere_else() {
    let mut dice = Dice(0x2545_F491_4F6C_DD1D);
    let (mut uses, mut wrong) = (0, Vec::new());
    for _ in 0..600 {
        let block = block(&mut dice, 3);
        let (short, long) = (Spelling::Use.block(&block), Spelling::ByHand.block(&block));
        uses += short.matches("<-").count();
        if read(&short) != read(&long) {
            wrong.push(format!("{short}\nis not\n{long}"));
        }
    }
    let shortest = wrong.iter().min_by_key(|pair| pair.len());
    assert!(
        wrong.is_empty(),
        "{} differ, such as {shortest:?}",
        wrong.len()
    );
    assert!(uses > 1500, "{uses} uses are too few to say anything");
}

/// A `use` with nothing to pass, nothing to pass it to, or no block to take it from.
const REFUSED: &[(&str, &str)] = &[
    ("use x <- f(1)\nx", "is not inside a block"),
    ("fn go() = {\n use x <- f(1)\n}", "has no code after it"),
    (
        "fn go() = {\n use x <- f(1)\n // a comment is no code\n}",
        "has no code after it",
    ),
    (
        "fn go() = {\n use x <- f(1)\n use y <- f(x)\n}",
        "has no code after it",
    ),
    ("fn go() = {\n use x <- f\n x\n}", "has no call after"),
    ("fn go() = {\n use x <- 1\n x\n}", "has no call after"),
    (
        "fn go() = {\n use x <- f(1).field\n x\n}",
        "has no call after",
    ),
    ("fn go() = {\n use x <- f(1)[0]\n x\n}", "has no call after"),
    (
        "fn go() = {\n use x <- 1 + f(1)\n x\n}",
        "has no call after",
    ),
    (
        "fn go() = {\n use x <- 1 |> f()\n x\n}",
        "has no call after",
    ),
    ("fn go() = {\n use x <- -f(1)\n x\n}", "has no call after"),
    (
        "fn go() = {\n use x <- spawn f(1)\n x\n}",
        "has no call after",
    ),
    (
        "fn go() = {\n use x <- match 1 { _ => f(1) }\n x\n}",
        "has no call after",
    ),
    (
        "fn go() = {\n use x <- { f(1) }\n x\n}",
        "has no call after",
    ),
    (
        "fn go() = {\n use x <- fn() => f(1)\n x\n}",
        "has no call after",
    ),
];

#[test]
fn a_use_without_a_block_a_rest_or_a_call_is_refused() {
    for (source, reason) in REFUSED {
        let errors = parse_program_with_flavor(source, Flavor::Default).errors;
        assert!(
            errors.iter().any(|error| error.message.contains(reason)),
            "{errors:?}\n{source}"
        );
    }
}
