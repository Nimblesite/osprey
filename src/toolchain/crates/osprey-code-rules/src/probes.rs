//! [NO-NAME-SEARCH-OVERFIT] Code that searches source text for a piece of code: `text.contains("call(")`. A syntax
//! tree answers that question, and a comment or a string can't fool it.

use crate::c_source;
use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::visit::{self, Visit};
use syn::{punctuated::Punctuated, Expr, Lit, Token};

/// The methods that search a text or split it, in Rust, JavaScript and Osprey.
pub(super) const SEARCHES: [&str; 28] = [
    "contains",
    "starts_with",
    "ends_with",
    "find",
    "rfind",
    "split",
    "rsplit",
    "split_once",
    "rsplit_once",
    "splitn",
    "strip_prefix",
    "strip_suffix",
    "matches",
    "match_indices",
    "trim_start_matches",
    "trim_end_matches",
    "replace",
    "replacen",
    "includes",
    "startsWith",
    "endsWith",
    "indexOf",
    "lastIndexOf",
    "match",
    "matchAll",
    "test",
    "search",
    "memmem",
];

const C_SEARCHES: [&str; 6] = [
    "strstr",
    "strcmp",
    "strncmp",
    "strcasecmp",
    "memmem",
    "memcmp",
];

/// Whether `text` is a piece of code: a call, a macro, an attribute, a match arm, a keyword with what follows, or a
/// name in snake case. A lexer answers that, after the brackets it leaves open are closed.
pub(super) fn is_code(text: &str) -> bool {
    let text = text.replace('\\', "");
    let closed = ["", ")", "]", "}"]
        .iter()
        .find_map(|end| format!("{text}{end}").parse().ok());
    let Some(tokens) = closed.map(|stream: TokenStream| stream.into_iter().collect::<Vec<_>>())
    else {
        return false;
    };
    match tokens.as_slice() {
        [TokenTree::Ident(name)] => is_snake(name) || (is_keyword(name) && text.ends_with(' ')),
        [TokenTree::Ident(first), ..] if is_keyword(first) => true,
        all => all.windows(2).any(is_syntax),
    }
}

/// `name(…)`, `name!`, `#[…]` and `=>`.
fn is_syntax(pair: &[TokenTree]) -> bool {
    match pair {
        [TokenTree::Ident(_), TokenTree::Group(group)] => {
            group.delimiter() == Delimiter::Parenthesis
        }
        [TokenTree::Ident(_), TokenTree::Punct(mark)] => mark.as_char() == '!',
        [TokenTree::Punct(mark), TokenTree::Group(group)] => {
            mark.as_char() == '#' && group.delimiter() == Delimiter::Bracket
        }
        [TokenTree::Punct(a), TokenTree::Punct(b)] => (a.as_char(), b.as_char()) == ('=', '>'),
        _ => false,
    }
}

fn is_snake(name: &Ident) -> bool {
    let name = name.to_string();
    let words = name.split('_').filter(|word| !word.is_empty());
    words.count() > 1 && !name.chars().any(|c| c.is_ascii_uppercase())
}

/// A keyword of Rust, which no name can be, or of a language that Osprey reads or writes.
fn is_keyword(name: &Ident) -> bool {
    syn::parse_str::<Ident>(&name.to_string()).is_err()
        || ["def", "class", "import", "effect", "define", "declare"]
            .iter()
            .any(|word| name == word)
}

/// Calls `note` on every top-level `const` and `static` in `file`.
pub(super) fn visit_const_items(file: &syn::File, note: impl FnMut(&Ident, &Expr)) {
    struct Collector<F>(F);
    impl<'ast, F: FnMut(&Ident, &Expr)> Visit<'ast> for Collector<F> {
        fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
            (self.0)(&item.ident, &item.expr);
        }
        fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
            (self.0)(&item.ident, &item.expr);
        }
    }
    Collector(note).visit_file(file);
}

/// The pieces of code that each constant of a file holds.
pub(super) type Constants = BTreeMap<String, u64>;

