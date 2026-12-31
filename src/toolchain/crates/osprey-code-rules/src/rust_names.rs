//! [CI-CODE-RULES] The names in a piece of Rust, each function as it is called: `check`, `module::check`, `.method`.

use crate::flow::Names;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;

/// Modules of the standard library whose functions are called through them: `fs::write` is no `write` of ours.
const STANDARD: [&str; 8] = [
    "std", "core", "alloc", "fs", "env", "thread", "process", "mem",
];

/// The name a method is known by among the functions that ask: `worker.run()` is no call of a function `run`.
pub(super) fn method_name(name: &str) -> String {
    format!(".{name}")
}

/// The name a macro is known by among the functions that ask.
pub(super) fn macro_name(name: &str) -> String {
    format!("{name}!")
}

/// The parts of a path.
pub(super) fn parts(path: &syn::Path) -> Vec<String> {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

/// `run` for `run` and `module::run`, and `.run` for `Worker::run`.
pub(super) fn called(path: &[String]) -> Option<String> {
    let mut names = path.iter().rev();
    let name = names.next()?;
    let of_type = names
        .next()
        .is_some_and(|of| of.starts_with(char::is_uppercase));
    Some(if of_type {
        method_name(name)
    } else {
        name.clone()
    })
}

/// The function of ours that `path` hands on, with its module when it is called through one.
pub(super) fn handed(path: &[String]) -> Option<String> {
    match path {
        [first, _, ..] if STANDARD.contains(&first.as_str()) => None,
        [.., module, name] if !module.starts_with(char::is_uppercase) => {
            Some(format!("{module}::{name}"))
        }
        _ => called(path),
    }
}

/// Every name in `code`: of values, functions and macros, but no field and no method.
pub(super) fn of(code: &impl ToTokens) -> Names {
    let mut found = Found::default();
    found.read(code.to_token_stream());
    found.names
}

#[derive(Default)]
struct Found {
    names: Names,
    /// The path that the tokens before spell so far, and the mark behind it.
    path: Vec<String>,
    mark: String,
}

impl Found {
    fn read(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Ident(name) => self.ident(name.to_string()),
                TokenTree::Punct(sign) if matches!(sign.as_char(), ':' | '.') => {
                    self.mark.push(sign.as_char());
                }
                other => self.apart(other),
            }
        }
        self.end();
    }

    /// Reads what no path goes on with.
    fn apart(&mut self, token: TokenTree) {
        self.end();
        match token {
            TokenTree::Group(inner) => self.read(inner.stream()),
            TokenTree::Literal(text) => self.names.extend(shown(&text.to_string())),
            _ => {}
        }
    }

    fn ident(&mut self, name: String) {
        match self.mark.as_str() {
            "." => self.end(),
            "::" => {
                self.mark.clear();
                self.path.push(name);
            }
            _ => {
                self.end();
                self.path = vec![name];
            }
        }
    }

    fn end(&mut self) {
        self.names.extend(handed(&self.path));
        self.path.clear();
        self.mark.clear();
    }
}

/// The names that a format text shows: `{name}` and `{name:?}`.
fn shown(text: &str) -> impl Iterator<Item = String> + '_ {
    let holes = text.split('{').skip(1);
    let names = holes.filter_map(|hole| hole.split(['}', ':']).next());
    names.filter(|name| !name.is_empty()).map(str::to_owned)
}
