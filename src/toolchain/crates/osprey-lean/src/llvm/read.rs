//! The fragment of Lean that becomes LLVM IR, checked as it is read: every name
//! resolves and every operand has its type.

use super::{Body, Def, Module, Op, Term, Ty};
use crate::lex::{Tok, Token};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

type Read<T> = Result<T, Refusal>;
type Typed = (Term, Ty);

/// The file whose divisions carry the proof that LLVM defines them.
const DIVISIONS: &str = "llvm_ops";
/// The divisions of that file, and the instruction each one stands for.
const DIVIDE: &[(&str, &str)] = &[
    ("sdiv", "sdiv"),
    ("srem", "srem"),
    ("udiv", "udiv"),
    ("urem", "urem"),
];
/// Each infix operator and how tightly it binds, as `Init/Notation.lean` declares it. `<` on `BitVec` is unsigned.
const INFIX: &[(&str, Op, u8)] = &[
    ("∧", Op::Both, 35),
    ("=", Op::Test("icmp eq"), 50),
    ("!=", Op::Test("icmp ne"), 50),
    ("<", Op::Test("icmp ult"), 50),
    ("+", Op::Word("add"), 65),
    ("-", Op::Word("sub"), 65),
    ("*", Op::Word("mul"), 70),
];
/// Lean's overflow tests, the instruction whose answer each is about, and LLVM's intrinsic for the pair.
const OVERFLOW: &[(&str, &str, &str)] = &[
    ("saddOverflow", "add", "sadd"),
    ("ssubOverflow", "sub", "ssub"),
    ("smulOverflow", "mul", "smul"),
    ("uaddOverflow", "add", "uadd"),
    ("usubOverflow", "sub", "usub"),
    ("umulOverflow", "mul", "umul"),
];

struct Source<'a> {
    cursor: Reader<'a>,
    defs: Vec<Def>,
    locals: Vec<(String, Ty)>,
    width: Option<u32>,
}

/// Read a whole source: one namespace of definitions.
pub(super) fn module(tokens: &[Token]) -> Read<Module> {
    let mut source = Source {
        cursor: Reader::new(tokens),
        defs: Vec::new(),
        locals: Vec::new(),
        width: None,
    };
    source.words(&["import", DIVISIONS, "open", "Llvm", "namespace"])?;
    let path = source.name("the namespace")?;
    while !source.cursor.word("end") {
        let def = source.definition()?;
        source.defs.push(def);
    }
    source.words(&["end", &path])?;
    if source.cursor.peek().is_some() {
        return source.refuse(Code::NamespaceShape, "nothing may follow the namespace");
    }
    let name = path.rsplit('.').next().unwrap_or(&path).to_owned();
    Ok(Module {
        name,
        defs: source.defs,
    })
}

