//! [CI-CODE-RULES] Rust conditions as [`Term`]s, with names replaced by what they were bound to.

use crate::term::Term;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::HashMap;
use syn::parse::{ParseStream, Parser};
use syn::{BinOp, Expr, Lit, Pat, Token, UnOp};

/// Names of the standard library that say nothing about our code.
const STANDARD: [&str; 38] = [
    "String",
    "Vec",
    "Some",
    "None",
    "Ok",
    "Err",
    "Box",
    "HashMap",
    "BTreeMap",
    "HashSet",
    "BTreeSet",
    "Option",
    "Result",
    "std",
    "core",
    "alloc",
    "string",
    "new",
    "from",
    "default",
    "len",
    "is_empty",
    "to_string",
    "to_owned",
    "clone",
    "into",
    "str",
    "u8",
    "u32",
    "u64",
    "usize",
    "i32",
    "i64",
    "f64",
    "bool",
    "true",
    "false",
    "char",
];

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

    /// The value was worked out: a call that nobody made before may change what the others answer.
    pub(super) fn ran(&mut self, value: &Expr) -> bool {
        let term = self.term(value);
        let called = calls(value);
        if called && !self.known.values().any(|(other, _)| *other == term) {
            self.act();
        }
        called
    }

    /// `let name = value;`
    pub(super) fn bind(&mut self, pattern: &Pat, value: &Expr) {
        let term = self.term(value);
        let called = self.ran(value);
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
            Expr::MethodCall(e) if e.args.is_empty() => self.method(e),
            Expr::Macro(e) if e.mac.path.is_ident("matches") && takes_all(&e.mac.tokens) => {
                Term::Bool(true)
            }
            other => self.text(other.to_token_stream()),
        }
    }

    /// `is_err()` is `!is_ok()`, a copy is what it was copied from, and a length has no value below zero.
    fn method(&self, e: &syn::ExprMethodCall) -> Term {
        let receiver = || self.text(e.receiver.to_token_stream());
        let asks = |name: &str| Term::Text(format!("{:?} {name}", receiver()));
        match e.method.to_string().as_str() {
            "is_err" => asks("is_ok").negated(),
            "is_none" => asks("is_some").negated(),
            name @ ("is_ok" | "is_some") => asks(name),
            "clone" | "to_owned" | "as_ref" | "borrow" => self.term(&e.receiver),
            "abs" => self
                .term(&e.receiver)
                .size()
                .unwrap_or_else(|| self.text(e.to_token_stream())),
            "len" | "count" => match receiver() {
                Term::Text(text) => Term::Size(text),
                closed => closed,
            },
            _ => self.text(e.to_token_stream()),
        }
    }

    fn unary(&self, e: &syn::ExprUnary) -> Term {
        match e.op {
            UnOp::Not(_) => self.term(&e.expr).negated(),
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
            BinOp::Sub(_) => "-",
            BinOp::Mul(_) => "*",
            BinOp::Div(_) => "/",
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

    pub(super) fn text(&self, tokens: TokenStream) -> Term {
        let mut out = String::new();
        if self.write(tokens, &mut out) {
            Term::Closed(out)
        } else {
            Term::Text(out)
        }
    }

    /// Writes the tokens out. The answer is whether they name nothing but the standard library.
    fn write(&self, tokens: TokenStream, out: &mut String) -> bool {
        let mut closed = true;
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Group(group) => {
                    out.push('(');
                    closed &= self.write(group.stream(), out);
                    out.push(')');
                }
                TokenTree::Ident(name) => {
                    closed &= writes(&name, tokens.peek()) | self.write_name(&name, out);
                }
                other => out.push_str(&other.to_string()),
            }
            out.push(' ');
        }
        closed
    }

    fn write_name(&self, name: &proc_macro2::Ident, out: &mut String) -> bool {
        let name = name.to_string();
        if let Some((term, _)) = self.known.get(&name) {
            out.push_str(&term.shown());
            term.is_closed()
        } else {
            out.push_str(&name);
            STANDARD.contains(&&*name)
        }
    }
}

/// `format!` or `vec!`, which only put together what they are given.
fn writes(name: &proc_macro2::Ident, next: Option<&TokenTree>) -> bool {
    let called = matches!(next, Some(TokenTree::Punct(mark)) if mark.as_char() == '!');
    called && ["format", "vec"].iter().any(|own| name == own)
}

/// `value, Ok(_) | Err(_)`: patterns that leave no value out.
fn takes_all(tokens: &TokenStream) -> bool {
    let read = |input: ParseStream<'_>| {
        let _value: Expr = input.parse()?;
        let _: Token![,] = input.parse()?;
        let pattern = Pat::parse_multi_with_leading_vert(input)?;
        let guarded = input.peek(Token![if]);
        let _rest: TokenStream = input.parse()?;
        Ok(!guarded && is_total(&pattern))
    };
    read.parse2(tokens.clone()).unwrap_or(false)
}

fn is_total(pattern: &Pat) -> bool {
    match pattern {
        Pat::Wild(_) => true,
        Pat::Ident(name) => name.subpat.is_none() && name.ident != "None",
        Pat::Or(all) => {
            let has = |name: &str| all.cases.iter().any(|case| is_all_of(case, name));
            all.cases.iter().any(is_total)
                || (has("Ok") && has("Err"))
                || (has("Some") && has("None"))
        }
        _ => false,
    }
}

/// `name(_)`, or `name` alone.
fn is_all_of(pattern: &Pat, name: &str) -> bool {
    match pattern {
        Pat::TupleStruct(whole) => whole.path.is_ident(name) && whole.elems.iter().all(is_total),
        Pat::Ident(own) => own.ident == name,
        _ => false,
    }
}

fn literal(lit: &Lit) -> Term {
    match lit {
        Lit::Bool(value) => Term::Bool(value.value),
        other => Term::Literal(other.to_token_stream().to_string()),
    }
}

pub(super) fn plain_name(pattern: &Pat) -> Option<String> {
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
