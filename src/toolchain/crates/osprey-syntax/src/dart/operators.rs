//! Dart operator declarations mapped to ordinary Osprey instance methods.
use super::ast::{DartExpr, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Expr;

fn method_name(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "<" => "operator <",
        "<=" => "operator <=",
        ">" => "operator >",
        ">=" => "operator >=",
        _ => return None,
    })
}

impl Parser {
    pub(super) fn parse_ordering_operator(&mut self) -> Option<String> {
        if !self.at_word("operator") {
            return None;
        }
        let operator = match self.peek_at(1)? {
            TokenKind::Lt => "<",
            TokenKind::LtEq => "<=",
            TokenKind::Gt => ">",
            TokenKind::GtEq => ">=",
            _ => return None,
        };
        self.bump();
        self.bump();
        method_name(operator).map(str::to_owned)
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_ordering_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
    ) -> Option<Expr> {
        let method = method_name(operator)?;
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