pub(super) fn constants(file: &syn::File) -> Constants {
    let mut held = Constants::new();
    visit_const_items(file, |ident, expr| {
        let _old = held.insert(ident.to_string(), literals(expr));
    });
    held
}

/// How many literals in `value` are pieces of code.
fn literals(value: &Expr) -> u64 {
    let mut found = Pieces(0);
    found.visit_expr(value);
    found.0
}

struct Pieces(u64);

impl<'ast> Visit<'ast> for Pieces {
    fn visit_lit(&mut self, lit: &'ast Lit) {
        self.0 = self.0.saturating_add(piece(lit));
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.0 = self
            .0
            .saturating_add(u64::from(joined(mac).is_some_and(|text| is_code(&text))));
    }
}

/// The text that `concat!` or `format!` puts together, with `x` for what only the run knows.
fn joined(mac: &syn::Macro) -> Option<String> {
    let args = arguments(mac);
    let mut texts = args.iter().map(|arg| match arg {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(text) => text.value(),
            other => other.to_token_stream().to_string(),
        },
        _ => "x".to_owned(),
    });
    if mac.path.is_ident("concat") {
        return Some(texts.collect());
    }
    let form = texts.next().filter(|_| mac.path.is_ident("format"))?;
    Some(filled(&form, texts))
}

fn arguments(mac: &syn::Macro) -> Punctuated<Expr, Token![,]> {
    mac.parse_body_with(Punctuated::parse_terminated)
        .unwrap_or_default()
}

/// The format `form` with `texts` in its braces.
fn filled(form: &str, mut texts: impl Iterator<Item = String>) -> String {
    let mut parts = form.split('{');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |text, part| {
        let rest = part.split_once('}').map_or(part, |(_, rest)| rest);
        text + &texts.next().unwrap_or_else(|| "x".to_owned()) + rest
    })
}

/// The value and the patterns of `matches!`.
fn matched(mac: &syn::Macro) -> Option<(Expr, syn::Pat)> {
    let read = |input: syn::parse::ParseStream<'_>| {
        let value = input.parse()?;
        let _: Token![,] = input.parse()?;
        let pattern = syn::Pat::parse_multi_with_leading_vert(input)?;
        let _rest: TokenStream = input.parse()?;
        Ok((value, pattern))
    };
    mac.parse_body_with(read).ok()
}

/// `NAME`, `&NAME` or `module::NAME`.
fn constant(arg: &Expr) -> Option<String> {
    match arg {
        Expr::Reference(inner) => constant(&inner.expr),
        Expr::Path(path) => {
            let name = path.path.segments.last()?.ident.to_string();
            (!name.chars().any(|c| c.is_ascii_lowercase())).then_some(name)
        }
        _ => None,
    }
}

fn piece(lit: &Lit) -> u64 {
    match lit {
        Lit::Str(text) => u64::from(is_code(&text.value())),
        Lit::ByteStr(text) => u64::from(is_code(&String::from_utf8_lossy(&text.value()))),
        _ => 0,
    }
}

/// A name compared as a whole is no search; a call or a keyword with what follows is.
fn compared(lit: &Lit) -> u64 {
    match lit {
        Lit::Str(text) if syn::parse_str::<Ident>(&text.value()).is_ok() => 0,
        other => piece(other),
    }
}

struct Compared(u64);

impl<'ast> Visit<'ast> for Compared {
    fn visit_lit(&mut self, lit: &'ast Lit) {
        self.0 = self.0.saturating_add(compared(lit));
    }
}

/// How often `body` searches a text for code.
pub(super) fn in_rust(body: &syn::Block, constants: &Constants) -> Found {
    let mut search = Search {
        constants,
        elsewhere: Vec::new(),
        asked: 0,
        by_name: false,
        held: 0,
    };
    search.visit_block(body);
    let held = if search.by_name { search.held } else { 0 };
    Found {
        asked: search.asked.saturating_add(held),
        elsewhere: search.elsewhere,
    }
}

/// The searches of a function.
pub(super) struct Found {
    /// How many pieces of code it searches for.
    pub asked: u64,
    /// The constants of other files that it searches for.
    pub elsewhere: Vec<String>,
}

