//! The terms and patterns of a tree source.

use super::read::word;
use super::{Op, Pattern, Term};
use crate::lex::Tok;
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

/// Lean's operators here: how tightly each binds and the least its right operand may bind.
const INFIX: &[(&str, Op, u8, u8)] = &[
    ("||", Op::Or, 30, 31),
    ("&&", Op::And, 35, 36),
    ("==", Op::Eq, 50, 51),
    ("!=", Op::Ne, 50, 51),
    ("++", Op::Append, 65, 66),
    ("::", Op::Cons, 67, 67),
];

/// The constructors of `Map` in `sorted_map.lean`.
pub(super) const MAP: &[&str] = &["empty", "entry"];

/// The words that end a term, or start one that is no argument without parentheses.
const STOPS: &[&str] = &[
    "if",
    "let",
    "match",
    "fun",
    "then",
    "else",
    "with",
    "termination_by",
    "decreasing_by",
    "end",
    "def",
    "mutual",
    "inductive",
    "where",
];

impl Reader<'_> {
    pub(super) fn term(&mut self) -> Result<Term, Refusal> {
        if word(self, "if") {
            let test = self.term()?;
            self.need("then")?;
            let yes = self.term()?;
            self.need("else")?;
            let no = self.term()?;
            return Ok(Term::If(Box::new(test), Box::new(yes), Box::new(no)));
        }
        let column = self.place().1;
        if word(self, "let") {
            let name = self.plain()?;
            self.expect(":=", "a `let` binds with `:=`")?;
            let outer = self.margin.replace(column);
            let value = self.term()?;
            self.margin = outer;
            let _ = self.eat(";");
            return Ok(Term::Let(name, Box::new(value), Box::new(self.term()?)));
        }
        if word(self, "fun") {
            let mut names = Vec::new();
            while !self.eat("=>") {
                names.push(self.plain()?);
            }
            return Ok(Term::Function(names, Box::new(self.term()?)));
        }
        if self.word("match") {
            return self.matching();
        }
        self.operators(0)
    }

    fn need(&mut self, wanted: &str) -> Result<(), Refusal> {
        if word(self, wanted) {
            return Ok(());
        }
        self.refuse(Code::UnexpectedToken, format!("`{wanted}` is missing here"))
    }

    /// Lean gives an arm to the innermost open `match` whose first arm does not stand right of it.
    fn matching(&mut self) -> Result<Term, Refusal> {
        self.need("match")?;
        // `match found : value with` names the equation, which only a proof reads.
        let start = self.at;
        if self.plain().is_err() || !self.eat(":") {
            self.at = start;
        }
        let value = self.operators(0)?;
        self.need("with")?;
        let mut arms = Vec::new();
        let first = self.place().1;
        while self.place().1 >= first && self.eat("|") {
            let pattern = self.pattern()?;
            self.expect("=>", "an arm's value follows `=>`")?;
            arms.push((pattern, self.term()?));
        }
        Ok(Term::Match(Box::new(value), arms))
    }

    fn operators(&mut self, floor: u8) -> Result<Term, Refusal> {
        let mut left = self.applied_term()?;
        while let Some((op, next)) = self.operator(floor) {
            self.at += 1;
            let right = self.operators(next)?;
            left = Term::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn operator(&self, floor: u8) -> Option<(Op, u8)> {
        INFIX
            .iter()
            .find(|(symbol, _, bind, _)| *bind >= floor && self.sym(symbol))
            .map(|(_, op, _, next)| (*op, *next))
    }

    fn applied_term(&mut self) -> Result<Term, Refusal> {
        if self.eat("!") {
            return Ok(Term::Not(Box::new(self.operators(40)?)));
        }
        let head = self.atom()?;
        let mut arguments = Vec::new();
        while self.starts_atom() {
            arguments.push(self.atom()?);
        }
        if arguments.is_empty() {
            return Ok(head);
        }
        match head {
            Term::Name(name) => Ok(Term::Call(name, arguments)),
            Term::Call(name, mut bound) => {
                bound.extend(arguments);
                Ok(Term::Call(name, bound))
            }
            Term::Make(made, _) if made == "entry" => self.entry(arguments),
            Term::Make(name, _) => Ok(Term::Make(name, arguments)),
            _ => self.refuse(Code::UnexpectedToken, "only a name takes arguments"),
        }
    }

    /// `.entry name value behind rest`: an entry before the rest of a map. The proof that it may stand there is Lean's
    /// business, so it is a name, and nothing else may read that name.
    fn entry(&self, arguments: Vec<Term>) -> Result<Term, Refusal> {
        let Ok([name, value, Term::Name(_), rest]) = <[Term; 4]>::try_from(arguments) else {
            let fix = "an entry is `.entry name value behind rest`, where `behind` is the name of a proof";
            return self.refuse(Code::UnsupportedTerm, fix);
        };
        let entry = Term::Pair(Box::new(name), Box::new(value));
        Ok(Term::Binary(Op::Cons, Box::new(entry), Box::new(rest)))
    }

    fn starts_atom(&self) -> bool {
        let next_line = |column| self.on_new_line() && self.place().1 <= column;
        if self.margin.is_some_and(next_line) {
            return false;
        }
        match self.peek().map(|token| &token.tok) {
            Some(Tok::Ident(name)) => !STOPS.contains(&name.as_str()) && !self.at_command(),
            Some(Tok::Num(_) | Tok::Text(_) | Tok::Dot(_)) => true,
            Some(Tok::Sym(symbol)) => matches!(*symbol, "(" | "["),
            _ => false,
        }
    }

    fn atom(&mut self) -> Result<Term, Refusal> {
        let Some(token) = self.peek().filter(|_| self.starts_atom()) else {
            return self.refuse(Code::UnexpectedToken, "a term is missing here");
        };
        self.at += 1;
        match &token.tok {
            Tok::Text(text) => Ok(Term::Text(text.clone())),
            Tok::Dot(name) if name == "empty" => Ok(Term::List(Vec::new())),
            Tok::Dot(name) => Ok(Term::Make(name.clone(), Vec::new())),
            Tok::Num(text) => self.word_literal(text).map(Term::Word),
            Tok::Ident(name) => Ok(named(name)),
            Tok::Sym("[") => {
                let mut items = Vec::new();
                while !self.eat("]") {
                    items.push(self.term()?);
                    let _ = self.eat(",");
                }
                Ok(Term::List(items))
            }
            _ => {
                let first = self.term()?;
                let term = if self.eat(",") {
                    Term::Pair(Box::new(first), Box::new(self.term()?))
                } else {
                    first
                };
                self.expect(")", "close the parenthesis")?;
                Ok(term)
            }
        }
    }

    fn word_literal(&self, text: &str) -> Result<u32, Refusal> {
        text.parse()
            .or_else(|_| self.refuse(Code::LiteralOutOfRange, format!("`{text}` is no `UInt32`")))
    }

    fn pattern(&mut self) -> Result<Pattern, Refusal> {
        let left = self.applied_pattern()?;
        if self.eat("::") {
            return Ok(Pattern::Cons(Box::new(left), Box::new(self.pattern()?)));
        }
        Ok(left)
    }

    fn applied_pattern(&mut self) -> Result<Pattern, Refusal> {
        let head = self.atomic_pattern()?;
        let Pattern::Make(name, mut fields) = head else {
            return Ok(head);
        };
        while self.starts_atom() {
            fields.push(self.atomic_pattern()?);
        }
        if name == "entry" {
            // The third part is a proof: the name it gets stands for nothing in Rust.
            let Ok([name, value, Pattern::Name(_) | Pattern::Any, rest]) =
                <[Pattern; 4]>::try_from(fields)
            else {
                let fix = "an entry is taken apart as `.entry name value behind rest`";
                return self.refuse(Code::UnsupportedTerm, fix);
            };
            let entry = Pattern::Pair(Box::new(name), Box::new(value));
            return Ok(Pattern::Cons(Box::new(entry), Box::new(rest)));
        }
        Ok(Pattern::Make(name, fields))
    }

    fn atomic_pattern(&mut self) -> Result<Pattern, Refusal> {
        let Some(token) = self.peek().filter(|_| self.starts_atom()) else {
            return self.refuse(Code::UnexpectedToken, "a pattern is missing here");
        };
        self.at += 1;
        match &token.tok {
            Tok::Dot(name) if name == "empty" => Ok(Pattern::Empty),
            Tok::Dot(name) => Ok(Pattern::Make(name.clone(), Vec::new())),
            Tok::Text(text) => Ok(Pattern::Text(text.clone())),
            Tok::Num(text) => self.word_literal(text).map(Pattern::Word),
            Tok::Ident(name) => Ok(match name.as_str() {
                "true" => Pattern::Bool(true),
                "false" => Pattern::Bool(false),
                "some" | "none" => Pattern::Make(name.clone(), Vec::new()),
                name if name.starts_with('_') => Pattern::Any,
                name => Pattern::Name(name.to_owned()),
            }),
            Tok::Sym("[") => {
                self.expect("]", "a list pattern is `[]` or `first :: rest`")?;
                Ok(Pattern::Empty)
            }
            _ => {
                let first = self.pattern()?;
                let pattern = if self.eat(",") {
                    Pattern::Pair(Box::new(first), Box::new(self.pattern()?))
                } else {
                    first
                };
                self.expect(")", "close the parenthesis")?;
                Ok(pattern)
            }
        }
    }
}

/// A name standing alone: a truth value, `value.method`, or itself.
fn named(name: &str) -> Term {
    match name {
        "true" => Term::Bool(true),
        "false" => Term::Bool(false),
        "none" | "some" => Term::Make(name.to_owned(), Vec::new()),
        _ => match name.split_once('.') {
            Some((value, method)) => {
                Term::Call(method.to_owned(), vec![Term::Name(value.to_owned())])
            }
            None => Term::Name(name.to_owned()),
        },
    }
}
