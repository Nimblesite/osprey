//! ML conditional expressions ([FLAVOR-ML-IF]), spelled with the same `=>` as every other ML
//! branch (`match`, `handle`, lambdas): the two-way `if c => a else b`, its `else if` chain, and
//! the multi-way layout form — `if` closing its line, then indented `condition => result` cases
//! and a final `else => result` (Cheng & Parreaux, "The Ultimate Conditional Syntax", OOPSLA
//! 2024). Every form becomes nested two-way [`MlExpr::If`] steps, which lower to the Boolean match
//! Default's `if` lowers to.
use super::{MlExpr, Parser, Position, TokKind};

/// The arrow that ends an `if` condition.
const ARROW: &str = "=>";

/// Why an `if` needs its `else`.
const MISSING_ELSE: &str =
    "This `if` has no `else`. Add `else` and the value to use when no condition holds.";

/// Why a multi-way `if` refuses a case after its `else`.
const CASE_AFTER_ELSE: &str =
    "This case follows the `else`, so it can never be chosen. Move the `else` to the last line.";

/// Why a multi-way `if` needs a condition before its `else`.
const NO_CASES: &str =
    "This `if` has no conditions, only an `else`. Add a `condition => value` line, or use the value directly.";

/// One `condition => result` case, with the condition's position.
type Case = (MlExpr, MlExpr, Position);

impl Parser<'_> {
    /// `if` at the current token, in either the two-way or the multi-way form.
    pub(in crate::ml) fn if_expr(&mut self) -> MlExpr {
        let at = self.pos();
        self.advance(); // `if`
        if self.eat(&TokKind::Indent) {
            return self.multi_way_if(at);
        }
        let Some(case) = self.case() else {
            self.skip_line_in_brackets();
            return MlExpr::Bool(false);
        };
        let otherwise = self.else_branch(at);
        conditional(case, otherwise)
    }

    /// `condition => result`: one case of either form. `None` once the `=>` is missing, so the
    /// one error stands alone.
    fn case(&mut self) -> Option<Case> {
        let pos = self.pos();
        let condition = self.expr(0);
        if !self.eat(&TokKind::FatArrow) {
            self.error(crate::missing(ARROW, " after this condition"));
            return None;
        }
        Some((condition, self.body_after_eq(), pos))
    }

    /// `else result` after a two-way case; `else if …` recurses through the result. An `else`
    /// starting its own line continues the expression: aligned with the line above (a `Newline`)
    /// or indented under it (an `Indent`, whose `Dedent` it then consumes).
    fn else_branch(&mut self, at: Position) -> MlExpr {
        let indented = match (self.peek(), self.peek_at(1)) {
            (TokKind::Newline, TokKind::KwElse) => {
                self.advance();
                false
            }
            (TokKind::Indent, TokKind::KwElse) => {
                self.advance();
                true
            }
            _ => false,
        };
        if !self.eat(&TokKind::KwElse) {
            self.error_at(at, MISSING_ELSE);
            return MlExpr::Bool(false);
        }
        let otherwise = self.body_after_eq();
        if indented {
            let _ = self.eat(&TokKind::Dedent);
        }
        otherwise
    }

    /// The indented cases of a multi-way `if`, folded from the last case back.
    fn multi_way_if(&mut self, at: Position) -> MlExpr {
        let mut cases = Vec::new();
        let mut otherwise = None;
        loop {
            self.skip_separators();
            if self.at_block_end() {
                break;
            }
            if otherwise.is_some() {
                self.error(CASE_AFTER_ELSE);
                return self.abandon_block();
            }
            if matches!(self.peek(), TokKind::KwElse) {
                otherwise = self.else_case(cases.is_empty());
                if otherwise.is_none() {
                    return self.abandon_block();
                }
                continue;
            }
            match self.case() {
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
            .fold(otherwise, |otherwise, case| conditional(case, otherwise))
    }

    /// `else => result`, the last case of a multi-way `if`.
    fn else_case(&mut self, first: bool) -> Option<MlExpr> {
        if first {
            self.error(NO_CASES);
            return None;
        }
        self.advance(); // `else`
        if !self.eat(&TokKind::FatArrow) {
            self.error(crate::missing(ARROW, " after `else`"));
            return None;
        }
        Some(self.body_after_eq())
    }

    /// Skips the rest of a broken two-way `if` on its line, stopping at the bracket or comma that
    /// encloses it, so its one error stands alone.
    fn skip_line_in_brackets(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokKind::Newline | TokKind::Indent | TokKind::Dedent | TokKind::Eof => break,
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => {
                    depth = depth.saturating_add(1);
                }
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace | TokKind::Comma
                    if depth == 0 =>
                {
                    break;
                }
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.advance();
        }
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

fn conditional((condition, then, pos): Case, otherwise: MlExpr) -> MlExpr {
    MlExpr::If {
        condition: Box::new(condition),
        then: Box::new(then),
        otherwise: Box::new(otherwise),
        pos,
    }
}
