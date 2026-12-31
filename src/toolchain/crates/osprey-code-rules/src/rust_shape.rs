//! [CI-CODE-RULES] Which answers a Rust value is, and which it is only made from.

use crate::flow::Names;
use crate::rust_names::{self, handed, method_name, parts};
use crate::shape::{Shape, Shapes};
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{BinOp, Expr, Pat, Stmt, Token};

/// Methods that answer what they are called on, or stop the test.
const KEEP: [&str; 22] = [
    "iter",
    "into_iter",
    "collect",
    "unwrap",
    "expect",
    "unwrap_err",
    "expect_err",
    "clone",
    "cloned",
    "copied",
    "to_owned",
    "to_string",
    "to_vec",
    "as_ref",
    "as_deref",
    "as_str",
    "as_slice",
    "borrow",
    "is_ok",
    "is_err",
    "is_some",
    "is_none",
];

/// What `expr` is.
pub(super) fn of(shapes: &Shapes, expr: &Expr) -> Shape {
    match expr {
        Expr::Paren(e) => of(shapes, &e.expr),
        Expr::Group(e) => of(shapes, &e.expr),
        Expr::Reference(e) => of(shapes, &e.expr),
        Expr::Unary(e) => of(shapes, &e.expr),
        Expr::Try(e) => of(shapes, &e.expr),
        Expr::Await(e) => of(shapes, &e.base),
        Expr::Index(e) => of(shapes, &e.expr),
        Expr::Field(e) => of(shapes, &e.base),
        Expr::Tuple(e) => all(shapes, &e.elems),
        Expr::Array(e) => all(shapes, &e.elems),
        Expr::Closure(e) => of(shapes, &e.body),
        Expr::Binary(e) => binary(shapes, e),
        Expr::Path(e) => path(shapes, expr, &e.path),
        Expr::Call(e) => call(shapes, expr, e),
        Expr::MethodCall(e) => method(shapes, e),
        Expr::Macro(e) => written(shapes, &e.mac),
        Expr::Block(e) => match e.block.stmts.as_slice() {
            [Stmt::Expr(only, None)] => of(shapes, only),
            _ => mixed(shapes, expr),
        },
        _ => mixed(shapes, expr),
    }
}

fn mixed(shapes: &Shapes, expr: &Expr) -> Shape {
    shapes.mixed(&rust_names::of(expr))
}

fn all<'e>(shapes: &Shapes, exprs: impl IntoIterator<Item = &'e Expr>) -> Shape {
    Shape::all(exprs.into_iter().map(|expr| of(shapes, expr)))
}

fn path(shapes: &Shapes, expr: &Expr, path: &syn::Path) -> Shape {
    let name = path.get_ident().map(ToString::to_string);
    name.map_or_else(|| mixed(shapes, expr), |name| shapes.name(&name))
}

fn binary(shapes: &Shapes, e: &syn::ExprBinary) -> Shape {
    let sides = [&e.left, &e.right].map(|side| of(shapes, side));
    match e.op {
        BinOp::Sub(_) => {
            let [a, b] = sides;
            Shape::gap(a, b)
        }
        BinOp::Eq(_) | BinOp::Ne(_) | BinOp::Lt(_) | BinOp::Le(_) | BinOp::Gt(_) | BinOp::Ge(_) => {
            Shape::compared(sides.into())
        }
        BinOp::And(_) => Shape::all(sides),
        _ => Shape::all(sides).mixed(),
    }
}

/// `Ok(value)` holds the value and nothing else, and `u64::from(value)` is the value.
fn call(shapes: &Shapes, expr: &Expr, e: &syn::ExprCall) -> Shape {
    let Expr::Path(callee) = &*e.func else {
        return mixed(shapes, expr);
    };
    let path = parts(&callee.path);
    let names: Vec<&str> = path.iter().map(String::as_str).collect();
    match names.as_slice() {
        ["Some" | "Ok" | "Err"] | [_, "from"] => all(shapes, &e.args),
        _ => handed(&path).map_or_else(
            || mixed(shapes, expr),
            |name| shapes.call(&name, [all(shapes, &e.args)]),
        ),
    }
}

fn method(shapes: &Shapes, e: &syn::ExprMethodCall) -> Shape {
    let name = e.method.to_string();
    let object = of(shapes, &e.receiver);
    match name.as_str() {
        "abs" => object.size(),
        "map" => each(shapes, object, &e.args),
        name if KEEP.contains(&name) => object,
        name => shapes.call(&method_name(name), [object, all(shapes, &e.args)]),
    }
}

/// `object.map(args)`
fn each(shapes: &Shapes, object: Shape, args: &Punctuated<Expr, Token![,]>) -> Shape {
    let params = args.first().map(|arg| match arg {
        Expr::Closure(own) => rust_names::of(&own.inputs),
        _ => Names::new(),
    });
    let answer = |inner: &Shapes| all(inner, args);
    shapes.each(object, params.unwrap_or_default(), answer)
}

/// `vec![…]` holds what it is given, and `matches!(…)` asks about its first.
fn written(shapes: &Shapes, mac: &syn::Macro) -> Shape {
    let whole = || shapes.mixed(&rust_names::of(&mac.tokens));
    if mac.path.is_ident("vec") {
        let items = mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated);
        return items.map_or_else(|_| whole(), |items| all(shapes, &items));
    }
    if mac.path.is_ident("matches") {
        return matched(mac.tokens.clone()).map_or_else(whole, |value| of(shapes, &value));
    }
    whole()
}

fn matched(tokens: proc_macro2::TokenStream) -> Option<Expr> {
    let read = |input: ParseStream<'_>| {
        let value: Expr = input.parse()?;
        let _: Token![,] = input.parse()?;
        let _pattern = Pat::parse_multi_with_leading_vert(input)?;
        let _guard: proc_macro2::TokenStream = input.parse()?;
        Ok(value)
    };
    read.parse2(tokens).ok()
}
