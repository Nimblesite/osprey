//! Type-checks `rustc -Zunpretty=ast-tree` dumps (the AST's derived Debug output)
//! against the declarations emitted from ast.rs.
use crate::{Decl, Model, Shape, Ty};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
enum Value {
    Struct(String, Vec<(String, Value)>),
    Tuple(String, Vec<Value>),
    List(Vec<Value>),
    Atom(String),
}

fn closer(line: &str) -> bool {
    matches!(line.trim_end_matches(','), "}" | ")" | "]")
}

fn parse(text: &str, lines: &mut std::slice::Iter<'_, &str>) -> Value {
    let t = text.trim_end_matches(',');
    if let Some(name) = t.strip_suffix(" {") {
        let mut fields = vec![];
        while let Some(line) = lines.next().map(|l| l.trim()) {
            if closer(line) { break; }
            let (f, rest) = line.split_once(": ").expect("field line");
            fields.push((f.to_string(), parse(rest, lines)));
        }
        return Value::Struct(name.to_string(), fields);
    }
    if let Some(name) = t.strip_suffix('(').or_else(|| t.strip_suffix('[').map(|_| "\u{0}")) {
        let mut items = vec![];
        while let Some(line) = lines.next().map(|l| l.trim()) {
            if closer(line) { break; }
            items.push(parse(line, lines));
        }
        return if name == "\u{0}" { Value::List(items) } else { Value::Tuple(name.to_string(), items) };
    }
    if t == "[]" { return Value::List(vec![]); }
    Value::Atom(t.to_string())
}

struct Checker<'a> {
    m: &'a Model,
    failures: BTreeSet<String>,
    seen: BTreeSet<String>,
    values: u64,
}

impl Checker<'_> {
    fn fail(&mut self, at: &str, msg: String) {
        self.failures.insert(format!("FAIL {at}: {msg}"));
    }

    fn check(&mut self, v: &Value, ty: &Ty, env: &BTreeMap<String, Ty>) {
        self.values += 1;
        let Ty::Named(name, args) = ty else { return };
        if let Some(bound) = env.get(name) { return self.check(v, &bound.clone(), &BTreeMap::new()); }
        match (name.as_str(), v) {
            ("Option", Value::Atom(a)) if a == "None" => {}
            ("Option", Value::Tuple(s, items)) if s == "Some" && items.len() == 1 => self.check(&items[0], &args[0], env),
            ("List", Value::List(items)) => items.iter().for_each(|i| self.check(i, &args[0], env)),
            ("Bool", Value::Atom(a)) if a == "true" || a == "false" => {}
            ("Int", Value::Atom(a)) if a.parse::<i128>().is_ok() => {}
            ("Float" | "String", Value::Atom(_)) => {}
            (t, Value::Tuple(s, items)) if t.starts_with("Tuple") && s.is_empty() && items.len() == args.len() => {
                items.iter().zip(args).for_each(|(i, a)| self.check(i, a, env))
            }
            ("Option" | "List" | "Bool" | "Int" | "Float" | "String", _) => self.fail(name, format!("got {}", brief(v))),
            _ if name.starts_with("Tuple") => self.fail(name, format!("got {}", brief(v))),
            _ if self.m.opaque.contains(name) || self.m.custom_debug.contains(name) => { self.seen.insert(name.clone()); }
            _ => self.check_decl(v, name, args),
        }
    }

    fn check_decl(&mut self, v: &Value, name: &str, args: &[Ty]) {
        let Some(decl) = self.m.decls.get(name).cloned() else { return self.fail(name, "undeclared".into()) };
        self.seen.insert(name.to_string());
        match decl {
            Decl::Alias(t) => self.check(v, &t, &BTreeMap::new()),
            Decl::Record { generics, shape } => {
                let env = bind(&generics, args);
                self.check_shape(v, name, name, &shape, &env)
            }
            Decl::Union { generics, variants } => {
                let env = bind(&generics, args);
                let tag = match v { Value::Atom(a) => a, Value::Tuple(t, _) | Value::Struct(t, _) => t, Value::List(_) => return self.fail(name, "got a list".into()) };
                match variants.iter().find(|(n, _)| n == tag) {
                    Some((n, s)) => { self.seen.insert(format!("{name}::{n}")); self.check_shape(v, &format!("{name}::{n}"), n, s, &env) }
                    None => self.fail(name, format!("no variant {tag}")),
                }
            }
        }
    }

    fn check_shape(&mut self, v: &Value, at: &str, printed: &str, shape: &Shape, env: &BTreeMap<String, Ty>) {
        match (shape, v) {
            (Shape::Unit, Value::Atom(a)) if a == printed => {}
            (Shape::Struct(f), Value::Atom(a)) if f.is_empty() && a == printed => {}
            (Shape::Tuple(ts), Value::Tuple(n, items)) if n == printed && ts.len() == items.len() => items.iter().zip(ts).for_each(|(i, t)| self.check(i, t, env)),
            (Shape::Struct(fs), Value::Struct(n, got)) if n == printed => {
                let dropped = self.m.dropped.get(at).cloned().unwrap_or_default();
                let declared: BTreeSet<&str> = fs.iter().map(|f| f.0.as_str()).collect();
                for (f, _) in got { if !declared.contains(f.as_str()) && !dropped.contains(f) { self.fail(at, format!("printed field {f} is not declared")); } }
                for (f, t) in fs {
                    match got.iter().find(|g| &g.0 == f) {
                        Some((_, gv)) => self.check(gv, t, env),
                        None => self.fail(at, format!("declared field {f} is not printed")),
                    }
                }
            }
            _ => self.fail(at, format!("shape mismatch: got {}", brief(v))),
        }
    }
}

fn bind(generics: &[(String, Option<Ty>)], args: &[Ty]) -> BTreeMap<String, Ty> {
    generics.iter().enumerate().filter_map(|(i, (n, d))| args.get(i).or(d.as_ref()).map(|t| (n.clone(), t.clone()))).collect()
}

fn brief(v: &Value) -> String {
    match v {
        Value::Struct(n, _) => format!("struct {n}"),
        Value::Tuple(n, _) => format!("tuple {n}"),
        Value::List(_) => "list".into(),
        Value::Atom(a) => format!("atom {}", a.chars().take(40).collect::<String>()),
    }
}

pub fn run(m: &Model, dumps: &[String]) -> String {
    let mut c = Checker { m, failures: BTreeSet::new(), seen: BTreeSet::new(), values: 0 };
    for path in dumps {
        let text = std::fs::read_to_string(path).expect("read dump");
        let lines: Vec<&str> = text.lines().collect();
        let mut it = lines.iter();
        let first = it.next().expect("empty dump").trim();
        let root = parse(first, &mut it);
        c.check(&root, &Ty::Named("Crate".into(), vec![]), &BTreeMap::new());
    }
    let declared = m.decls.len();
    let seen_decls = m.decls.keys().filter(|k| c.seen.contains(*k)).count();
    let mut out = format!("rust: {declared} declarations; type-checked {} values from {} crate dumps; {seen_decls} declarations exercised", c.values, dumps.len());
    out.push_str(&format!("\nrust: opaque (outside ast.rs or custom Debug): {}", m.opaque.iter().chain(&m.custom_debug).cloned().collect::<Vec<_>>().join(", ")));
    let unseen: Vec<&String> = m.decls.keys().filter(|k| !c.seen.contains(*k)).collect();
    out.push_str(&format!("\nrust: declarations no dump exercised: {}", unseen.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    for f in c.failures.iter().take(40) { out.push('\n'); out.push_str(f); }
    out
}
