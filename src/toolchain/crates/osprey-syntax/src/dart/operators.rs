//! Dart operator declarations mapped to ordinary Osprey instance methods
//! named `operator X`, and the `<` family's dispatch to them.
use super::ast::{DartClass, DartExpr, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Expr;

pub(super) const INDEX_GET: &str = "__dart.indexGet";
pub(super) const INDEX_SET: &str = "__dart.indexSet";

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
        Some(match operator {
            "[]" => INDEX_GET.to_owned(),
            "[]=" => INDEX_SET.to_owned(),
            _ => format!("operator {operator}"),
        })
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_index_operator(
        &mut self,
        receiver: &DartExpr,
        index: &DartExpr,
        value: Option<&DartExpr>,
    ) -> Option<Expr> {
        let operator = if value.is_some() {
            INDEX_SET
        } else {
            INDEX_GET
        };
        let (method, takes) = self.index_operator(receiver, operator)?;
        let target = Box::new(self.lower_expr(receiver));
        let mut arguments = vec![self.lower_expr(index)];
        arguments.extend(value.map(|value| self.lower_typed_value(value, takes.as_ref())));
        Some(Expr::MethodCall {
            target,
            method,
            arguments,
            named_arguments: Vec::new(),
        })
    }

    /// The method `receiver[…]` calls, and what it takes last, when its class
    /// says so without a type parameter.
    fn index_operator(
        &self,
        receiver: &DartExpr,
        method: &str,
    ) -> Option<(String, Option<DartType>)> {
        let project = self.project?;
        let declared = self.expression_type_hint(receiver);
        let class = match &declared {
            Some(DartType::Named { name, .. }) => Some(name.as_str()),
            None if matches!(receiver, DartExpr::Field { .. }) => receiver_class(project, receiver),
            Some(_) | None => None,
        }?;
        let taking = |(owner, _): (&'_ DartClass, DartType)| {
            let mut methods = owner.methods.iter();
            let found = methods.find(|found| !found.is_static && found.name == method)?;
            let takes = found.params.last().and_then(|param| param.ty.clone());
            Some((
                owner.name.clone(),
                takes.filter(|_| owner.type_params.is_empty()),
            ))
        };
        let mut owners = project.instantiated_ancestors(class).into_iter().rev();
        let (owner, takes) = owners.find_map(taking)?;
        let own = project.vtable_bases.contains_key(class);
        let name = if own || project.vtable_root_of(class).is_some() {
            method.to_owned()
        } else {
            scoped_index_operator(&owner, method)?
        };
        Some((name, takes))
    }

    pub(super) fn lower_ordering_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
    ) -> Option<Expr> {
        let method = ordering_method(operator)?;
        let project = self.project?;
        let hint_name =
            self.expression_type_hint(left)
                .and_then(|ty| match DartType::non_nullable(&ty) {
                    DartType::Named { name, .. } => Some(name.clone()),
                    _ => None,
                });
        let owner_name = hint_name
            .as_deref()
            .or_else(|| receiver_class(project, left))?;
        let (_, class) = project.classes.get(owner_name)?;
        if !class
            .methods
            .iter()
            .any(|method_decl| method_decl.name == method)
        {
            return None;
        }
        let method = self.receiver_member(left, method);
        Some(Expr::MethodCall {
            target: Box::new(self.lower_expr(left)),
            method,
            arguments: vec![self.lower_expr(right)],
            named_arguments: Vec::new(),
        })
    }
}

pub(super) fn scoped_index_operator(class: &str, method: &str) -> Option<String> {
    matches!(method, INDEX_GET | INDEX_SET).then(|| format!("{class}_{method}"))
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
