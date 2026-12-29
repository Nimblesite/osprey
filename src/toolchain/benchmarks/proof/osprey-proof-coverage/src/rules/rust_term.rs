//! [CI-CODE-RULES] Rust conditions as [`Term`]s, with names replaced by what they were bound to.

use super::term::Term;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::HashMap;
use syn::{BinOp, Expr, Lit, Pat, UnOp};

/// The immutable names of a test and what they stand for. A value that a call worked out holds only until
/// something else happens: `let before = read(); act(); assert_eq!(before, read())` compares two different answers.
#[derive(Debug, Default)]
pub(super) struct Lets {
    known: HashMap<String, (Term, bool)>,
}

impl Lets {
    /// Something happened that may change what a call answers.
    pub(super) fn act(&mut self) {
        self.known.retain(|_, (_, called)| !*called);
    }

    /// `let name = value;`
    pub(super) fn bind(&mut self, pattern: &Pat, value: &Expr) {
        let term = self.term(value);
        let called = calls(value);
        if called && !self.known.values().any(|(other, _)| *other == term) {
            self.act();
        }
        if let Some(name) = plain_name(pattern) {
            drop(self.known.insert(name, (term, called)));
        }
    }

    /// The expression as a term.
    pub(super) fn term(&self, expr: &Expr) -> Term {
        match expr {
            Expr::Paren(e) => self.term(&e.expr),
            Expr::Group(e) => self.term(&e.expr),
            Expr::Reference(e) => self.term(&e.expr),
            Expr::Lit(e) => literal(&e.lit),
            Expr::Unary(e) => self.unary(e),
            Expr::Binary(e) => self.binary(e),
            Expr::Path(e) => self.name(e),
            other => self.text(other.to_token_stream()),
        }
    }

    fn unary(&self, e: &syn::ExprUnary) -> Term {
        match e.op {
            UnOp::Not(_) => Term::Not(Box::new(self.term(&e.expr))),
            UnOp::Neg(_) if matches!(*e.expr, Expr::Lit(_)) => {
                Term::Literal(e.to_token_stream().to_string())
            }
            _ => self.text(e.to_token_stream()),
        }
    }

    fn binary(&self, e: &syn::ExprBinary) -> Term {
        let op = match e.op {
            BinOp::Eq(_) => "==",
            BinOp::Ne(_) => "!=",
            BinOp::Lt(_) => "<",
            BinOp::Gt(_) => ">",
            BinOp::Le(_) => "<=",
            BinOp::Ge(_) => ">=",
            BinOp::And(_) => "&&",
            BinOp::Or(_) => "||",
            _ => "",
        };
        Term::between(op, self.term(&e.left), self.term(&e.right))
            .unwrap_or_else(|| self.text(e.to_token_stream()))
    }

    fn name(&self, e: &syn::ExprPath) -> Term {
        e.path
            .get_ident()
            .and_then(|name| self.known.get(&name.to_string()))
            .map_or_else(|| self.text(e.to_token_stream()), |(term, _)| term.clone())
    }

    fn text(&self, tokens: TokenStream) -> Term {
        let mut out = String::new();
        self.write(tokens, &mut out);
        Term::Text(out)
    }

    fn write(&self, tokens: TokenStream, out: &mut String) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => {
                    out.push('(');
                    self.write(group.stream(), out);
                    out.push(')');
                }
                TokenTree::Ident(name) => match self.known.get(&name.to_string()) {
                    Some((term, _)) => out.extend([format!("{term:?}")]),
                    None => out.push_str(&name.to_string()),
                },
                other => out.push_str(&other.to_string()),
            }
            out.push(' ');
        }
    }
}

fn literal(lit: &Lit) -> Term {
    match lit {
        Lit::Bool(value) => Term::Bool(value.value),
        other => Term::Literal(other.to_token_stream().to_string()),
    }
}

fn plain_name(pattern: &Pat) -> Option<String> {
    match pattern {
        Pat::Ident(name) if name.mutability.is_none() => Some(name.ident.to_string()),
        Pat::Type(typed) => plain_name(&typed.pat),
        _ => None,
    }
}

/// Whether the value holds a call or a macro, whose answer may change.
fn calls(value: &Expr) -> bool {
    #[derive(Default)]
    struct Calls(bool);
    impl<'ast> syn::visit::Visit<'ast> for Calls {
        fn visit_expr_call(&mut self, _: &'ast syn::ExprCall) {
            self.0 = true;
        }
        fn visit_expr_method_call(&mut self, _: &'ast syn::ExprMethodCall) {
            self.0 = true;
        }
        fn visit_macro(&mut self, _: &'ast syn::Macro) {
            self.0 = true;
        }
    }
    let mut found = Calls::default();
    syn::visit::Visit::visit_expr(&mut found, value);
    found.0
}