/// `asked` counts the pieces in the searches themselves; `held` the ones in the lists and names of the function,
/// which count once some search takes a name instead of a literal.
struct Search<'c> {
    constants: &'c Constants,
    elsewhere: Vec<String>,
    asked: u64,
    by_name: bool,
    held: u64,
}

impl Search<'_> {
    fn pattern(&mut self, pattern: &syn::Pat) {
        let mut found = Compared(0);
        found.visit_pat(pattern);
        self.asked = self.asked.saturating_add(found.0);
    }

    /// An expression inside a macro.
    fn nested(&mut self, value: &Expr) {
        self.visit_expr(value);
    }

    fn argument(&mut self, arg: &Expr) {
        let pieces = literals(arg);
        self.asked = self.asked.saturating_add(pieces);
        self.by_name |= pieces == 0 && !matches!(arg, Expr::Lit(_));
        self.elsewhere
            .extend(constant(arg).filter(|name| !self.constants.contains_key(name)));
    }

    /// `NAMES.contains(&name)` compares whole names, and `[…].contains(&name)` does.
    fn is_membership(&self, call: &syn::ExprMethodCall) -> bool {
        let listed = match &*call.receiver {
            Expr::Array(_) => true,
            Expr::Path(path) => path
                .path
                .get_ident()
                .is_some_and(|name| self.constants.contains_key(&name.to_string())),
            _ => false,
        };
        listed && call.method == "contains"
    }
}

impl<'ast> Visit<'ast> for Search<'_> {
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if self.is_membership(call) {
            return;
        }
        if SEARCHES.iter().any(|name| call.method == name) {
            call.args.iter().for_each(|arg| self.argument(arg));
            self.visit_expr(&call.receiver);
        } else {
            visit::visit_expr_method_call(self, call);
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        let regex = matches!(&*call.func, Expr::Path(path) if path.path.segments.iter().any(|s| s.ident == "Regex"));
        if regex {
            call.args.iter().for_each(|arg| self.argument(arg));
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_binary(&mut self, e: &'ast syn::ExprBinary) {
        if matches!(e.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) {
            for side in [&e.left, &e.right] {
                if let Expr::Lit(lit) = &**side {
                    self.asked = self.asked.saturating_add(compared(&lit.lit));
                }
            }
        }
        visit::visit_expr_binary(self, e);
    }

    /// `match text { "call()" => … }` compares as `==` does.
    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        self.pattern(&arm.pat);
        visit::visit_arm(self, arm);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if let Some((value, pattern)) = matched(mac).filter(|_| mac.path.is_ident("matches")) {
            self.pattern(&pattern);
            self.nested(&value);
        }
        arguments(mac).iter().for_each(|arg| self.nested(arg));
    }

    fn visit_expr_array(&mut self, e: &'ast syn::ExprArray) {
        let pieces: u64 = e.elems.iter().map(literals).sum();
        self.held = self.held.saturating_add(pieces);
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        if let Some(init) = &local.init
            && let Expr::Lit(lit) = &*init.expr
        {
            self.held = self.held.saturating_add(piece(&lit.lit));
        }
        visit::visit_local(self, local);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let count = path
            .segments
            .last()
            .and_then(|name| self.constants.get(&name.ident.to_string()));
        self.held = self.held.saturating_add(count.copied().unwrap_or(0));
    }
}

/// How often a C file searches a text for code. The literals are blanked where the calls are found, so they are read
/// from the source at the same place.
pub(super) fn in_c(source: &str) -> u64 {
    let clean = c_source::sanitize(source);
    let searches = c_source::call_sites(&clean)
        .into_iter()
        .filter(|(_, name)| C_SEARCHES.contains(&name.as_str()))
        .filter(|(open, _)| {
            let start = clean
                .get(..*open)
                .map_or(0, |before| before.chars().count());
            let rest = clean.get(*open..).unwrap_or_default();
            let length = rest.chars().take_while(|c| *c != ';').count();
            let call: String = source.chars().skip(start).take(length).collect();
            call.split('"').skip(1).step_by(2).any(is_code)
        });
    u64::try_from(searches.count()).unwrap_or(u64::MAX)
}
