//! [CI-CODE-RULES] What a macro of the tests asks: its body is read as a function's of what the call hands over. Only
//! one arm can be read so, and nothing that may be there or not may ask or leave. The text of any other macro that asks
//! stays as it is.

use crate::Written;
use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use syn::punctuated::Punctuated;
use syn::{ItemFn, Token};

/// What ends the function that the macro stands in, and the test with it.
const LEAVES: [&str; 3] = ["return", "break", "continue"];

/// The end of each parameter's name, which no body may use itself.
const OWN: &str = "_of_the_call";

/// The function that `name!` works as, or none where nobody can tell from its text.
pub(super) fn function(name: &str, rules: &TokenStream) -> Option<ItemFn> {
    let (matcher, body) = only_arm(rules)?;
    let is_bad = |word: &str| LEAVES.contains(&word) || word.ends_with(OWN);
    if holds(&body, &is_bad) {
        return None;
    }
    let mut given = Vec::new();
    params(matcher, &mut given);
    let body = filled(body, &given)?;
    let own = given.iter().map(|name| parameter(name));
    let name = Ident::new(name, proc_macro2::Span::call_site());
    syn::parse2(quote::quote!(fn #name(#(#own: _),*) { #body })).ok()
}

/// How a macro of these `rules` is written, and what it is there for.
pub(super) fn written(rules: &TokenStream, is_read: bool) -> Written {
    let mut hasher = DefaultHasher::new();
    rules.to_string().hash(&mut hasher);
    Written {
        text: hasher.finish(),
        is_read,
        asks: may_fail(rules),
        tests: holds(rules, &|word| word == "test"),
    }
}

/// Whether a macro of these `rules` holds an assertion or a panic.
pub(super) fn may_fail(rules: &TokenStream) -> bool {
    holds(rules, &|word| word == "panic" || word.starts_with("assert"))
}

/// The pieces of what a macro is given that `;` parts, each with its hash and its first name.
pub(super) fn rows(tokens: &TokenStream) -> Vec<(u64, String)> {
    let all = Punctuated::<Row, Token![;]>::parse_terminated;
    let rows = syn::parse::Parser::parse2(all, tokens.clone()).unwrap_or_default();
    let full = rows.iter().filter(|row| !row.0.is_empty());
    full.map(Row::known).collect()
}

struct Row(TokenStream);

impl Row {
    fn known(&self) -> (u64, String) {
        let mut hasher = DefaultHasher::new();
        self.0.to_string().hash(&mut hasher);
        let mut names = self.0.clone().into_iter().filter_map(|token| match token {
            TokenTree::Ident(name) => Some(name.to_string()),
            _ => None,
        });
        (hasher.finish(), names.next().unwrap_or_default())
    }
}

impl syn::parse::Parse for Row {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let mut own = Vec::new();
        while !input.is_empty() && !input.peek(Token![;]) {
            own.push(input.parse::<TokenTree>()?);
        }
        Ok(Self(own.into_iter().collect()))
    }
}

/// The matcher and the body of the only arm.
fn only_arm(rules: &TokenStream) -> Option<(TokenStream, TokenStream)> {
    let tokens: Vec<TokenTree> = rules.clone().into_iter().collect();
    let [TokenTree::Group(matcher), TokenTree::Punct(_), TokenTree::Punct(_), TokenTree::Group(body), rest @ ..] =
        tokens.as_slice()
    else {
        return None;
    };
    let ends =
        matches!(rest, []) || matches!(rest, [TokenTree::Punct(sign)] if sign.as_char() == ';');
    ends.then(|| (matcher.stream(), body.stream()))
}

/// The names that a matcher binds, in their order.
fn params(matcher: TokenStream, found: &mut Vec<String>) {
    let tokens: Vec<TokenTree> = matcher.into_iter().collect();
    for at in tokens.windows(3) {
        if let [TokenTree::Punct(mark), TokenTree::Ident(name), TokenTree::Punct(colon)] = at
            && (mark.as_char(), colon.as_char()) == ('$', ':')
        {
            found.push(name.to_string());
        }
    }
    for token in tokens {
        if let TokenTree::Group(inner) = token {
            params(inner.stream(), found);
        }
    }
}

/// The parameter that stands for `$name`. The body of a macro can't mean it by a name of its own.
fn parameter(name: &str) -> Ident {
    Ident::new(&format!("{name}{OWN}"), proc_macro2::Span::call_site())
}

/// `body` with a parameter for each `$name`, and what may stand there several times once; none where that would hide
/// how often something is asked.
fn filled(body: TokenStream, given: &[String]) -> Option<TokenStream> {
    let mut full = Vec::new();
    let mut tokens = body.into_iter();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Punct(mark) if mark.as_char() == '$' => {
                full.extend(marked(&mut tokens, given)?);
            }
            TokenTree::Group(inner) => {
                let own = filled(inner.stream(), given)?;
                full.push(proc_macro2::Group::new(inner.delimiter(), own).into());
            }
            other => full.push(other),
        }
    }
    Some(full.into_iter().collect())
}

/// What stands for the tokens after a `$`.
fn marked(tokens: &mut impl Iterator<Item = TokenTree>, given: &[String]) -> Option<TokenStream> {
    match tokens.next()? {
        TokenTree::Ident(name) if name == "crate" => Some(name.into_token_stream()),
        TokenTree::Ident(name) if given.iter().any(|one| name == one) => {
            Some(parameter(&name.to_string()).into_token_stream())
        }
        TokenTree::Group(often) => {
            let own = once(often.stream(), given)?;
            let mark = tokens.next()?;
            if !is_count(&mark) {
                let _count = tokens.next().filter(is_count)?;
            }
            Some(own)
        }
        _ => None,
    }
}

/// What `$(…)*` holds, where it is only a value or more of what stands before.
fn once(inner: TokenStream, given: &[String]) -> Option<TokenStream> {
    let is_step = |token: &TokenTree| match token {
        TokenTree::Punct(sign) => matches!(sign.as_char(), ';' | '!'),
        TokenTree::Group(own) => own.delimiter() == Delimiter::Brace,
        _ => false,
    };
    let steps = inner.clone().into_iter().any(|token| is_step(&token));
    if steps || may_fail(&inner) {
        None
    } else {
        filled(inner, given)
    }
}

fn is_count(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Punct(sign) if matches!(sign.as_char(), '*' | '+' | '?'))
}

/// Whether some name in `tokens` is one that `is` asks for.
fn holds(tokens: &TokenStream, is: &dyn Fn(&str) -> bool) -> bool {
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Ident(name) => is(&name.to_string()),
        TokenTree::Group(inner) => holds(&inner.stream(), is),
        _ => false,
    })
}
