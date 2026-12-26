//! The recursive functions of two integers that step under a comparison, with
//! what each one answers worked out by running it here.
use std::collections::HashMap;

/// The most calls to follow from one start: more than any walk that ends makes.
const MOST_CALLS: usize = 512;

/// The number a comparison or its other side is written with.
const LITERAL: i128 = 10;

/// An integer type, its limits and the starts to walk from.
pub(crate) struct Integer {
    pub(crate) name: &'static str,
    least: i128,
    most: i128,
    starts: (i128, i128),
}

/// The narrow types start from every value they have. `int` starts near zero:
/// a walk across all of it is finite and takes centuries.
pub(crate) const INT8: Integer = Integer {
    name: "int8",
    least: -128,
    most: 127,
    starts: (-128, 127),
};
pub(crate) const UINT8: Integer = Integer {
    name: "uint8",
    least: 0,
    most: 255,
    starts: (0, 255),
};
pub(crate) const INT: Integer = Integer {
    name: "int",
    least: -(1 << 63),
    most: (1 << 63) - 1,
    starts: (-20, 20),
};

/// The two sides of a comparison: the parameters, or `a` and the literal.
const SIDES: &[(&str, &str)] = &[("a", "b"), ("b", "a"), ("a", "10"), ("10", "a")];
const COMPARISONS: &[&str] = &["<", ">", "<=", ">=", "==", "!="];
/// What a call passes: a step's name and its two operands, or a name.
const STEPS: &[(&str, &str, &str)] = &[
    ("", "a", ""),
    ("", "b", ""),
    ("wrapAdd", "a", "1"),
    ("wrapAdd", "1", "a"),
    ("satAdd", "a", "1"),
    ("wrapSub", "a", "1"),
    ("satSub", "a", "1"),
    ("wrapSub", "1", "a"),
    ("wrapAdd", "a", "2"),
    ("wrapAdd", "b", "1"),
    ("wrapSub", "b", "1"),
];
type Step = (&'static str, &'static str, &'static str);

/// `fn walk(a, b) = match left ? right { calls => walk(first, second), _ => a }`
#[derive(PartialEq)]
pub(crate) struct Walk {
    ty: &'static str,
    least: i128,
    most: i128,
    starts: (i128, i128),
    sides: (&'static str, &'static str),
    comparison: &'static str,
    calls_when: bool,
    first: Step,
    second: Step,
}

pub(crate) fn all(ty: &Integer) -> Vec<Walk> {
    let mut walks = Vec::new();
    for sides in SIDES {
        for comparison in COMPARISONS {
            for calls_when in [true, false] {
                for first in STEPS {
                    for second in STEPS.iter().filter(|step| step.1 != "1") {
                        walks.push(Walk {
                            ty: ty.name,
                            least: ty.least,
                            most: ty.most,
                            starts: ty.starts,
                            sides: *sides,
                            comparison,
                            calls_when,
                            first: *first,
                            second: *second,
                        });
                    }
                }
            }
        }
    }
    walks
}

fn value(operand: &str, a: i128, b: i128) -> i128 {
    match operand {
        "a" => a,
        "b" => b,
        "10" => LITERAL,
        _ => operand.parse().unwrap_or_default(),
    }
}

fn spelled(step: Step) -> String {
    let (name, left, right) = step;
    if name.is_empty() {
        left.to_owned()
    } else {
        format!("{name}({left}, {right})")
    }
}

impl Walk {
    fn step(&self, (name, left, right): Step, a: i128, b: i128) -> i128 {
        let (left, right) = (value(left, a, b), value(right, a, b));
        let exact = if name.ends_with("Sub") {
            left - right
        } else {
            left + right
        };
        match name {
            "" => left,
            "satAdd" | "satSub" => exact.clamp(self.least, self.most),
            _ => self.least + (exact - self.least).rem_euclid(self.most - self.least + 1),
        }
    }

    fn calls(&self, a: i128, b: i128) -> bool {
        let (left, right) = (value(self.sides.0, a, b), value(self.sides.1, a, b));
        let holds = match self.comparison {
            "<" => left < right,
            ">" => left > right,
            "<=" => left <= right,
            ">=" => left >= right,
            "==" => left == right,
            _ => left != right,
        };
        holds == self.calls_when
    }

    /// The answer from `(a, b)`, or `None` for a walk that does not end. Every
    /// pair on the way has the same answer, so `known` keeps it for all of them.
    fn answer(&self, start: (i128, i128), known: &mut HashMap<(i128, i128), i128>) -> Option<i128> {
        let mut passed = Vec::new();
        let (mut a, mut b) = start;
        let answer = loop {
            if let Some(answer) = known.get(&(a, b)) {
                break *answer;
            }
            if passed.len() > MOST_CALLS {
                return None;
            }
            passed.push((a, b));
            if !self.calls(a, b) {
                break a;
            }
            (a, b) = (self.step(self.first, a, b), self.step(self.second, a, b));
        };
        known.extend(passed.into_iter().map(|pair| (pair, answer)));
        Some(answer)
    }

    /// The sum of the answers from every pair of starts, or `None` when the
    /// walk from one of them does not end.
    pub(crate) fn total(&self) -> Option<i128> {
        let (low, high) = self.starts;
        let mut known = HashMap::new();
        (low..=high)
            .flat_map(|a| (low..=high).map(move |b| (a, b)))
            .map(|start| self.answer(start, &mut known))
            .sum()
    }

    /// The written rule [ERR-DEADLINE-RECURSION-BOUNDED]: under a strict
    /// `p < b` the call adds one to `p`, under `p > b` it takes one away, and
    /// `b` goes back unchanged.
    pub(crate) fn is_promised(&self) -> bool {
        let (left, right) = self.sides;
        let strict = match (self.comparison, self.calls_when) {
            ("<", true) | (">=", false) => Some((left, right)),
            (">", true) | ("<=", false) => Some((right, left)),
            _ => None,
        };
        strict.is_some_and(|(low, high)| {
            let climbs = [
                ("wrapAdd", low, "1"),
                ("wrapAdd", "1", low),
                ("satAdd", low, "1"),
            ];
            let falls = [("wrapSub", high, "1"), ("satSub", high, "1")];
            self.passes(low, &climbs, high) || self.passes(high, &falls, low)
        })
    }

    fn passes(&self, moved: &str, steps: &[(&str, &str, &str)], bound: &str) -> bool {
        let given = |name: &str| if name == "a" { self.first } else { self.second };
        let kept = bound == "10" || given(bound) == ("", bound, "");
        moved != "10" && kept && steps.contains(&given(moved))
    }

    pub(crate) fn declaration(&self) -> String {
        self.named("walk")
    }

    fn named(&self, name: &str) -> String {
        let (left, right) = self.sides;
        let again = format!("{name}({}, {})", spelled(self.first), spelled(self.second));
        let (yes, no) = if self.calls_when {
            (again.as_str(), "a")
        } else {
            ("a", again.as_str())
        };
        format!(
            "fn {name}(a: {ty}, b: {ty}) -> {ty} = match {left} {op} {right} {{ true => {yes}  false => {no} }}",
            ty = self.ty,
            op = self.comparison
        )
    }
}

/// A call of the function [`Walk::declaration`] writes.
pub(crate) const CALL: &str = "walk(0, 0)";

/// Every walk from every pair of starts, one total to a line.
pub(crate) fn program(walks: &[Walk]) -> String {
    walks.iter().enumerate().map(totalled).collect()
}

fn totalled((at, walk): (usize, &Walk)) -> String {
    let ((low, high), ty) = (walk.starts, walk.ty);
    let declaration = walk.named(&format!("walk{at}"));
    format!(
        "{declaration}\n\
         fn row{at}(a: {ty}, b: {ty}, sum: int) -> int = {{\n let now = wrapAdd(sum, toInt(walk{at}(a, b)))\n \
         match b == {high} {{ true => now  false => row{at}(a, wrapAdd(b, 1), now) }}\n}}\n\
         fn total{at}(a: {ty}, sum: int) -> int = {{\n let now = row{at}(a, {low}, sum)\n \
         match a == {high} {{ true => now  false => total{at}(wrapAdd(a, 1), now) }}\n}}\n\
         print(\"${{total{at}({low}, 0)}}\")\n"
    )
}
