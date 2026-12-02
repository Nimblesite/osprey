//! Lower list-backed Dart iteration to a fold with an early-return value.
use super::ast::{DartForIn, DartStmt};
use super::lower::Lowerer;
use super::lower_expr::unit_expr;
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Parameter, Pattern, Position, Stmt};

// Not legal Dart identifiers, so user locals cannot capture the generated slots.
const ACCUMULATOR: &str = "__dart#loop_accumulator";
const RETURNED: &str = "__dart#loop_returned";

impl Lowerer<'_> {
    pub(super) fn lower_for_in(
        &mut self,
        loop_stmt: &DartForIn,
        rest: &[DartStmt],
        prefix: &mut Vec<Stmt>,
    ) -> Expr {
        let DartForIn {
            variable,
            iterable,
            body,
            pos,
        } = loop_stmt;
        let iterable = self.lower_expr(iterable);
        let step = continue_without_return(
            Expr::Identifier(ACCUMULATOR.to_owned()),
            self.lower_loop_body(body, *pos),
        );
        let callback = Expr::Lambda {
            parameters: vec![
                Parameter {
                    name: ACCUMULATOR.to_owned(),
                    ty: None,
                    inline_constraint: false,
                },
                self.lower_param(variable),
            ],
            return_type: None,
            body: Box::new(step),
            position: Some(*pos),
        };
        let folded = Expr::Call {
            function: Box::new(Expr::Identifier("foldList".to_owned())),
            arguments: vec![iterable, nullable::null_expr(), callback],
            named_arguments: Vec::new(),
        };
        block(
            std::mem::take(prefix),
            crate::desugar::result_default(folded, self.lower_block(rest, *pos)),
            *pos,
        )
    }

    fn lower_loop_body(&mut self, statements: &[DartStmt], pos: Position) -> Expr {
        let mut prefix = Vec::new();
        for (index, stmt) in statements.iter().enumerate() {
            if let Some(value) =
                self.lower_loop_control(stmt, statements.get(index + 1..).unwrap_or(&[]), pos)
            {
                return block(prefix, value, pos);
            }
            if let Some(value) = self.lower_one_stmt(stmt, false, &[], &mut prefix) {
                return value;
            }
        }
        block(prefix, nullable::null_expr(), pos)
    }

    fn lower_loop_control(
        &mut self,
        stmt: &DartStmt,
        rest: &[DartStmt],
        pos: Position,
    ) -> Option<Expr> {
        let outcome = match stmt {
            DartStmt::Return(value, _) => {
                return Some(returned(
                    value
                        .as_ref()
                        .map_or_else(unit_expr, |expr| self.lower_returned(expr)),
                ))
            }
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                let condition = self.lower_expr(cond);
                let then = self.lower_loop_body(then_branch, pos);
                let otherwise = else_branch
                    .as_ref()
                    .map_or_else(nullable::null_expr, |branch| {
                        self.lower_loop_body(branch, pos)
                    });
                crate::desugar::bool_match(condition, then, otherwise)
            }
            DartStmt::Block(inner, _) => self.lower_loop_body(inner, pos),
            DartStmt::Assign { .. }
            | DartStmt::ForIn(_)
            | DartStmt::Switch { .. }
            | DartStmt::Loop(_)
            | DartStmt::Try(_)
            | DartStmt::Break(_)
            | DartStmt::Continue(_) => {
                return Some(self.unlowered(
                    "assignment, nested iteration, `try` or switch inside a `for`-`in` body",
                    pos,
                ));
            }
            _ => return None,
        };
        Some(continue_without_return(
            outcome,
            self.lower_loop_body(rest, pos),
        ))
    }
}

fn returned(value: Expr) -> Expr {
    Expr::TypeConstructor {
        name: "Success".to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: "value".to_owned(),
            value,
        }],
    }
}

fn continue_without_return(outcome: Expr, fallback: Expr) -> Expr {
    Expr::Match {
        value: Box::new(outcome),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec![RETURNED.to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: returned(Expr::Identifier(RETURNED.to_owned())),
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Error".to_owned(),
                    fields: Vec::new(),
                    sub_patterns: Vec::new(),
                },
                body: fallback,
            },
        ],
    }
}

fn block(statements: Vec<Stmt>, value: Expr, pos: Position) -> Expr {
    Expr::Block {
        statements,
        value: Some(Box::new(value)),
        position: Some(pos),
    }
}
