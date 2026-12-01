//! Dart operator declarations mapped to ordinary Osprey instance methods
//! named `operator X`, and the `<` family's dispatch to them.
use super::ast::{DartExpr, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Expr;

/// The overridable operators as the token after `operator` and the name of
/// the method they become.
const OPERATORS: &[(TokenKind, &str)] = &[
    (TokenKind::Plus, "+"),
    (TokenKind::Minus, "-"),
    (TokenKind::Star, "*"),
    (TokenKind::Slash, "/"),
    (TokenKind::TildeSlash, "~/"),
    (TokenKind::Percent, "%"),
    (TokenKind::Lt, "<"),
    (TokenKind::LtEq, "<="),
    (TokenKind::Gt, ">"),
    (TokenKind::GtEq, ">="),
    (TokenKind::EqEq, "=="),
    (TokenKind::Amp, "&"),
    (TokenKind::Pipe, "|"),
    (TokenKind::Caret, "^"),
    (TokenKind::Tilde, "~"),
];

/// The method a comparison becomes when its receiver's class declares it.
fn ordering_method(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "<" => "operator <",
        "<=" => "operator <=",
        ">" => "operator >",
        ">=" => "operator >=",
        _ => return None,
    })
}

impl Parser {
    /// `operator X(…)`: the method name of an operator declaration, or `None`
    /// when no operator follows `operator`. Unary minus is `operator unary-`
    /// and index access `operator []` / `operator []=`.
    pub(super) fn parse_operator_name(&mut self) -> Option<String> {
        if !self.at_word("operator") {
            return None;
        }
        let (width, operator) = match self.peek_at(1)? {
            TokenKind::Minus if self.peek_at(2) == Some(&TokenKind::LParen) => (2, "unary-"),
            TokenKind::LBracket if self.peek_at(2) == Some(&TokenKind::RBracket) => {
                if self.peek_at(3) == Some(&TokenKind::Eq) {
                    (4, "[]=")
                } else {
                    (3, "[]")
                }
            }
            token => (2, OPERATORS.iter().find(|(k, _)| k == token)?.1),
        };
        self.idx += width;
        Some(format!("operator {operator}"))
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_ordering_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
    ) -> Option<Expr> {
        let method = ordering_method(operator)?;
        let project = self.project?;
        let (_, class) = project.classes.get(receiver_class(project, left)?)?;
        if !class
            .methods
            .iter()
            .any(|method_decl| method_decl.name == method)
        {
            return None;
        }
        Some(Expr::MethodCall {
            target: Box::new(self.lower_expr(left)),
            method: method.to_owned(),
            arguments: vec![self.lower_expr(right)],
            named_arguments: Vec::new(),
        })
    }
}

fn receiver_class<'a>(project: &'a ProjectIndex, expr: &'a DartExpr) -> Option<&'a str> {
    match expr {
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Ident(name) if project.classes.contains_key(name) => Some(name),
            _ => None,
        },
        DartExpr::Field { target, field } => {
            let DartExpr::Ident(owner) = target.as_ref() else {
                return None;
            };
            let (_, class) = project.classes.get(owner)?;
            let declared = class
                .fields
                .iter()
                .find(|f| f.is_static && f.name == *field)?
                .ty
                .as_ref()?;
            let DartType::Named { name, .. } = declared else {
                return None;
            };
            Some(name)
        }
        _ => None,
    }
}
