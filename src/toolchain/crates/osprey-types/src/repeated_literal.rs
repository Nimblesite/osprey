//! Repeated literals. Implements [TYPE-WARNINGS-REPEATED-LITERAL].
//!
//! A long string, or a list of literals, written again and again in one file
//! is a constant that was never named: a change to it must be made at every
//! copy, and a copy that is missed drifts silently. Duplication is a bug, so
//! a literal of at least [`MIN_CHARS`] characters written at least
//! [`MIN_COUNT`] times is reported once, at its first use. Pattern literals
//! are not expressions (a pattern cannot name a constant), so they never count.

use std::collections::{BTreeMap, HashSet};

use osprey_ast::{
    stmt_meta::statement_position, walk_program, AstVisitor, Expr, Position, Program, Stmt,
};

use crate::TypeWarning;

/// Shared rule identifier for compiler and editor diagnostics.
pub(crate) const REPEATED_LITERAL: &str = "repeated-literal";

/// The shortest literal, as written, that is worth naming.
const MIN_CHARS: usize = 12;

/// How many copies make a literal a constant that was never named.
const MIN_COUNT: usize = 3;

/// How much of a long literal the message quotes.
const SHOWN_CHARS: usize = 32;

/// Every literal of `program` written [`MIN_COUNT`] or more times, in the
/// order of each one's first use.
#[must_use]
pub(crate) fn repeated_literals(program: &Program) -> Vec<TypeWarning> {
    let mut literals = Literals::default();
    walk_program(program, &mut literals);
    let mut repeated: Vec<&Seen> = literals
        .seen
        .values()
        .filter(|seen| seen.count >= MIN_COUNT)
        .collect();
    repeated.sort_by_key(|seen| seen.order);
    repeated
        .into_iter()
        .map(|seen| {
            let remedy = if literals.escaping.contains(&seen.spelled) {
                "Name it once in a zero-argument function and call that."
            } else {
                "Name it once as a constant and use that."
            };
            TypeWarning {
                message: format!(
                    "The literal `{}` is written {} times in this file. {remedy}",
                    shortened(&seen.spelled),
                    seen.count
                ),
                position: seen.first,
                rule: REPEATED_LITERAL,
            }
        })
        .collect()
}

/// One literal: how often it is written, and where first.
struct Seen {
    spelled: String,
    count: usize,
    first: Option<Position>,
    order: usize,
}

/// The literals met so far, keyed by their Default spelling, and the position
/// of the innermost statement around the walk (a string carries none).
#[derive(Default)]
struct Literals {
    seen: BTreeMap<String, Seen>,
    /// Literals returned from a function/lambda or passed as an argument:
    /// hoisting them into a top-level constant is refused by `--memory=ownership`,
    /// so the remedy suggests a zero-argument function instead.
    escaping: HashSet<String>,
    at: Option<Position>,
    /// Texts a flavor's lowering wrote, which the walk meets after their call.
    unwritten: HashSet<*const Expr>,
}

impl AstVisitor for Literals {
    fn statement(&mut self, statement: &Stmt) {
        if let Some(position) = statement_position(statement) {
            self.at = Some(position);
        }
        if let Stmt::Function { body, .. } = statement {
            self.mark_escaping(body);
        }
    }

    fn expression(&mut self, expression: &Expr) {
        self.leave_out_compiler_words(expression);
        if self.unwritten.contains(&std::ptr::from_ref(expression)) {
            return;
        }
        let at = match expression {
            Expr::List(_, Some(position)) => Some(*position),
            _ => self.at,
        };
        if let Some(spelled) =
            spelling(expression).filter(|_| written_chars(expression) >= MIN_CHARS)
        {
            self.record(spelled, at);
        }
        self.mark_call_or_lambda(expression);
    }
}

impl Literals {
    /// Only what stands in the file counts, and a flavor hands its runtime names of its own.
    fn leave_out_compiler_words(&mut self, expression: &Expr) {
        if let Expr::Call {
            function,
            arguments,
            ..
        } = expression
            && matches!(&**function, Expr::Identifier(name) if osprey_syntax::takes_compiler_words(name))
        {
            let texts = arguments
                .iter()
                .filter(|argument| matches!(argument, Expr::Str(_)));
            self.unwritten.extend(texts.map(std::ptr::from_ref));
        }
    }

    fn record(&mut self, spelled: String, at: Option<Position>) {
        let order = self.seen.len();
        let seen = self.seen.entry(spelled.clone()).or_insert(Seen {
            spelled,
            count: 0,
            first: at,
            order,
        });
        seen.count += 1;
    }

    fn mark_call_or_lambda(&mut self, expression: &Expr) {
        match expression {
            Expr::Lambda { body, .. } => self.mark_escaping(body),
            Expr::Call {
                arguments,
                named_arguments,
                ..
            }
            | Expr::MethodCall {
                arguments,
                named_arguments,
                ..
            } => {
                for arg in arguments {
                    self.mark_escaping(arg);
                }
                for named in named_arguments {
                    self.mark_escaping(&named.value);
                }
            }
            Expr::TypeConstructor { fields, .. } => {
                for field in fields {
                    self.mark_escaping(&field.value);
                }
            }
            _ => {}
        }
    }

    fn mark_escaping(&mut self, expression: &Expr) {
        if let Some(spelled) =
            spelling(expression).filter(|_| written_chars(expression) >= MIN_CHARS)
        {
            let _ = self.escaping.insert(spelled);
        }
        match expression {
            Expr::Block {
                value: Some(tail), ..
            } => self.mark_escaping(tail),
            Expr::Match { arms, .. } => {
                for arm in arms {
                    self.mark_escaping(&arm.body);
                }
            }
            Expr::List(items, _) => {
                for item in items {
                    self.mark_escaping(item);
                }
            }
            _ => {}
        }
    }
}

/// A literal as Default writes it: a string, a number, a bool, or a
/// non-empty list of those. Anything that computes is not a literal.
fn spelling(expression: &Expr) -> Option<String> {
    match expression {
        Expr::Str(text) => Some(format!("{text:?}")),
        Expr::List(items, _) if !items.is_empty() => {
            let items: Option<Vec<String>> = items.iter().map(scalar).collect();
            items.map(|items| format!("[{}]", items.join(", ")))
        }
        _ => None,
    }
}

/// The characters a reader sees: a string's text without its quotes, or
/// a list as written.
fn written_chars(expression: &Expr) -> usize {
    match expression {
        Expr::Str(text) => text.chars().count(),
        _ => spelling(expression).map_or(0, |spelled| spelled.chars().count()),
    }
}

fn scalar(expression: &Expr) -> Option<String> {
    match expression {
        Expr::Str(text) => Some(format!("{text:?}")),
        Expr::Integer(value) => Some(value.to_string()),
        Expr::Float(value) => Some(format!("{value:?}")),
        Expr::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn shortened(spelled: &str) -> String {
    if spelled.chars().count() <= SHOWN_CHARS {
        return spelled.to_owned();
    }
    let head: String = spelled.chars().take(SHOWN_CHARS).collect();
    format!("{head}…")
}
