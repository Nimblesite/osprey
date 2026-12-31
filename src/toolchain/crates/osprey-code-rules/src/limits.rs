//! [CI-CODE-RULES] How far off an answer may be and still pass: the numbers that conditions compare with.

use crate::term::Term;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The numbers that names stand for.
pub(crate) type Numbers = BTreeMap<String, f64>;

/// What an answer is compared with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Amount {
    /// A number written out.
    Number(f64),
    /// A constant, or a parameter of the function around.
    Named(String),
    /// Anything that is worked out.
    Unsaid,
}

impl Amount {
    fn of(term: &Term) -> Self {
        let text = match term {
            Term::Literal(text) | Term::Closed(text) | Term::Text(text) => text.trim(),
            _ => return Self::Unsaid,
        };
        let name = named(text);
        match number(text) {
            Some(number) => Self::Number(number),
            None if name.is_empty() => Self::Unsaid,
            None => Self::Named(name.to_owned()),
        }
    }
}

/// The only name in a text, with what the syntax trees of JavaScript and Osprey write around it.
fn named(text: &str) -> &str {
    let mut marks = ["name(\"", "_0(\""].into_iter();
    let named = marks.find_map(|mark| text.split_once(mark));
    let bare = named.map_or(text, |(_, rest)| rest.split('"').next().unwrap_or(rest));
    let within = |sign: char| sign.is_alphanumeric() || sign == '_';
    if bare.chars().all(within) {
        bare
    } else {
        ""
    }
}

/// The number that a name stands for, where it has one.
type Constants<'n> = &'n dyn Fn(&str) -> Option<f64>;

/// One side of a condition: how large what it asks `about` may be, or how small.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Limit {
    about: u64,
    upper: bool,
    amount: Amount,
}

/// The limits of a test, by what they are about and whether they are upper ones. One that nobody can say is endless.
pub(crate) type Limits = BTreeMap<(u64, bool), Vec<f64>>;

impl Limit {
    /// How much `term` may be off, whose condition is about `about`.
    pub(crate) fn new(about: &str, upper: bool, term: &Term) -> Self {
        let (about, amount) = (hash(&holed(about)), Amount::of(term));
        Self {
            about,
            upper,
            amount,
        }
    }

    /// The limit where something beside it may let an answer pass: it holds only there, and by itself it is endless.
    fn let_off(self) -> [Self; 2] {
        let beside = Self {
            about: self.about.wrapping_add(1),
            ..self.clone()
        };
        let amount = Amount::Unsaid;
        [beside, Self { amount, ..self }]
    }

    /// The parameter among `known` that sets the limit, by its place, and whether it is an upper one.
    pub(crate) fn set_by(&self, known: &[String]) -> Option<(usize, bool)> {
        let Amount::Named(name) = &self.amount else {
            return None;
        };
        let at = known.iter().position(|own| own == name)?;
        Some((at, self.upper))
    }

    /// Adds it to the ones of its function, with the constants of the file. One that is `given` to the function is as
    /// tight as its callers make it, which no number written out in its place is.
    pub(crate) fn join(&self, limits: &mut Limits, numbers: Constants<'_>, given: &[String]) {
        let loosest = if self.upper {
            f64::INFINITY
        } else {
            f64::NEG_INFINITY
        };
        let amount = match &self.amount {
            Amount::Number(number) => Some(*number),
            Amount::Named(name) if given.contains(name) => Some(-loosest),
            Amount::Named(name) => numbers(name),
            Amount::Unsaid => None,
        };
        let known = limits.entry((self.about, self.upper)).or_default();
        known.push(amount.unwrap_or(loosest));
    }
}

/// The limits that a condition sets when it is `held`.
pub(crate) fn of(term: &Term, held: bool) -> Vec<Limit> {
    match term {
        Term::Not(inner) => of(inner, !held),
        Term::And(a, b) | Term::Or(a, b) => {
            let sides = [of(a, held), of(b, held)].concat();
            let both = matches!(term, Term::And(..)) == held;
            if both {
                sides
            } else {
                sides.into_iter().flat_map(Limit::let_off).collect()
            }
        }
        Term::AtMost(a, b) | Term::Less(a, b) => {
            let sides = [(a, held, b), (b, !held, a)].into_iter();
            let asked = sides.filter(|(about, ..)| !about.is_literal());
            asked
                .map(|(about, upper, amount)| Limit::new(&about.shown(), upper, amount))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The limits from the tightest on.
fn sorted(limits: &[f64], upper: bool) -> Vec<f64> {
    let mut limits = limits.to_vec();
    limits.sort_by(|a, b| {
        if upper {
            a.total_cmp(b)
        } else {
            b.total_cmp(a)
        }
    });
    limits
}

/// Whether `now` lets something pass that `before` refused: of the limits about one thing, from the tightest on, one is
/// looser than it was.
pub(crate) fn looser(before: &Limits, now: &Limits) -> bool {
    before.iter().any(|(key, old)| {
        let new = now.get(key).map_or(&[][..], Vec::as_slice);
        let mut pairs = sorted(old, key.1).into_iter().zip(sorted(new, key.1));
        pairs.any(|(old, new)| if key.1 { new > old } else { new < old })
    })
}

/// The number that a literal is, in the spelling of any language here.
pub(crate) fn number(text: &str) -> Option<f64> {
    let plain = text.replace(['_', ' '], "");
    let types = [
        "f32", "f64", "usize", "isize", "u8", "u16", "u32", "u64", "i32", "i64", "n",
    ];
    let bare = types
        .iter()
        .find_map(|own| plain.strip_suffix(own))
        .unwrap_or(&plain);
    let starts = bare
        .trim_start_matches('-')
        .starts_with(|sign: char| sign.is_ascii_digit() || sign == '.');
    starts.then(|| bare.parse().ok()).flatten()
}

/// The text with a hole for each number, so that a question stays the same when only its numbers change.
fn holed(text: &str) -> String {
    let mut out = String::new();
    let mut last = ' ';
    let mut inside = false;
    for sign in text.chars() {
        let exponent = inside && matches!(sign, '-' | '+') && matches!(last, 'e' | 'E');
        let word = sign.is_alphanumeric() || sign == '_';
        inside = (inside && (word || sign == '.' || exponent))
            || (sign.is_ascii_digit() && !last.is_alphanumeric() && last != '_');
        match (inside, out.ends_with('#')) {
            (true, false) => out.push('#'),
            (true, true) => {}
            (false, _) => out.push(sign),
        }
        last = sign;
    }
    out
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What a call hands to a function: a limit, where the function takes it for one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Given {
    /// The function's name.
    pub name: String,
    said: String,
    args: Vec<Term>,
}

impl Given {
    pub(crate) fn of(name: String, args: Vec<Term>) -> Self {
        let said = format!("{args:?}");
        Self { name, said, args }
    }

    /// The hash of all that the call says.
    pub(crate) fn text(&self) -> u64 {
        hash(&format!("{}{}", self.name, self.said))
    }

    /// The limits that the call sets through the parameters at `places`.
    pub(crate) fn limits(&self, places: &[(usize, bool)]) -> Vec<Limit> {
        let one = |(at, upper): &(usize, bool)| {
            let rest = self
                .args
                .iter()
                .enumerate()
                .filter(|(other, _)| other != at);
            let rest: Vec<&Term> = rest.map(|(_, arg)| arg).collect();
            let about = format!("{} {at} {rest:?}", self.name);
            Some(Limit::new(&about, *upper, self.args.get(*at)?))
        };
        places.iter().filter_map(one).collect()
    }
}
