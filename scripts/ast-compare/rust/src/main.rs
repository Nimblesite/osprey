//! Emits rustc's AST as typeDiagram from `rustc_ast/src/ast.rs`, parsed with syn,
//! then verifies it against the compiler: every value in `rustc -Zunpretty=ast-tree`
//! dumps of real crates must type-check against the emitted declarations.
//! Usage: rust_ast <ast.rs> <out.td> [<extra.rs> ...] -- <dump> ...
//! Extra files (rustc_span's lib.rs, for Spanned) contribute only the items ast.rs uses.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use syn::{Fields, GenericArgument, GenericParam, Item, PathArguments, Type};

mod verify;

const KEYWORDS: [&str; 7] = ["type", "union", "untagged", "alias", "function", "async", "typeDiagram"];
/// Compiler bookkeeping on every node: its id and cached token stream.
const NOISE: [&str; 2] = ["NodeId", "LazyAttrTokenStream"];

#[derive(Clone, Debug)]
pub enum Ty {
    Named(String, Vec<Ty>),
    Opaque(String),
}

#[derive(Clone, Debug)]
pub enum Shape {
    Struct(Vec<(String, Ty)>),
    Tuple(Vec<Ty>),
    Unit,
}

#[derive(Clone, Debug)]
pub enum Decl {
    Record { generics: Vec<(String, Option<Ty>)>, shape: Shape },
    Union { generics: Vec<(String, Option<Ty>)>, variants: Vec<(String, Shape)> },
    Alias(Ty),
}

pub struct Model {
    pub decls: BTreeMap<String, Decl>,
    pub order: Vec<String>,
    pub custom_debug: BTreeSet<String>,
    pub opaque: BTreeSet<String>,
    pub dropped: BTreeMap<String, Vec<String>>,
}

fn id(s: &str) -> String {
    if KEYWORDS.contains(&s) { format!("{s}_") } else { s.to_string() }
}

fn last_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn args(seg: &syn::PathSegment) -> Vec<&Type> {
    match &seg.arguments {
        PathArguments::AngleBracketed(a) => a.args.iter().filter_map(|g| if let GenericArgument::Type(t) = g { Some(t) } else { None }).collect(),
        _ => vec![],
    }
}

fn camel(module: &str) -> String {
    module.split('_').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect()
}

