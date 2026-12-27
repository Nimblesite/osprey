//! The term grammar of [MATH-CODE-FRAGMENT], checked as it is read: every
//! name resolves and every operand, argument and branch has its type.

use crate::lex::Tok;
use crate::literal;
use crate::model::{Expr, Op, Tail, Ty};
use crate::names::{arity, Function, Head, PolyOp};
use crate::operators::{resolve_poly_pair, right_hint, COMPARED};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

pub(crate) type Typed<T> = Result<(T, Ty), Refusal>;

/// One value term, its type, and its exact `i64` value when it was written as
/// a bare decimal integer literal (allowing `0 <= n` to coerce to `Int64`).
pub(crate) type Val = (Expr, Ty, Option<i64>);

/// The binding of Lean's prefix `-`, and of the operand it reads.
const NEGATION: u8 = 75;

/// What to write where a term should stand and none does.
const MISSING_TERM: &str = "a term is missing here: write a number, a name or a parenthesised term";

pub(crate) fn mismatch(place: (usize, usize), found: Ty, wanted: Ty, what: &str) -> Refusal {
    let message = format!("{what} is `{}`, found `{}`", wanted.lean(), found.lean());
    Refusal::at(Code::TypeMismatch, place, message)
}

pub(crate) fn require(
    place: (usize, usize),
    found: Ty,
    wanted: Ty,
    what: &str,
) -> Result<(), Refusal> {
    if found == wanted {
        Ok(())
    } else {
        Err(mismatch(place, found, wanted, what))
    }
}

/// `-term` on `Float`: a negative literal, otherwise multiplication by `-1.0`,
/// which flips the sign of every non-NaN value exactly ([MATH-CODE-MEANING]).
fn negated_float(term: Expr) -> Expr {
    match term {
        Expr::Num(text) => match text.strip_prefix('-') {
            Some(positive) => Expr::Num(positive.to_owned()),
            None => Expr::Num(format!("-{text}")),
        },
        other => Expr::Binary(
            Op::Mul,
            Box::new(Expr::Num("-1.0".to_owned())),
            Box::new(other),
        ),
    }
}

/// `-term` on `Int64`: Lean's wrapping two's-complement negation (`wrapSub (0, x)`).
fn negated_int64(term: Expr) -> Expr {
    match term {
        Expr::Int(value) => Expr::Int(value.wrapping_neg()),
        other => Expr::Call("wrapSub".to_owned(), vec![Expr::Int(0), other]),
    }
}

