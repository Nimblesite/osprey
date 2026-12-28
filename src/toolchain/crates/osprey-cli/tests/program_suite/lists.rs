//! A list literal evaluates its elements once each, in source order, and holds
//! them in that order, with nothing before the first or after the last.
//! [BUILTIN-LIST-GET]
//!
//! The model writes each literal and what it holds side by side. An element that
//! says its mark shows when it was evaluated.
use crate::dice::Dice;

/// What a list holds.
#[derive(Clone)]
enum Kind {
    Int,
    Half,
    Text,
    Flag,
    Point,
    /// A list whose type is written with a number narrower than a word.
    Narrow(&'static str),
    List(Box<Kind>),
}

const NARROW: &[&str] = &["int8", "uint8", "int16", "int32", "uint32"];

impl Kind {
    /// The function that writes one element.
    fn show(&self) -> String {
        match self {
            Self::Int | Self::Half | Self::Flag | Self::Narrow(_) => "fn(x) => \"${x}\"".to_owned(),
            Self::Text => "fn(x) => \"'${x}'\"".to_owned(),
            Self::Point => "fn(x) => \"${x.name}@${x.at}\"".to_owned(),
            Self::List(of) => format!("fn(xs) => \"[${{each(xs, {})}}]\"", of.show()),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Int => "int".to_owned(),
            Self::Half => "float".to_owned(),
            Self::Text => "string".to_owned(),
            Self::Flag => "bool".to_owned(),
            Self::Point => "Point".to_owned(),
            Self::Narrow(name) => (*name).to_owned(),
            Self::List(of) => format!("List<{}>", of.name()),
        }
    }
}

/// One element, or a whole literal: the code, and how it is shown.
struct Written {
    code: String,
    shown: String,
}

struct Maker {
    dice: Dice,
    marks: usize,
    /// The marks said so far by the literal under construction.
    trail: String,
}

impl Maker {
    fn kind(&mut self, depth: usize) -> Kind {
        match self.dice.roll(if depth == 0 { 6 } else { 9 }) {
            0 => Kind::Int,
            1 => Kind::Half,
            2 | 3 => Kind::Text,
            4 => Kind::Flag,
            5 => Kind::Point,
            6 if depth == 2 => Kind::Narrow(self.dice.pick(NARROW, "int8")),
            _ => Kind::List(Box::new(self.kind(depth - 1))),
        }
    }

    /// Sometimes wraps `code` so that evaluating it says a mark.
    fn noted(&mut self, code: String) -> String {
        if self.dice.roll(2) == 0 {
            return code;
        }
        self.marks += 1;
        let mark = self.marks;
        self.trail.push_str(&mark.to_string());
        self.trail.push(';');
        format!("noted(\"{mark}\", {code})")
    }

    fn element(&mut self, kind: &Kind) -> Written {
        let number = self.dice.roll(100);
        let (code, shown) = match kind {
            Kind::Int => (number.to_string(), number.to_string()),
            Kind::Narrow(_) => {
                return Written {
                    code: number.to_string(),
                    shown: number.to_string(),
                }
            }
            Kind::Half => (format!("{number}.5"), format!("{number}.5")),
            Kind::Text => (format!("\"t${{{number}}}\""), format!("'t{number}'")),
            Kind::Flag => {
                let flag = number.is_multiple_of(2);
                (flag.to_string(), flag.to_string())
            }
            Kind::Point => (
                format!("Point {{ name: \"p${{{number}}}\", at: {number} }}"),
                format!("p{number}@{number}"),
            ),
            Kind::List(of) => {
                let most = if self.dice.roll(4) == 0 { 9 } else { 4 };
                let list = self.literal(of, most).0;
                (list.code, format!("[{}]", list.shown))
            }
        };
        Written {
            code: self.noted(code),
            shown,
        }
    }

    /// A literal of fewer than `most` elements, and what each one shows.
    fn literal(&mut self, kind: &Kind, most: usize) -> (Written, Vec<String>) {
        let elements: Vec<Written> = (0..self.dice.roll(most))
            .map(|_| self.element(kind))
            .collect();
        let codes: Vec<&str> = elements.iter().map(|e| e.code.as_str()).collect();
        let whole = Written {
            code: format!("[{}]", codes.join(", ")),
            shown: elements
                .iter()
                .fold(String::new(), |all, e| all + &e.shown + ","),
        };
        (whole, elements.into_iter().map(|e| e.shown).collect())
    }

    /// A function that uses one literal in one way, and the line it prints.
    fn usage(&mut self, at: usize, source: &mut Vec<String>) -> String {
        self.trail.clear();
        let kind = self.kind(2);
        let most = self.dice.pick(&[3, 6, 18, 41], 6);
        let (list, items) = self.literal(&kind, most);
        let (show, code) = (kind.show(), &list.code);
        // Nothing but the binding says what an empty list in it holds.
        let typed = code.contains("[]") || matches!(kind, Kind::Narrow(_));
        let note = if typed {
            format!(": List<{}>", kind.name())
        } else {
            String::new()
        };
        let named = format!("let xs{note} = {code}\n");
        let (body, answer) = match self.dice.roll(5) {
            0 if !typed => (format!("each({code}, {show})"), list.shown),
            1 => {
                // Every index, and the ones just outside.
                let mut reads = String::new();
                let mut all = String::new();
                for index in -1..=i64::try_from(items.len() + 1).unwrap_or(0) {
                    reads = format!("{reads}${{at(xs[{index}], {show})}};");
                    let item = usize::try_from(index).ok().and_then(|i| items.get(i));
                    all.push_str(item.map_or("none", String::as_str));
                    all.push(';');
                }
                (format!("{named} \"{reads}\""), all)
            }
            2 => (
                format!("{named} \"${{length(xs)}} ${{each(listReverse(xs), {show})}}\""),
                items
                    .iter()
                    .rev()
                    .fold(format!("{} ", items.len()), |all, item| all + item + ","),
            ),
            3 => (
                format!("{named} \"${{each(xs, {show})}}${{each(xs, {show})}}\""),
                list.shown.repeat(2),
            ),
            _ => {
                source.push(format!("fn made{at}() = {{\n {named} xs\n}}\n"));
                (format!("each(made{at}(), {show})"), list.shown)
            }
        };
        source.push(format!(
            "fn work{at}() = {{\n {body}\n}}\nprint(traced(work{at}))\n"
        ));
        format!("{} {answer}", self.trail)
    }
}

const HELPERS: &str = "effect Trail { note: fn(string) -> Unit }\n\
type Point = { name: string, at: int }\n\
fn noted(mark, value) = {\n perform Trail.note(mark)\n value\n}\n\
fn at(r, show) = match r {\n Success { value } => show(value)\n Error { message: _ } => \"none\"\n}\n\
fn each(xs, show) = foldList(xs, \"\", fn(all, x) => \"${all}${show(x)},\")\n\
fn traced(work) = {\n mut trail = \"\"\n handle Trail { note mark => { trail = \"${trail}${mark};\" } }\n let answer = work()\n \"${trail} ${answer}\"\n}\n";

#[test]
fn a_literal_holds_its_elements_in_order_and_nothing_else() {
    let mut maker = Maker {
        dice: Dice(0xA076_1D64_78BD_642F),
        marks: 0,
        trail: String::new(),
    };
    let mut source = vec![HELPERS.to_owned()];
    let expected: Vec<String> = (0..96).map(|at| maker.usage(at, &mut source)).collect();
    crate::prints::assert_prints("list_literals", &source.concat(), &expected);
}
