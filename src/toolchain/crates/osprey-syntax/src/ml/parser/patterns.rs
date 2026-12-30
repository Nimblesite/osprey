//! ML patterns parsing.
use super::{
    is_constructor, MlArm, MlBinder, MlExpr, MlPattern, Parser, Position, TokKind, MINUS_OP,
};

impl Parser<'_> {
    /// `match scrutinee` + indented `pattern => body` arms.
    pub(in crate::ml) fn match_expr(&mut self) -> MlExpr {
        let pos = self.pos();
        self.advance(); // `match`
        let scrutinee = self.expr(0);
        if self.peek() == &TokKind::FatArrow {
            self.error_at(pos, crate::MATCH_IN_BRACKETS);
            self.skip_to_closing_bracket();
        }
        let arms = self.match_arms_block();
        MlExpr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            pos,
        }
    }

    /// Drops the arms of a `match` that brackets flattened onto one line, up to
    /// (not including) the bracket that closes the enclosing group, so the
    /// caller reads that bracket and parsing resumes after it
    /// ([FLAVOR-ML-MATCH-IN-BRACKETS]).
    fn skip_to_closing_bracket(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace if depth == 0 => return,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => depth -= 1,
                TokKind::Eof => return,
                _ => {}
            }
            self.advance();
        }
    }

    /// Parse an optional indented run of `pattern => body` arms shared by
    /// `match` and `select`.
    pub(in crate::ml) fn match_arms_block(&mut self) -> Vec<MlArm> {
        let mut arms = Vec::new();
        if self.eat(&TokKind::Indent) {
            while !self.at_block_end() {
                self.skip_separators();
                if self.at_block_end() {
                    break;
                }
                arms.push(self.match_arm());
            }
            let _ = self.eat(&TokKind::Dedent);
        }
        arms
    }

    pub(in crate::ml) fn match_arm(&mut self) -> MlArm {
        let pos = self.pos();
        let pattern = self.pattern();
        if !self.eat(&TokKind::FatArrow) {
            self.error(crate::missing("=>", " in this match arm"));
        }
        let body = self.body_after_eq();
        MlArm { pattern, body, pos }
    }

    /// A match pattern: one atom, or two or more joined by `|` into an
    /// or-pattern ([PATTERN-OR-SYNTAX]). In a pattern `|` joins alternatives;
    /// in a type declaration it still separates variants. A nested
    /// or-pattern in a juxtaposed slot is written in parentheses,
    /// `Digit (0 | 1)`, which [`Self::group_pattern`] reads through here.
    pub(in crate::ml) fn pattern(&mut self) -> MlPattern {
        let first = self.pattern_atom();
        if !matches!(self.peek(), TokKind::Pipe) {
            return first;
        }
        let mut alternatives = vec![first];
        while self.eat(&TokKind::Pipe) {
            alternatives.push(self.pattern_atom());
        }
        MlPattern::Or(alternatives)
    }

    /// `( p )` groups a single pattern and is erased at parse time
    /// ([FLAVOR-ML-PATTERN-GROUP]); it is what lets a clause head write
    /// `check (Node l r)`. A comma list `(a, b)` is a tuple pattern, each slot
    /// a pattern ([FLAVOR-ML-TUPLE], [PATTERN-TUPLE], [PATTERN-NESTED]).
    pub(in crate::ml) fn group_pattern(&mut self) -> MlPattern {
        self.advance(); // `(`
        let mut elements = vec![self.pattern()];
        while self.eat(&TokKind::Comma) {
            elements.push(self.pattern());
        }
        if !self.eat(&TokKind::RParen) {
            self.error(crate::missing(")", ""));
        }
        match elements.pop() {
            Some(only) if elements.is_empty() => only,
            Some(last) => {
                elements.push(last);
                MlPattern::Tuple(elements)
            }
            None => MlPattern::Wildcard,
        }
    }

    /// `{ a, b }` / `{ a, .. }` — a structural row pattern: named binders,
    /// optionally opened by a trailing `..` ([PATTERN-STRUCTURAL]).
    pub(in crate::ml) fn structural_pattern(&mut self) -> MlPattern {
        self.advance(); // `{`
        let mut fields = Vec::new();
        let mut open = false;
        loop {
            if matches!(self.peek(), TokKind::Dot) && matches!(self.peek_at(1), TokKind::Dot) {
                self.advance();
                self.advance();
                open = true;
                break; // `..` is always the final entry
            }
            match self.peek().clone() {
                TokKind::Ident(name) => {
                    let pos = self.pos();
                    self.advance();
                    let pattern = self.eat(&TokKind::Eq).then(|| self.pattern());
                    fields.push((
                        MlBinder {
                            name,
                            pos: Some(pos),
                        },
                        pattern,
                    ));
                }
                _ => break,
            }
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        if fields.is_empty() {
            // `{ .. }` would match every row and `{}` names nothing; a
            // structural pattern is closed-by-default over NAMED fields
            // ([PATTERN-STRUCTURAL]).
            self.error("This structural pattern names no fields. Name at least one.");
        }
        if !self.eat(&TokKind::RBrace) {
            self.error(crate::missing("}", ""));
        }
        MlPattern::Structural { fields, open }
    }

    /// A match pattern: `_`, a literal, `Ctor field…`, `( p )`, or a bare
    /// binding.
    pub(in crate::ml) fn pattern_atom(&mut self) -> MlPattern {
        match self.peek().clone() {
            // `-N` — a negative number literal pattern. The lexer splits this
            // into `-` then the magnitude, so fold the sign into the literal so
            // `-5` matches `-5`, mirroring the Default flavor ([FLAVOR-ML-MATCH]).
            TokKind::Op(op)
                if op == MINUS_OP
                    && matches!(
                        self.peek_at(1),
                        TokKind::Int(_) | TokKind::IntMinMagnitude | TokKind::Float(_)
                    ) =>
            {
                self.advance(); // `-`
                match self.peek().clone() {
                    TokKind::Int(n) => {
                        self.advance();
                        MlPattern::Int(-n)
                    }
                    TokKind::IntMinMagnitude => {
                        self.advance();
                        MlPattern::Int(i64::MIN)
                    }
                    TokKind::Float(x) => {
                        self.advance();
                        MlPattern::Float(-x)
                    }
                    _ => MlPattern::Wildcard,
                }
            }
            TokKind::Int(n) => {
                self.advance();
                MlPattern::Int(n)
            }
            TokKind::IntMinMagnitude => {
                self.error(crate::int_out_of_range(crate::I64_MIN_MAGNITUDE));
                self.advance();
                MlPattern::Wildcard
            }
            TokKind::Float(x) => {
                self.advance();
                MlPattern::Float(x)
            }
            TokKind::Str(raw) => {
                self.advance();
                MlPattern::Str(raw)
            }
            TokKind::KwTrue => {
                self.advance();
                MlPattern::Bool(true)
            }
            TokKind::KwFalse => {
                self.advance();
                MlPattern::Bool(false)
            }
            TokKind::Ident(name) => {
                let pos = self.pos();
                self.advance();
                self.ident_pattern(name, pos)
            }
            TokKind::LBracket => self.list_pattern(),
            TokKind::LParen => self.group_pattern(),
            TokKind::LBrace => self.structural_pattern(),
            other => {
                self.error(format!("Osprey did not expect {} in this pattern. Remove it, or check the code just before it.", crate::ml::token::described(&other)));
                MlPattern::Wildcard
            }
        }
    }

    /// `[ p, … ]` or `[ p, …, ...rest ]` — a list pattern with fixed-prefix
    /// element patterns and an optional trailing `...name` rest-binder
    /// ([FLAVOR-ML-MATCH], [TYPE-LIST-PATTERNS]). Layout is suppressed inside
    /// brackets, so elements may span lines.
    pub(in crate::ml) fn list_pattern(&mut self) -> MlPattern {
        self.advance(); // `[`
        let mut elements = Vec::new();
        let mut rest = None;
        if !matches!(self.peek(), TokKind::RBracket) {
            loop {
                if let Some(name) = self.rest_binder() {
                    rest = Some(name);
                    break; // `...rest` is always the final element
                }
                elements.push(self.pattern());
                if !self.more_in_list(&TokKind::RBracket) {
                    break;
                }
            }
        }
        if !self.eat(&TokKind::RBracket) {
            self.error(crate::missing("]", ""));
        }
        MlPattern::List { elements, rest }
    }

    /// A `...name` rest-binder (three `.` tokens then an identifier), consumed
    /// only when it is actually present. Returns the bound name, or `None`.
    pub(in crate::ml) fn rest_binder(&mut self) -> Option<MlBinder> {
        let is_spread = matches!(self.peek(), TokKind::Dot)
            && matches!(self.peek_at(1), TokKind::Dot)
            && matches!(self.peek_at(2), TokKind::Dot);
        if !is_spread {
            return None;
        }
        self.advance();
        self.advance();
        self.advance();
        let pos = self.pos();
        self.ident().map(|name| MlBinder {
            name,
            pos: Some(pos),
        })
    }

    /// A run of bare `name` tokens, each a binder with its position: a
    /// constructor's payload fields or a handle arm's parameters
    /// ([FLAVOR-ML-MATCH]).
    pub(in crate::ml) fn binder_run(&mut self) -> Vec<MlBinder> {
        let mut binders = Vec::new();
        while let TokKind::Ident(name) = self.peek() {
            binders.push(MlBinder {
                name: name.clone(),
                pos: Some(self.pos()),
            });
            self.advance();
        }
        binders
    }

    /// `_` → wildcard; `Ctor a b` → constructor binding payload fields; a bare
    /// lowercase name → a binding ([FLAVOR-ML-MATCH]).
    pub(in crate::ml) fn ident_pattern(&mut self, name: String, pos: Position) -> MlPattern {
        let name = self.qualified_name_tail(name);
        if name == "_" {
            return MlPattern::Wildcard;
        }
        if is_constructor(&name) {
            if self.at_labelled_slots() {
                return MlPattern::Labelled {
                    name,
                    slots: self.labelled_slots(),
                };
            }
            return MlPattern::Ctor {
                name,
                slots: self.slot_run(),
            };
        }
        MlPattern::Bind(MlBinder {
            name,
            pos: Some(pos),
        })
    }

    /// Whether `( field =` opens a labelled constructor pattern.
    fn at_labelled_slots(&self) -> bool {
        matches!(self.peek(), TokKind::LParen)
            && matches!(self.peek_at(1), TokKind::Ident(_))
            && matches!(self.peek_at(2), TokKind::Eq)
    }

    /// `( field = p, … )` after a constructor ([PATTERN-NESTED]).
    fn labelled_slots(&mut self) -> Vec<(String, MlPattern)> {
        self.advance(); // `(`
        let mut slots = Vec::new();
        while let TokKind::Ident(field) = self.peek().clone() {
            self.advance();
            if !self.eat(&TokKind::Eq) {
                self.error(
                    "A labelled constructor pattern must write each field as `field = pattern`.",
                );
            }
            slots.push((field, self.pattern()));
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        if !self.eat(&TokKind::RParen) {
            self.error(crate::missing(")", ""));
        }
        slots
    }

    /// A constructor's positional slots: binders, `_`, payload-free variants,
    /// literals, and parenthesised, list or row patterns ([PATTERN-NESTED]).
    fn slot_run(&mut self) -> Vec<MlPattern> {
        let mut slots = Vec::new();
        loop {
            let slot = match self.peek().clone() {
                TokKind::Ident(name) => {
                    let pos = self.pos();
                    self.advance();
                    match name.as_str() {
                        "_" => MlPattern::Wildcard,
                        _ if is_constructor(&name) => MlPattern::Ctor {
                            name,
                            slots: Vec::new(),
                        },
                        _ => MlPattern::Bind(MlBinder {
                            name,
                            pos: Some(pos),
                        }),
                    }
                }
                TokKind::Int(_)
                | TokKind::Float(_)
                | TokKind::Str(_)
                | TokKind::KwTrue
                | TokKind::KwFalse
                | TokKind::LParen
                | TokKind::LBracket
                | TokKind::LBrace => self.pattern_atom(),
                _ => return slots,
            };
            slots.push(slot);
        }
    }
}