impl Reader<'_> {
    /// A term where an `if` or a `let` may stand.
    pub(crate) fn tail(&mut self, expected: Option<Ty>) -> Typed<Tail> {
        if self.word("if") {
            self.conditional(expected)
        } else if self.word("let") {
            self.binding(expected)
        } else {
            self.expr(0, expected)
                .map(|(term, ty, _)| (Tail::Expr(term), ty))
        }
    }

    fn conditional(&mut self, expected: Option<Ty>) -> Typed<Tail> {
        self.at += 1;
        let place = self.place();
        let (test, test_ty, _) = self.expr(0, Some(Ty::Bool))?;
        require(place, test_ty, Ty::Bool, "the test of an `if`")?;
        self.keyword("then")?;
        let (yes, ty) = self.tail(expected)?;
        self.keyword("else")?;
        let place = self.place();
        let (no, no_ty) = self.tail(Some(ty))?;
        require(place, no_ty, ty, "the first branch of this `if`")?;
        Ok((Tail::If(test, Box::new(yes), Box::new(no)), ty))
    }

    fn keyword(&mut self, word: &str) -> Result<(), Refusal> {
        if !self.word(word) {
            return self.refuse(
                Code::UnexpectedToken,
                format!("an `if` reads `if test then value else value`; `{word}` is missing here"),
            );
        }
        self.at += 1;
        Ok(())
    }

    fn binding(&mut self, expected: Option<Ty>) -> Typed<Tail> {
        let column = self.place().1;
        self.at += 1;
        let name = self.local_name()?;
        let declared = if self.eat(":") {
            Some(self.ty()?)
        } else {
            None
        };
        self.expect(":=", "a `let` binds with `:=`")?;
        let place = self.place();
        let (value, ty) = self.bound_value(column, declared)?;
        require(
            place,
            ty,
            declared.unwrap_or(ty),
            "the declared type of this `let`",
        )?;
        self.binding_end()?;
        self.locals.push((name.clone(), ty));
        let body = self.tail(expected);
        drop(self.locals.pop());
        let (body, body_ty) = body?;
        Ok((Tail::Let(name, Box::new(value), Box::new(body)), body_ty))
    }

    fn local_name(&mut self) -> Result<String, Refusal> {
        self.new_name(|_| false, "a `let`")
    }

    /// A binder's name, refused when it shadows a name in scope or one `also_taken` names.
    pub(crate) fn new_name(
        &mut self,
        also_taken: impl Fn(&str) -> bool,
        binder: &str,
    ) -> Result<String, Refusal> {
        let shadowed = self
            .ident()
            .filter(|name| self.in_scope(name) || also_taken(name));
        if let Some(name) = shadowed {
            let fix = format!("`{name}` is already in scope; {binder} takes a new name");
            return self.refuse(Code::ShadowedName, fix);
        }
        self.fresh_name(crate::model::reserved)
    }

    /// The value of a `let` at `column`: an argument may not start at or left
    /// of that column on a later line, exactly as Lean ends the binding there.
    fn bound_value(&mut self, column: usize, expected: Option<Ty>) -> Typed<Tail> {
        if self.word("let") {
            let fix = "a `let` inside a `let` value; bind the inner one on its own line first";
            return self.refuse(Code::UnsupportedTerm, fix);
        }
        self.let_columns.push(column);
        let value = self.tail(expected);
        let _ = self.let_columns.pop();
        value
    }

    fn binding_end(&mut self) -> Result<(), Refusal> {
        if self.eat(";") || self.on_new_line() {
            return Ok(());
        }
        self.refuse(
            Code::UnexpectedToken,
            "a `let` ends with a line break or `;`",
        )
    }

    /// A value built from operators, by Lean's precedence: `floor` is the
    /// least binding an operator may have to continue this term.
    pub(crate) fn expr(&mut self, floor: u8, expected: Option<Ty>) -> Result<Val, Refusal> {
        let left_expected = expected.filter(|ty| *ty != Ty::Bool);
        let mut left = self.prefix(floor, left_expected)?;
        let mut compared = false;
        while let Some((infix, next)) = self.infix(floor) {
            let place = self.place();
            if compared && next == COMPARED {
                let fix = "Lean's comparisons do not chain; parenthesise one of them";
                return self.refuse(Code::UnexpectedToken, fix);
            }
            compared = next == COMPARED;
            self.at += 1;
            let right_expected = right_hint(infix, left.1);
            let right = self.expr(next, right_expected)?;
            left = self.combine(place, infix, left, right)?;
        }
        if self.sym("=") {
            let fix = "`=` states a proposition; compare values with `==`";
            return self.refuse(Code::UnsupportedTerm, fix);
        }
        Ok(left)
    }

    /// Lean reads the operand of `-` at 75 and of `!` and `¬` at 40. A `-`
    /// term binds at 75 itself, so it cannot be the bare operand of `^`.
    fn prefix(&mut self, floor: u8, expected: Option<Ty>) -> Result<Val, Refusal> {
        let place = self.place();
        if self.sym("-") && floor > NEGATION {
            let fix = "Lean does not read a leading `-` as the operand of `^`; parenthesise it";
            return self.refuse(Code::UnexpectedToken, fix);
        }
        if self.eat("-") {
            return self.negate(place, expected);
        }
        if self.eat("!") || self.eat("¬") {
            let (term, ty, _) = self.expr(40, Some(Ty::Bool))?;
            require(place, ty, Ty::Bool, "the operand of a negation")?;
            return Ok((Expr::Not(Box::new(term)), Ty::Bool, None));
        }
        self.application(expected)
    }

    fn negate(&mut self, place: (usize, usize), expected: Option<Ty>) -> Result<Val, Refusal> {
        if expected == Some(Ty::Int64)
            && let Some(Tok::Num(text)) = self.peek().map(|token| &token.tok)
        {
            let value = self.parse_int64(text, true)?;
            self.at += 1;
            return Ok((Expr::Int(value), Ty::Int64, Some(value)));
        }
        let (term, ty, int_lit) = self.expr(NEGATION, expected)?;
        match ty {
            Ty::Float => Ok((
                negated_float(term),
                Ty::Float,
                int_lit.and_then(i64::checked_neg),
            )),
            Ty::Int64 => {
                let negated = negated_int64(term);
                if matches!(negated, Expr::Call(..)) {
                    self.uses_builtin(place, "wrapSub")?;
                }
                Ok((negated, Ty::Int64, None))
            }
            Ty::Bool | Ty::UInt64 | Ty::Record(_) | Ty::Cells => {
                Err(mismatch(place, ty, Ty::Float, "the operand of `-`"))
            }
        }
    }

    fn application(&mut self, expected: Option<Ty>) -> Result<Val, Refusal> {
        let place = self.place();
        let term = match self.head(expected)? {
            Head::Value(term, Ty::Cells, _) => self.applied(term)?,
            Head::Value(term, ty, int_lit) => (term, ty, int_lit),
            Head::Function(function) => {
                let (expr, ty) = self.call(place, function)?;
                (expr, ty, None)
            }
            Head::Polymorphic(op) => {
                let (expr, ty) = self.call_poly(place, op, expected)?;
                (expr, ty, None)
            }
        };
        self.same_line()?;
        Ok(term)
    }

    /// Lean continues an application onto a later line; the fragment keeps
    /// arguments on the head's line, so a later-line argument is refused
    /// unless it is where Lean itself ends an enclosing `let`, or it starts
    /// its line in column 0, where the next command begins.
    fn same_line(&mut self) -> Result<(), Refusal> {
        let column = self.place().1;
        if !self.at_atom() || !self.on_new_line() || column == 0 {
            return Ok(());
        }
        if self
            .let_columns
            .last()
            .is_some_and(|binding| column <= *binding)
        {
            return Ok(());
        }
        let fix = "Lean reads this as one more argument; keep arguments on the function's line";
        self.refuse(Code::MultilineApplication, fix)
    }

    pub(crate) fn at_atom(&self) -> bool {
        self.at_name()
            || self.sym("(")
            || self.sym("{")
            || matches!(self.peek().map(|token| &token.tok), Some(Tok::Num(_)))
    }

    fn call(&mut self, place: (usize, usize), function: Function) -> Typed<Expr> {
        let Function {
            callee,
            bound: mut arguments,
            params,
            result,
        } = function;
        let mut wanted = params.iter();
        while self.at_atom() && !self.on_new_line() {
            let at = self.place();
            let Some(&want) = wanted.next() else {
                drop(self.argument(None)?);
                return Err(arity(place, &callee, params.len()));
            };
            let (argument, ty, _) = self.argument(Some(want))?;
            require(at, ty, want, "this argument")?;
            arguments.push(argument);
        }
        let missing = wanted.len();
        if let Some(store) = self.store(&callee, &arguments).filter(|_| missing == 1) {
            return Ok((store, Ty::Cells));
        }
        if missing > 0 {
            self.same_line()?;
            return Err(arity(place, &callee, params.len()));
        }
        Ok((Expr::Call(callee, arguments), result))
    }

    /// Polymorphic `min a b` / `max a b` over `Float` (`leanMin`/`leanMax`) or `Int64` (`min`/`max`).
    fn call_poly(
        &mut self,
        place: (usize, usize),
        op: PolyOp,
        expected: Option<Ty>,
    ) -> Typed<Expr> {
        let numeric_hint = expected.filter(|ty| matches!(ty, Ty::Float | Ty::Int64 | Ty::UInt64));
        let first_at = self.place();
        if !self.at_atom() || self.on_new_line() {
            self.same_line()?;
            return Err(arity(place, op.name(), 2));
        }
        let first = self.argument(numeric_hint)?;
        let second_at = self.place();
        if !self.at_atom() || self.on_new_line() {
            self.same_line()?;
            return Err(arity(place, op.name(), 2));
        }
        let second_hint = if first.1.is_integer() {
            Some(first.1)
        } else {
            numeric_hint
        };
        let second = self.argument(second_hint)?;
        if self.at_atom() && !self.on_new_line() {
            drop(self.argument(None)?);
            return Err(arity(place, op.name(), 2));
        }
        let (a, b, ty) = resolve_poly_pair(first_at, second_at, op, first, second)?;
        let callee = match ty {
            Ty::Float => op.float_callee(),
            Ty::Int64 | Ty::UInt64 => op.name(),
            Ty::Bool | Ty::Record(_) | Ty::Cells => {
                return Err(mismatch(first_at, ty, Ty::Float, op.name()))
            }
        };
        self.uses_builtin(place, callee)?;
        Ok((Expr::Call(callee.to_owned(), vec![a, b]), ty))
    }

    pub(crate) fn argument(&mut self, expected: Option<Ty>) -> Result<Val, Refusal> {
        let place = self.place();
        match self.head(expected)? {
            Head::Value(term, ty, int_lit) => Ok((term, ty, int_lit)),
            Head::Function(function) => Err(arity(place, &function.callee, function.params.len())),
            Head::Polymorphic(op) => Err(arity(place, op.name(), 2)),
        }
    }

    fn head(&mut self, expected: Option<Ty>) -> Result<Head, Refusal> {
        let Some(token) = self.peek() else {
            return self.refuse(Code::UnexpectedToken, MISSING_TERM);
        };
        let place = (token.line, token.column);
        match &token.tok {
            Tok::Num(text) => self.number(text, expected),
            Tok::Ident(name) if name == "true" || name == "false" => {
                self.at += 1;
                Ok(Head::Value(Expr::Bool(name == "true"), Ty::Bool, None))
            }
            Tok::Ident(name) if self.at_name() => {
                self.at += 1;
                self.resolve(place, name)
            }
            Tok::Sym("(") => self.parenthesised(expected),
            Tok::Sym("{") => self.braces(expected),
            _ => self.unreadable(),
        }
    }

    fn number(&mut self, text: &str, expected: Option<Ty>) -> Result<Head, Refusal> {
        if let Some(integer) = expected.filter(|ty| ty.is_integer()) {
            let value = self.parse_int64(text, false)?;
            self.at += 1;
            return Ok(Head::Value(Expr::Int(value), integer, Some(value)));
        }
        let decimal = literal::decimal(text).or_else(|code| {
            let fix = match code {
                Code::LiteralOutOfRange => "is not a finite binary64 value",
                _ => "is not a decimal literal: digits, an optional fraction, an optional exponent",
            };
            self.refuse(code, format!("`{text}` {fix}"))
        })?;
        let plain = literal::int64(text, false).ok();
        self.at += 1;
        Ok(Head::Value(Expr::Num(decimal), Ty::Float, plain))
    }

    fn parse_int64(&self, text: &str, negative: bool) -> Result<i64, Refusal> {
        literal::int64(text, negative).or_else(|code| {
            let fix = match code {
                Code::LiteralOutOfRange => "is outside the signed 64-bit `Int64` range",
                _ => "is not an integer literal for `Int64`; write decimal digits only",
            };
            self.refuse(code, format!("`{text}` {fix}"))
        })
    }

    fn unreadable<T>(&self) -> Result<T, Refusal> {
        if self.word("if") || self.word("let") {
            let fix = "an `if` or `let` cannot stand as an operand; bind it with `let` first";
            return self.refuse(Code::NestedConditional, fix);
        }
        if self.word("fun") || self.word("match") || self.word("do") || self.word("by") {
            return self.refuse(
                Code::UnsupportedTerm,
                "this term form is outside the fragment",
            );
        }
        self.refuse(Code::UnexpectedToken, MISSING_TERM)
    }

    fn parenthesised(&mut self, expected: Option<Ty>) -> Result<Head, Refusal> {
        self.at += 1;
        let (term, ty, int_lit) = self.expr(0, expected)?;
        if self.sym(":") {
            let fix =
                "a type ascription is outside the fragment; the types of the definition decide";
            return self.refuse(Code::UnsupportedTerm, fix);
        }
        self.expect(")", "close the parenthesis")?;
        match self
            .peek()
            .map(|token| (&token.tok, (token.line, token.column)))
        {
            Some((Tok::Field(method), place)) => {
                self.at += 1;
                self.member(place, method, term, ty)
            }
            _ => Ok(Head::Value(term, ty, int_lit)),
        }
    }
}