impl Source<'_> {
    fn refuse<T>(&self, code: Code, message: impl Into<String>) -> Read<T> {
        self.cursor.refuse(code, message)
    }

    fn words(&mut self, expected: &[&str]) -> Read<()> {
        for word in expected {
            if !self.cursor.word(word) {
                return self.refuse(Code::UnexpectedToken, format!("expected `{word}`"));
            }
            self.cursor.at += 1;
        }
        Ok(())
    }

    fn name(&mut self, what: &str) -> Read<String> {
        let Some(name) = self.cursor.ident().filter(|_| self.cursor.at_name()) else {
            return self.refuse(Code::UnexpectedToken, format!("{what} is missing here"));
        };
        self.cursor.at += 1;
        Ok(name.to_owned())
    }

    /// A name for something new. LLVM names cannot meet: a parameter, a `let` and a definition are all kept apart.
    fn new_name(&mut self, what: &str) -> Read<String> {
        let name = self.name(what)?;
        let taken = self.locals.iter().any(|(local, _)| *local == name)
            || self.defs.iter().any(|def| def.name == name)
            || DIVIDE.iter().any(|(division, _)| *division == name);
        if taken || name.contains('.') || !name.is_ascii() {
            let fix = format!("`{name}` is taken or not plain ASCII; {what} takes a new name");
            return Err(Refusal::at(Code::ShadowedName, self.cursor.place(), fix));
        }
        Ok(name)
    }

    fn definition(&mut self) -> Read<Def> {
        let Some(Tok::Doc(doc)) = self.cursor.peek().map(|token| &token.tok) else {
            let fix = "say what the definition answers in a `/-- … -/` comment";
            return self.refuse(Code::UnexpectedToken, fix);
        };
        let doc = doc.clone();
        self.cursor.at += 1;
        self.cursor
            .expect("@[", "write `@[inline]` or `@[noinline]`")?;
        let outlined = self.cursor.word("noinline");
        self.words(&[if outlined { "noinline" } else { "inline" }])?;
        self.cursor.expect("]", "close the attribute")?;
        self.words(&["def"])?;
        self.locals.clear();
        self.width = None;
        let name = self.new_name("a definition")?;
        let (params, over_w) = self.parameters()?;
        self.cursor.expect(":", "write the result's type")?;
        let mut results = vec![self.ty(over_w)?];
        while self.cursor.eat("×") {
            results.push(self.ty(over_w)?);
        }
        self.cursor.expect(":=", "the body follows `:=`")?;
        let body = self.body(&results)?;
        Ok(Def {
            name,
            doc,
            outlined,
            width: self.width,
            params,
            results,
            body,
        })
    }

    /// `(a b : BitVec w)`, and whether the width is `w`.
    fn parameters(&mut self) -> Read<(Vec<(String, Ty)>, bool)> {
        self.cursor.expect("(", "write `(a b : BitVec w)`")?;
        let mut names = Vec::new();
        while !self.cursor.sym(":") {
            let name = self.new_name("a parameter")?;
            self.locals.push((name.clone(), Ty::Word));
            names.push((name, Ty::Word));
        }
        self.cursor.at += 1;
        self.words(&["BitVec"])?;
        let over_w = self.cursor.word("w");
        self.width = self.width_here()?;
        self.cursor.expect(")", "close the parameters")?;
        Ok((names, over_w))
    }

    /// `w`, or the one width a definition is for.
    fn width_here(&mut self) -> Read<Option<u32>> {
        if self.cursor.word("w") {
            self.cursor.at += 1;
            return Ok(None);
        }
        let width = match self.cursor.peek().map(|token| &token.tok) {
            Some(Tok::Num(text)) => text.parse().ok(),
            _ => None,
        };
        match width.filter(|width| super::WIDTHS.contains(width)) {
            Some(width) => {
                self.cursor.at += 1;
                Ok(Some(width))
            }
            None => self.refuse(Code::UnsupportedType, "a width is `w`, 8, 16, 32 or 64"),
        }
    }

    fn ty(&mut self, over_w: bool) -> Read<Ty> {
        let word = self.cursor.word("BitVec");
        self.words(&[if word { "BitVec" } else { "Bool" }])?;
        if word && self.width_here()? != self.width.filter(|_| !over_w) {
            return self.refuse(Code::TypeMismatch, "a definition has one width");
        }
        Ok(if word { Ty::Word } else { Ty::Bool })
    }

    fn body(&mut self, results: &[Ty]) -> Read<Body> {
        if self.cursor.word("if") {
            return self.conditional(results);
        }
        if self.cursor.word("let") {
            self.cursor.at += 1;
            let name = self.new_name("a `let`")?;
            self.cursor.expect(":=", "a `let` binds with `:=`")?;
            let (value, ty) = self.expr(0, None)?;
            self.locals.push((name.clone(), ty));
            let rest = self.body(results)?;
            drop(self.locals.pop());
            return Ok(Body::Let(name, value, Box::new(rest)));
        }
        self.answers(results)
    }

    /// `if name : test then … else …`. The name is the proof `llvm_ops.lean` looks for; it computes nothing.
    fn conditional(&mut self, results: &[Ty]) -> Read<Body> {
        self.cursor.at += 1;
        let named = self.cursor.tokens.get(self.cursor.at + 1);
        if named.is_some_and(|token| token.tok == Tok::Sym(":")) {
            self.cursor.at += 2;
        }
        let test = self.of(Ty::Bool, 0)?;
        self.words(&["then"])?;
        let yes = self.body(results)?;
        self.words(&["else"])?;
        let no = self.body(results)?;
        Ok(Body::If(test, Box::new(yes), Box::new(no)))
    }

    /// One answer, or `(answer, answer, …)`.
    fn answers(&mut self, results: &[Ty]) -> Read<Body> {
        let [_, _, ..] = results else {
            let ty = results.first().copied().unwrap_or(Ty::Bool);
            return Ok(Body::Values(vec![self.of(ty, 0)?]));
        };
        self.cursor.expect("(", "write every answer: `(a, b)`")?;
        let mut values = Vec::with_capacity(results.len());
        for (index, ty) in results.iter().enumerate() {
            if index > 0 {
                self.cursor.expect(",", "another answer follows")?;
            }
            if let (1, 2, Some(checked)) = (index, results.len(), self.overflow(&values)?) {
                self.cursor.expect(")", "close the answers")?;
                return Ok(checked);
            }
            values.push(self.of(*ty, 0)?);
        }
        self.cursor.expect(")", "close the answers")?;
        Ok(Body::Values(values))
    }

    /// `a.saddOverflow b` after `a + b`: the pair is one intrinsic's answer. Beside anything else it is refused.
    fn overflow(&mut self, before: &[Term]) -> Read<Option<Body>> {
        let Some((receiver, test)) = self.cursor.ident().and_then(|name| name.split_once('.'))
        else {
            return Ok(None);
        };
        let Some((_, instruction, intrinsic)) = OVERFLOW.iter().find(|(name, _, _)| *name == test)
        else {
            return Ok(None);
        };
        let left = self.local(receiver);
        self.cursor.at += 1;
        let right = self.of(Ty::Word, u8::MAX)?;
        match (before, left) {
            ([Term::Binary(Op::Word(op), a, b)], Some((left, _)))
                if op == instruction && **a == left && **b == right =>
            {
                Ok(Some(Body::Checked(intrinsic, left, right)))
            }
            _ => self.refuse(
                Code::UnsupportedTerm,
                format!("`{test}` stands beside the answer it is about, on the same operands"),
            ),
        }
    }

    fn local(&self, name: &str) -> Option<Typed> {
        let found = self.locals.iter().find(|(local, _)| local == name);
        found.map(|(name, ty)| (Term::Name(name.clone(), *ty), *ty))
    }

    fn of(&mut self, wanted: Ty, floor: u8) -> Read<Term> {
        let place = self.cursor.place();
        let (term, ty) = self.expr(floor, Some(wanted))?;
        if ty == wanted {
            return Ok(term);
        }
        let message = format!("expected a {wanted:?}, found a {ty:?}");
        Err(Refusal::at(Code::TypeMismatch, place, message))
    }

    /// A value built from operators that bind at least as tightly as `floor`.
    fn expr(&mut self, floor: u8, wanted: Option<Ty>) -> Read<Typed> {
        let mut left = self.atom(wanted)?;
        while let Some((op, binding)) = self.infix(floor) {
            let place = self.cursor.place();
            self.cursor.at += 1;
            let (operand, result) = match op {
                Op::Both => (Ty::Bool, Ty::Bool),
                Op::Test(_) => (Ty::Word, Ty::Bool),
                Op::Word(_) => (Ty::Word, Ty::Word),
            };
            if left.1 != operand {
                let message = format!("the left operand is a {:?}", left.1);
                return Err(Refusal::at(Code::TypeMismatch, place, message));
            }
            let right = self.of(operand, binding + 1)?;
            left = (Term::Binary(op, Box::new(left.0), Box::new(right)), result);
        }
        Ok(left)
    }

    fn infix(&self, floor: u8) -> Option<(Op, u8)> {
        INFIX
            .iter()
            .find(|(symbol, _, binding)| self.cursor.sym(symbol) && *binding >= floor)
            .map(|(_, op, binding)| (*op, *binding))
    }

    fn atom(&mut self, wanted: Option<Ty>) -> Read<Typed> {
        let place = self.cursor.place();
        if self.cursor.eat("(") {
            let inner = self.expr(0, wanted)?;
            self.cursor.expect(")", "close the parenthesis")?;
            return Ok(inner);
        }
        let negative = self.cursor.eat("-");
        if let Some(Tok::Num(text)) = self.cursor.peek().map(|token| &token.tok) {
            self.cursor.at += 1;
            let value = crate::literal::int64(text, negative)
                .map_err(|code| Refusal::at(code, place, format!("`{text}` is not a word")))?;
            return Ok((Term::Int(value), Ty::Word));
        }
        if negative {
            return self.refuse(Code::UnsupportedLiteral, "only a number takes a sign");
        }
        let name = self.name("a term")?;
        if name == "true" || name == "false" {
            return Ok((Term::Bool(name == "true"), Ty::Bool));
        }
        if name == "BitVec.intMin" {
            return if self.width_here()? == self.width {
                Ok((Term::Least, Ty::Word))
            } else {
                self.refuse(Code::TypeMismatch, "a definition has one width")
            };
        }
        match self.local(&name) {
            Some(local) => Ok(local),
            None => self.call(place, &name),
        }
    }

    /// A division of `llvm_ops.lean`, or a definition above of the same width.
    fn call(&mut self, place: (usize, usize), name: &str) -> Read<Typed> {
        if let Some((_, instruction)) = DIVIDE.iter().find(|(division, _)| *division == name) {
            let left = self.of(Ty::Word, u8::MAX)?;
            let right = self.of(Ty::Word, u8::MAX)?;
            let quotient = Term::Binary(Op::Word(instruction), Box::new(left), Box::new(right));
            return Ok((quotient, Ty::Word));
        }
        let known = self.defs.iter().position(|def| def.name == name);
        let Some((index, def)) = known.and_then(|index| Some((index, self.defs.get(index)?)))
        else {
            let message = format!("`{name}` is not a parameter, a `let` or a definition above");
            return Err(Refusal::at(Code::UnknownName, place, message));
        };
        let [result] = *def.results.as_slice() else {
            let message = format!("`{name}` has more than one answer");
            return Err(Refusal::at(Code::UnsupportedTerm, place, message));
        };
        if def.width != self.width {
            let message = format!("`{name}` is for another width");
            return Err(Refusal::at(Code::TypeMismatch, place, message));
        }
        let types: Vec<Ty> = def.params.iter().map(|(_, ty)| *ty).collect();
        let mut arguments = Vec::with_capacity(types.len());
        for ty in types {
            arguments.push(self.of(ty, u8::MAX)?);
        }
        Ok((Term::Call(index, arguments), result))
    }
}