fn map_ty(ty: &Type) -> Ty {
    match ty {
        Type::Path(p) => map_path(&p.path),
        Type::Tuple(t) if t.elems.is_empty() => Ty::Opaque("()".into()),
        Type::Tuple(t) => Ty::Named(format!("Tuple{}", t.elems.len()), t.elems.iter().map(map_ty).collect()),
        Type::Array(a) => Ty::Named("List".into(), vec![map_ty(&a.elem)]),
        Type::Slice(s) => Ty::Named("List".into(), vec![map_ty(&s.elem)]),
        Type::Reference(r) => map_ty(&r.elem),
        Type::Paren(p) => map_ty(&p.elem),
        other => Ty::Opaque(quote::quote!(#other).to_string()),
    }
}

fn map_path(path: &syn::Path) -> Ty {
    let seg = path.segments.last().unwrap();
    let name = seg.ident.to_string();
    let inner: Vec<Ty> = args(seg).into_iter().map(map_ty).collect();
    match name.as_str() {
        "Option" => Ty::Named("Option".into(), inner),
        "Vec" | "ThinVec" => Ty::Named("List".into(), inner),
        "P" | "Box" | "Arc" | "Lrc" | "Rc" if inner.len() == 1 => inner[0].clone(),
        "bool" => Ty::Named("Bool".into(), vec![]),
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" => Ty::Named("Int".into(), vec![]),
        "f32" | "f64" => Ty::Named("Float".into(), vec![]),
        "String" | "str" => Ty::Named("String".into(), vec![]),
        _ if path.segments.len() > 1 && !["crate", "self", "super"].contains(&path.segments[0].ident.to_string().as_str()) => {
            let module = path.segments[path.segments.len() - 2].ident.to_string();
            Ty::Named(format!("{}{name}", camel(&module)), inner)
        }
        _ => Ty::Named(name, inner),
    }
}

fn generics(g: &syn::Generics) -> Vec<(String, Option<Ty>)> {
    g.params.iter().filter_map(|p| if let GenericParam::Type(t) = p { Some((t.ident.to_string(), t.default.as_ref().map(map_ty))) } else { None }).collect()
}

fn is_noise(ty: &Type) -> bool {
    let named = |t: &Type| last_ident(t).is_some_and(|n| NOISE.contains(&n.as_str()));
    named(ty) || matches!(ty, Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Option" && args(s).first().is_some_and(|a| named(a))))
}

fn shape(owner: &str, fields: &Fields, dropped: &mut BTreeMap<String, Vec<String>>) -> Shape {
    match fields {
        Fields::Named(f) => Shape::Struct(f.named.iter().filter_map(|f| {
            let name = f.ident.as_ref().unwrap().to_string();
            if is_noise(&f.ty) { dropped.entry(owner.to_string()).or_default().push(name); None } else { Some((name, map_ty(&f.ty))) }
        }).collect()),
        Fields::Unnamed(f) => Shape::Tuple(f.unnamed.iter().map(|f| map_ty(&f.ty)).collect()),
        Fields::Unit => Shape::Unit,
    }
}

fn read_items(path: &str) -> Vec<Item> {
    syn::parse_file(&fs::read_to_string(path).expect("read source")).expect("parse source").items
}

fn decl_of(item: &Item, dropped: &mut BTreeMap<String, Vec<String>>) -> Option<(String, Decl)> {
    match item {
        Item::Struct(s) => Some((s.ident.to_string(), Decl::Record { generics: generics(&s.generics), shape: shape(&s.ident.to_string(), &s.fields, dropped) })),
        Item::Enum(e) => Some((e.ident.to_string(), Decl::Union {
            generics: generics(&e.generics),
            variants: e.variants.iter().map(|v| (v.ident.to_string(), shape(&format!("{}::{}", e.ident, v.ident), &v.fields, dropped))).collect(),
        })),
        Item::Type(t) => Some((t.ident.to_string(), Decl::Alias(map_ty(&t.ty)))),
        _ => None,
    }
}

fn custom_debug(items: &[Item]) -> BTreeSet<String> {
    items.iter().filter_map(|i| match i {
        Item::Impl(imp) if imp.trait_.as_ref().is_some_and(|(_, p, _)| p.segments.last().is_some_and(|s| s.ident == "Debug")) => last_ident(&imp.self_ty),
        _ => None,
    }).collect()
}

fn refs(ty: &Ty, out: &mut Vec<String>) {
    if let Ty::Named(n, a) = ty { out.push(n.clone()); a.iter().for_each(|t| refs(t, out)); }
}

fn decl_refs(d: &Decl) -> Vec<String> {
    let mut out = vec![];
    let shape_refs = |s: &Shape, out: &mut Vec<String>| match s {
        Shape::Struct(f) => f.iter().for_each(|(_, t)| refs(t, out)),
        Shape::Tuple(t) => t.iter().for_each(|t| refs(t, out)),
        Shape::Unit => {}
    };
    match d {
        Decl::Record { shape, generics } => { shape_refs(shape, &mut out); generics.iter().filter_map(|g| g.1.as_ref()).for_each(|t| refs(t, &mut out)) }
        Decl::Union { variants, .. } => variants.iter().for_each(|(_, s)| shape_refs(s, &mut out)),
        Decl::Alias(t) => refs(t, &mut out),
    }
    out
}

pub fn build(primary: &str, extras: &[String]) -> Model {
    let mut dropped = BTreeMap::new();
    let items = read_items(primary);
    let mut decls: BTreeMap<String, Decl> = BTreeMap::new();
    let mut order = vec![];
    for (n, d) in items.iter().filter_map(|i| decl_of(i, &mut dropped)) { order.push(n.clone()); decls.insert(n, d); }
    let mut pool = BTreeMap::new();
    let mut extra_items = vec![];
    for path in extras { let it = read_items(path); for (n, d) in it.iter().filter_map(|i| decl_of(i, &mut dropped)) { pool.insert(n, d); } extra_items.extend(it); }
    let mut todo: Vec<String> = decls.values().flat_map(decl_refs).collect();
    while let Some(n) = todo.pop() {
        if let (false, Some(d)) = (decls.contains_key(&n), pool.get(&n)) { todo.extend(decl_refs(d)); order.push(n.clone()); decls.insert(n, d.clone()); }
    }
    let order = reachable(&decls, order);
    decls.retain(|k, _| order.contains(k));
    let mut custom = custom_debug(&items);
    custom.extend(custom_debug(&extra_items));
    let builtin = ["Option", "List", "Bool", "Int", "Float", "String"];
    let mut opaque = BTreeSet::new();
    for d in decls.values() { for r in decl_refs(d) { if !decls.contains_key(&r) && !builtin.contains(&r.as_str()) && !r.starts_with("Tuple") && !is_generic_param(&decls, &r) { opaque.insert(r); } } }
    Model { decls, order, custom_debug: custom, opaque, dropped }
}

/// Only what a parsed crate can hold: declarations reachable from the root `Crate`.
fn reachable(decls: &BTreeMap<String, Decl>, order: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::from(["Crate".to_string()]);
    let mut todo = vec!["Crate".to_string()];
    while let Some(n) = todo.pop() {
        for r in decls.get(&n).map(decl_refs).unwrap_or_default() { if decls.contains_key(&r) && seen.insert(r.clone()) { todo.push(r); } }
    }
    order.into_iter().filter(|n| seen.contains(n)).collect()
}

fn is_generic_param(decls: &BTreeMap<String, Decl>, name: &str) -> bool {
    decls.values().any(|d| match d { Decl::Record { generics, .. } | Decl::Union { generics, .. } => generics.iter().any(|g| g.0 == name), _ => false })
}

/// Opaque types take no arguments; a declared generic gets Rust's defaults filled in.
pub fn render_ty(m: &Model, t: &Ty) -> String {
    let Ty::Named(n, a) = t else { return "Opaque".into() };
    let defaults = match m.decls.get(n) { Some(Decl::Record { generics, .. } | Decl::Union { generics, .. }) => generics.clone(), _ => vec![] };
    let mut args: Vec<String> = if m.opaque.contains(n) { vec![] } else { a.iter().map(|t| render_ty(m, t)).collect() };
    args.extend(defaults.iter().skip(args.len()).filter_map(|(_, d)| d.as_ref().map(|d| render_ty(m, d))));
    if args.is_empty() { id(n) } else { format!("{}<{}>", id(n), args.join(", ")) }
}

fn render_shape(m: &Model, s: &Shape, indent: &str) -> Vec<String> {
    match s {
        Shape::Struct(f) => f.iter().map(|(n, t)| format!("{indent}{}: {}", id(n), render_ty(m, t))).collect(),
        Shape::Tuple(t) => t.iter().enumerate().map(|(i, t)| format!("{indent}_{i}: {}", render_ty(m, t))).collect(),
        Shape::Unit => vec![],
    }
}

fn params(g: &[(String, Option<Ty>)]) -> String {
    if g.is_empty() { String::new() } else { format!("<{}>", g.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", ")) }
}

fn render_decl(m: &Model, name: &str, d: &Decl) -> String {
    match d {
        Decl::Record { generics, shape } => format!("type {}{} {{\n{}\n}}", id(name), params(generics), render_shape(m, shape, "  ").join("\n")),
        Decl::Union { generics, variants } => {
            let vs: Vec<String> = variants.iter().map(|(v, s)| match s {
                Shape::Unit => format!("  {v}"),
                _ => format!("  {v} {{\n{}\n  }}", render_shape(m, s, "    ").join("\n")),
            }).collect();
            format!("union {}{} {{\n{}\n}}", id(name), params(generics), vs.join("\n"))
        }
        Decl::Alias(t) => format!("alias {} = {}", id(name), render_ty(m, t)),
    }
}

fn render(m: &Model, version: &str) -> String {
    let mut out = vec![
        format!("# rustc {version} AST: compiler/rustc_ast/src/ast.rs at tag {version}, read with syn."),
        format!("# Source: https://github.com/rust-lang/rust/blob/{version}/compiler/rustc_ast/src/ast.rs"),
        "# (MIT OR Apache-2.0, Copyright (c) The Rust Project Developers). Node ids and cached".into(),
        "# token streams are left out; types defined outside ast.rs are opaque. Generated; do not edit.".into(),
        "typeDiagram".into(),
        String::new(),
        "# A Rust type outside the AST (a function pointer, `()`).".into(),
        "alias Opaque = String".into(),
    ];
    let tuples: BTreeSet<usize> = m.decls.values().flat_map(decl_refs).filter_map(|r| r.strip_prefix("Tuple").and_then(|n| n.parse().ok())).collect();
    for n in tuples {
        let ps: Vec<String> = (0..n).map(|i| format!("T{i}")).collect();
        out.push(format!("\ntype Tuple{n}<{}> {{\n{}\n}}", ps.join(", "), ps.iter().enumerate().map(|(i, p)| format!("  _{i}: {p}")).collect::<Vec<_>>().join("\n")));
    }
    for o in &m.opaque { out.push(format!("\n# Defined outside ast.rs; opaque here.\nalias {} = String", id(o))); }
    for n in &m.order { out.push(format!("\n{}", render_decl(m, n, &m.decls[n]))); }
    out.join("\n") + "\n"
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let split = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    let (inputs, dumps) = (&argv[..split], &argv[(split + 1).min(argv.len())..]);
    let version = std::env::var("RUSTC_VERSION").expect("RUSTC_VERSION");
    let model = build(&inputs[0], &inputs[2..]);
    fs::write(&inputs[1], render(&model, &version)).expect("write td");
    let report = verify::run(&model, dumps);
    println!("{report}");
    if report.contains("FAIL") { std::process::exit(1); }
}
