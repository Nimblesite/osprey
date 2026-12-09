//! ML conditional expressions ([FLAVOR-ML-IF]): the two-way `if c then a else b`, its `else if`
//! chain, and the multi-way layout form — `if` closing its line, then indented
//! `condition then result` cases and a final `else result`. Every form becomes nested two-way
//! [`MlExpr::If`] steps, which lower to the Boolean match Default's `if` lowers to.
//!
//! `if` and `else` are keywords. `then` is one only where it ends an `if` condition, so published
//! code that names a function or a parameter `then` keeps compiling.
use super::{MlExpr, Parser, Position, TokKind};

/// The word that ends an `if` condition.
const THEN: &str = "then";

/// Why an `if` needs its `else`.
const MISSING_ELSE: &str =
    "This `if` has no `else`. Add `else` and the value to use when no condition holds.";

/// Why a multi-way `if` refuses a case after its `else`.
const CASE_AFTER_ELSE: &str =
    "This case follows the `else`, so it can never be chosen. Move the `else` to the last line.";

impl Parser<'_> {
    /// `if` at the current token, in either the two-way or the multi-way form.
    pub(in crate::ml) fn if_expr(&mut self) -> MlExpr {
        let at = self.pos();
        self.advance(); // `if`
        if self.eat(&TokKind::Indent) {
            return self.multi_way_if(at);
        }
        let Some((condition, then)) = self.condition_then() else {
            while !matches!(
                self.peek(),
                TokKind::Newline | TokKind::Dedent | TokKind::Eof
            ) {
                self.advance();
            }
            return MlExpr::Bool(false);
        };
        self.skip_newline_before_else();
        let otherwise = self.else_branch(at);
        conditional(condition, then, otherwise)
    }

    /// `condition then result`: one case of either form. `None` once the `then` is missing, so the
    /// one error stands alone.
    fn condition_then(&mut self) -> Option<(MlExpr, MlExpr)> {
        self.if_conditions = self.if_conditions.saturating_add(1);
        let condition = self.expr(0);
        let ended = self.at_then(0);
        self.if_conditions = self.if_conditions.saturating_sub(1);
        if ended {
            self.advance();
        } else {
            self.error(crate::missing(THEN, " after this condition"));
            return None;
        }
        Some((condition, self.body_after_eq()))
    }

    /// Whether the token `j` ahead is the `then` that ends an enclosing `if` condition.
    pub(in crate::ml) fn at_then(&self, j: usize) -> bool {
        self.if_conditions > 0 && matches!(self.peek_at(j), TokKind::Ident(word) if word == THEN)
    }

    /// `else result` after a two-way case; `else if …` recurses through the result.
    fn else_branch(&mut self, at: Position) -> MlExpr {
        if !self.eat(&TokKind::KwElse) {
            self.error_at(at, MISSING_ELSE);
            return MlExpr::Bool(false);
        }
        self.body_after_eq()
    }

    /// An `else` that starts its own line, aligned with its `if`, continues the expression.
    fn skip_newline_before_else(&mut self) {
        if matches!(self.peek(), TokKind::Newline) && matches!(self.peek_at(1), TokKind::KwElse) {
            self.advance();
        }
    }

    /// The indented cases of a multi-way `if`, folded from the last case back.
    fn multi_way_if(&mut self, at: Position) -> MlExpr {
        let mut cases = Vec::new();
        let mut otherwise = None;
        while !self.at_block_end() {
            self.skip_separators();
            if self.at_block_end() {
                break;
            }
            if otherwise.is_some() {
                self.error(CASE_AFTER_ELSE);
                return self.abandon_block();
            }
            if self.eat(&TokKind::KwElse) {
                otherwise = Some(self.body_after_eq());
                continue;
            }
            match self.condition_then() {
                Some(case) => cases.push(case),
                None => return self.abandon_block(),
            }
        }
        let _ = self.eat(&TokKind::Dedent);
        let Some(otherwise) = otherwise else {
            self.error_at(at, MISSING_ELSE);
            return MlExpr::Bool(false);
        };
        cases
            .into_iter()
            .rev()
            .fold(otherwise, |otherwise, (condition, then)| {
                conditional(condition, then, otherwise)
            })
    }

    /// Skips the rest of a multi-way block after its one error.
    fn abandon_block(&mut self) -> MlExpr {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokKind::Eof => break,
                TokKind::Indent => depth = depth.saturating_add(1),
                TokKind::Dedent if depth == 0 => {
                    self.advance();
                    break;
                }
                TokKind::Dedent => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.advance();
        }
        MlExpr::Bool(false)
    }
}

fn conditional(condition: MlExpr, then: MlExpr, otherwise: MlExpr) -> MlExpr {
    MlExpr::If {
        condition: Box::new(condition),
        then: Box::new(then),
        otherwise: Box::new(otherwise),
    }
}
