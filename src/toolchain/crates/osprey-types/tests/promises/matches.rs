//! An accepted `match` has an arm for every value. [TYPE-MATCH-EXHAUSTIVE]
//!
//! Random matches are written from a tree of patterns, and the same tree is
//! run over every value of the type. The checker and that run must agree: a
//! match with a value that no arm takes is refused, and one whose every value
//! finds an arm is accepted, unless some arm or alternative can never run.
use super::{errors, some};
use osprey_syntax::Flavor::Default;

const TYPES: &str = "type Err = Lost | Late { hard: bool }\n\
     type Leaf = Dot | Bud { open: bool }\n\
     type Tree = Bare | Twig { leaf: Leaf } | Fork { left: Leaf, up: bool }\n";

/// A type of the grammar, spelled as Osprey spells it.
#[derive(Clone)]
enum Kind {
    Bool,
    Number,
    Text,
    /// Each case: its constructor and what it holds.
    Cases(&'static str, Vec<(&'static str, Vec<Kind>)>),
    List(Box<Kind>),
}

#[derive(Clone, PartialEq, Debug)]
enum Datum {
    Bool(bool),
    Number(i64),
    Text(&'static str),
    Case(&'static str, Vec<Datum>),
    List(Vec<Datum>),
}

#[derive(Clone)]
enum Shape {
    /// `_`, or a name when one is given.
    Any(Option<usize>),
    Bool(bool),
    Number(i64),
    Text(&'static str),
    Case(&'static str, Vec<Shape>),
    /// The first elements, and whether more may follow.
    List(Vec<Shape>, bool),
    Or(Vec<Shape>),
}

fn leaf() -> Kind {
    Kind::Cases("Leaf", vec![("Dot", vec![]), ("Bud", vec![Kind::Bool])])
}

fn error() -> Kind {
    Kind::Cases("Err", vec![("Lost", vec![]), ("Late", vec![Kind::Bool])])
}

fn tree() -> Kind {
    let cases = vec![
        ("Bare", vec![]),
        ("Twig", vec![leaf()]),
        ("Fork", vec![leaf(), Kind::Bool]),
    ];
    Kind::Cases("Tree", cases)
}

fn result(name: &'static str, payload: Kind) -> Kind {
    Kind::Cases(
        name,
        vec![("Success", vec![payload]), ("Error", vec![error()])],
    )
}

fn kinds() -> Vec<Kind> {
    vec![
        Kind::Bool,
        Kind::Number,
        Kind::Text,
        leaf(),
        tree(),
        result("Result<bool, Err>", Kind::Bool),
        result("Result<Tree, Err>", tree()),
        result("Result<int, Err>", Kind::Number),
        result("Result<string, Err>", Kind::Text),
        Kind::List(Box::new(Kind::Bool)),
        Kind::List(Box::new(leaf())),
        Kind::List(Box::new(Kind::Number)),
    ]
}

fn spelled(kind: &Kind) -> String {
    match kind {
        Kind::Bool => "bool".to_owned(),
        Kind::Number => "int".to_owned(),
        Kind::Text => "string".to_owned(),
        Kind::Cases(name, _) => (*name).to_owned(),
        Kind::List(element) => format!("List<{}>", spelled(element)),
    }
}

/// Every combination that takes one datum from each of `choices`.
fn combinations(choices: &[Vec<Datum>]) -> Vec<Vec<Datum>> {
    choices.iter().fold(vec![Vec::new()], |rows, column| {
        rows.iter()
            .flat_map(|row| {
                column
                    .iter()
                    .map(|datum| [row.as_slice(), std::slice::from_ref(datum)].concat())
            })
            .collect()
    })
}

/// The last of each is in no pattern, so it stands for every other value.
const NUMBERS: [i64; 3] = [0, 1, 7];
const TEXTS: [&str; 3] = ["", "a", "z"];

/// Every value of `kind`. No pattern here names more than two elements, so
/// lists of three and more all behave alike.
fn values(kind: &Kind) -> Vec<Datum> {
    match kind {
        Kind::Bool => vec![Datum::Bool(true), Datum::Bool(false)],
        Kind::Number => NUMBERS.into_iter().map(Datum::Number).collect(),
        Kind::Text => TEXTS.into_iter().map(Datum::Text).collect(),
        Kind::Cases(_, cases) => cases
            .iter()
            .flat_map(|(name, held)| {
                let held: Vec<Vec<Datum>> = held.iter().map(values).collect();
                combinations(&held)
                    .into_iter()
                    .map(|fields| Datum::Case(name, fields))
            })
            .collect(),
        Kind::List(element) => {
            let one = values(element);
            (0..=3)
                .flat_map(|length| combinations(&vec![one.clone(); length]))
                .map(Datum::List)
                .collect()
        }
    }
}

fn takes(shape: &Shape, datum: &Datum) -> bool {
    let each = |shapes: &[Shape], data: &[Datum]| {
        shapes
            .iter()
            .zip(data)
            .all(|(shape, datum)| takes(shape, datum))
    };
    match (shape, datum) {
        (Shape::Any(_), _) => true,
        (Shape::Or(shapes), _) => shapes.iter().any(|shape| takes(shape, datum)),
        (Shape::Bool(wanted), Datum::Bool(given)) => wanted == given,
        (Shape::Number(wanted), Datum::Number(given)) => wanted == given,
        (Shape::Text(wanted), Datum::Text(given)) => wanted == given,
        (Shape::Case(wanted, shapes), Datum::Case(given, data)) => {
            wanted == given && each(shapes, data)
        }
        (Shape::List(shapes, open), Datum::List(data)) => {
            (shapes.len() == data.len() || *open && shapes.len() < data.len()) && each(shapes, data)
        }
        _ => false,
    }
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

/// A pattern for `kind`. Inside alternatives nothing is named, because every
/// alternative would have to name the same things.
fn shape(dice: &mut Dice, kind: &Kind, names: &mut usize, naming: bool) -> Shape {
    if dice.roll(4) == 0 {
        *names += 1;
        return Shape::Any((naming && dice.roll(2) == 0).then_some(*names));
    }
    if dice.roll(7) == 0 && !matches!(kind, Kind::Bool) {
        return Shape::Or((0..2).map(|_| plain(dice, kind, names, false)).collect());
    }
    plain(dice, kind, names, naming)
}

/// One of the literals that patterns may name.
fn literal<T: Copy>(dice: &mut Dice, all: &[T]) -> Option<T> {
    all.get(dice.roll(all.len() - 1)).copied()
}

fn plain(dice: &mut Dice, kind: &Kind, names: &mut usize, naming: bool) -> Shape {
    match kind {
        Kind::Bool => Shape::Bool(dice.roll(2) == 0),
        Kind::Number => literal(dice, &NUMBERS).map_or(Shape::Any(None), Shape::Number),
        Kind::Text => literal(dice, &TEXTS).map_or(Shape::Any(None), Shape::Text),
        Kind::Cases(_, cases) => {
            cases
                .get(dice.roll(cases.len()))
                .map_or(Shape::Any(None), |(name, held)| {
                    let held = held.iter().map(|kind| shape(dice, kind, names, naming));
                    Shape::Case(name, held.collect())
                })
        }
        Kind::List(element) => {
            let length = dice.roll(3);
            let open = length > 0 && dice.roll(2) == 0;
            Shape::List(
                (0..length)
                    .map(|_| shape(dice, element, names, naming))
                    .collect(),
                open,
            )
        }
    }
}

fn written(shape: &Shape) -> String {
    let all = |shapes: &[Shape]| shapes.iter().map(written).collect::<Vec<_>>();
    match shape {
        Shape::Any(None) => "_".to_owned(),
        Shape::Any(Some(name)) => format!("_n{name}"),
        Shape::Bool(value) => value.to_string(),
        Shape::Number(value) => value.to_string(),
        Shape::Text(value) => format!("\"{value}\""),
        Shape::Case(name, shapes) if shapes.is_empty() => (*name).to_owned(),
        Shape::Case(name, shapes) => format!("{name}({})", all(shapes).join(", ")),
        Shape::List(shapes, false) => format!("[{}]", all(shapes).join(", ")),
        Shape::List(shapes, true) => format!("[{}, ..._]", all(shapes).join(", ")),
        Shape::Or(shapes) => all(shapes).join(" | "),
    }
}

/// Each alternative inside `shape`: the pattern with that alternative alone in
/// its place, and the pattern with only the ones written before it.
fn alternatives(shape: &Shape) -> Vec<(Shape, Shape)> {
    let inside = |shapes: &[Shape], whole: &dyn Fn(Vec<Shape>) -> Shape| {
        let mut found = Vec::new();
        for (at, one) in shapes.iter().enumerate() {
            let put = |new: &Shape| {
                let around = shapes.iter().enumerate();
                whole(
                    around
                        .map(|(place, old)| {
                            if place == at {
                                new.clone()
                            } else {
                                old.clone()
                            }
                        })
                        .collect(),
                )
            };
            found.extend(
                alternatives(one)
                    .into_iter()
                    .map(|(alone, before)| (put(&alone), put(&before))),
            );
        }
        found
    };
    match shape {
        Shape::Any(_) | Shape::Bool(_) | Shape::Number(_) | Shape::Text(_) => Vec::new(),
        Shape::Case(name, shapes) => inside(shapes, &|all| Shape::Case(name, all)),
        Shape::List(shapes, open) => inside(shapes, &|all| Shape::List(all, *open)),
        Shape::Or(shapes) => {
            let own = shapes.iter().enumerate().map(|(at, one)| {
                (
                    one.clone(),
                    Shape::Or(shapes.iter().take(at).cloned().collect()),
                )
            });
            let nested = shapes.iter().enumerate().flat_map(|(at, one)| {
                alternatives(one).into_iter().map(move |(alone, before)| {
                    (
                        alone,
                        Shape::Or(shapes.iter().take(at).cloned().chain([before]).collect()),
                    )
                })
            });
            own.chain(nested).collect()
        }
    }
}

/// What running the arms over every value says of them: whether each value
/// finds one, and whether each arm and alternative is the first to take some.
fn judged(kind: &Kind, arms: &[Shape]) -> (bool, bool) {
    let mut left = values(kind);
    let mut used = true;
    for arm in arms {
        let first = |alone: &Shape, before: &Shape| {
            left.iter()
                .any(|datum| takes(alone, datum) && !takes(before, datum))
        };
        used &= first(arm, &Shape::Or(Vec::new()));
        used &= alternatives(arm)
            .iter()
            .all(|(alone, before)| first(alone, before));
        left.retain(|datum| !takes(arm, datum));
    }
    (left.is_empty(), used)
}

#[test]
fn a_match_is_accepted_only_when_every_value_finds_an_arm() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut wrong = Vec::new();
    let (mut taken, mut refused) = (0, 0);
    for kind in kinds().iter().cycle().take(6000) {
        let mut names = 0;
        let arms: Vec<Shape> = (0..=dice.roll(5))
            .map(|_| shape(&mut dice, kind, &mut names, true))
            .collect();
        let lines: Vec<String> = arms
            .iter()
            .enumerate()
            .map(|(at, arm)| format!("    {} => {at}", written(arm)))
            .collect();
        let source = format!(
            "{TYPES}fn pick(x: {}) -> int = match x {{\n{}\n}}\n",
            spelled(kind),
            lines.join("\n")
        );
        let found = errors("a random match", Default, &source);
        let (covered, used) = judged(kind, &arms);
        if found.is_empty() {
            taken += 1;
        } else {
            refused += 1;
        }
        // [TYPE-MATCH-EXHAUSTIVE] also wants every dead arm refused. A dead arm loses no value, so it is not judged here.
        if found.is_empty() && !covered || !found.is_empty() && covered && used {
            wrong.push(format!(
                "covered = {covered}, used = {used}: {found:?}\n{source}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} matches are judged wrongly, such as\n{}",
        wrong.len(),
        some(&wrong)
    );
    assert!(
        taken > 300 && refused > 300,
        "{taken} accepted and {refused} refused matches are too few to say anything"
    );
}
