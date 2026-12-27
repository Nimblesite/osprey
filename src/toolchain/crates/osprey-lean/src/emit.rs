//! The generated ML-flavor module of [MATH-CODE-EMIT].

use crate::literal::is_zero;
use crate::model::{Def, Expr, Module, Op, Tail, Ty};
use crate::Written;

const INDENT: &str = "    ";
/// How tightly an application binds, and the binding an operand needs to
/// stand as a bare argument.
const APPLICATION: u8 = 7;
const ATOM: u8 = 8;

/// The module's source text with each definition written as `written` says.
/// `file` is the Lean file's name, for the header.
pub(crate) fn emit(file: &str, module: &Module, written: &[Written]) -> String {
    let mut out = Out(format!(
        "// Generated from {file} by `osprey math` [MATH-CODE-EMIT]. Do not edit: change the Lean source.\n"
    ));
    if let Some(namespace) = &module.namespace {
        out.line(0, &format!("namespace {namespace}"));
        out.0.push('\n');
    }
    out.line(0, &format!("(** Mathematics generated from {file}. *)"));
    out.line(0, &format!("module {}", module.name));
    let helpers = used_helpers(module);
    let mut emitted = out.helpers(&helpers);
    let bare = Written::default();
    for (index, def) in module.defs.iter().enumerate() {
        if emitted || index > 0 {
            out.0.push('\n');
        }
        out.definition(file, def, written.get(index).unwrap_or(&bare));
        emitted = true;
    }
    out.0
}

const HELPER_DEFS: &[(&str, &[&str])] = &[
    (
        "leanMin",
        &[
            "leanMin (a: float, b) = match a <= b",
            "    true => a",
            "    false => b",
        ],
    ),
    (
        "leanMax",
        &[
            "leanMax (a: float, b) = match a <= b",
            "    true => b",
            "    false => a",
        ],
    ),
    (
        "leanRound",
        &[
            "leanRound x = match x < 0.0",
            "    true =>",
            "        c = ceil x",
            "        match c - x >= 0.5",
            "            true => c - 1.0",
            "            false => c",
            "    false =>",
            "        f = floor x",
            "        match x - f >= 0.5",
            "            true => f + 1.0",
            "            false => f",
        ],
    ),
    (
        "leanFloatToInt64",
        &[
            "leanFloatToInt64 x = match floatToInt x",
            "    Success n => n",
            "    Error _ => match x != x",
            "        true => 0",
            "        false => match x < 0.0",
            "            true => satSub (-9223372036854775807, 1)",
            "            false => 9223372036854775807",
        ],
    ),
    (
        "leanInt64Div",
        &[
            "leanInt64Div (a, b) = match b == -1",
            "    true => wrapSub (0, a)",
            "    false => try (intDiv (a, b)) ?: 0",
        ],
    ),
    (
        "leanShiftLeft",
        &["leanShiftLeft (a, b) = shiftLeft (a, bitAnd (b, 63))"],
    ),
    (
        "leanShiftRight",
        &["leanShiftRight (a, b) = shiftRight (a, bitAnd (b, 63))"],
    ),
];

fn used_helpers(module: &Module) -> std::collections::BTreeSet<&'static str> {
    let mut used = std::collections::BTreeSet::new();
    for def in &module.defs {
        scan_tail(&def.body, &mut used);
    }
    used
}

fn scan_tail(tail: &Tail, used: &mut std::collections::BTreeSet<&'static str>) {
    match tail {
        Tail::Expr(expr) => scan_expr(expr, used),
        Tail::If(test, yes, no) => {
            scan_expr(test, used);
            scan_tail(yes, used);
            scan_tail(no, used);
        }
        Tail::Let(_, value, body) => {
            scan_tail(value, used);
            scan_tail(body, used);
        }
    }
}

fn scan_expr(expr: &Expr, used: &mut std::collections::BTreeSet<&'static str>) {
    match expr {
        Expr::Call(callee, args) => {
            if let Some((name, _)) = HELPER_DEFS.iter().find(|(name, _)| *name == callee) {
                let _ = used.insert(name);
            }
            for arg in args {
                scan_expr(arg, used);
            }
        }
        Expr::Not(inner) => scan_expr(inner, used),
        Expr::Binary(_, left, right) => {
            scan_expr(left, used);
            scan_expr(right, used);
        }
        Expr::Field(base, _) => scan_expr(base, used),
        Expr::Record(_, fields) => fields.iter().for_each(|(_, value)| scan_expr(value, used)),
        Expr::Read(cells, number) => [cells, number]
            .into_iter()
            .for_each(|part| scan_expr(part, used)),
        Expr::Store(cells, slot, value) => [cells, slot, value]
            .into_iter()
            .for_each(|part| scan_expr(part, used)),
        Expr::Num(_) | Expr::Int(_) | Expr::Bool(_) | Expr::Name(_) => {}
    }
}

struct Out(String);

impl Out {
    fn helpers(&mut self, used: &std::collections::BTreeSet<&'static str>) -> bool {
        let mut any = false;
        for (name, lines) in HELPER_DEFS {
            if !used.contains(name) {
                continue;
            }
            if any {
                self.0.push('\n');
            }
            for line in *lines {
                self.line(1, line);
            }
            any = true;
        }
        any
    }
    fn line(&mut self, depth: usize, text: &str) {
        self.0.push_str(&INDENT.repeat(depth));
        self.0.push_str(text);
        self.0.push('\n');
    }

    /// A documentation comment over a module member, one source line per
    /// line; a multi-line one closes on its own line, after any fence.
    fn doc(&mut self, doc: &str) {
        match doc.split_once('\n') {
            None => self.line(1, &format!("(** {doc} *)")),
            Some((first, rest)) => {
                self.line(1, &format!("(** {first}"));
                rest.lines().for_each(|row| self.line(1, row));
                self.line(1, "*)");
            }
        }
    }

    fn definition(&mut self, file: &str, def: &Def, written: &Written) {
        let name = &def.name;
        let doc = def.doc.clone().filter(|doc| !doc.is_empty());
        let generated = format!("`{name}`, generated from {file}.");
        if let Some(doc) = doc.or_else(|| def.public.then_some(generated)) {
            self.doc(&doc.replace("*)", "* )"));
        }
        let export = if def.public { "export " } else { "" };
        if written.header {
            self.line(1, &format!("{export}{name} : {}", signature(def)));
        }
        let inline = &written.annotated;
        let names: Vec<String> = def
            .params
            .iter()
            .enumerate()
            .map(|(index, (param, ty))| {
                if inline.contains(&index) {
                    format!("{param}: {}", ty.osprey())
                } else {
                    param.clone()
                }
            })
            .collect();
        let head = match (names.as_slice(), inline.is_empty()) {
            ([], _) => name.clone(),
            ([one], true) => format!("{name} {one}"),
            (many, _) => format!("{name} ({})", many.join(", ")),
        };
        let visible = if written.header { "" } else { export };
        self.tail(&def.body, 1, &format!("{visible}{head} ="));
    }

    /// `lead` and then the term: on one line, as a `match`, or as a block.
    fn tail(&mut self, tail: &Tail, depth: usize, lead: &str) {
        let after = |text: &str| format!("{lead} {text}").trim_start().to_owned();
        match tail {
            Tail::Expr(term) => self.line(depth, &after(&show(term, 0))),
            Tail::If(test, yes, no) => {
                self.line(depth, &after(&format!("match {}", show(test, 0))));
                self.tail(yes, depth + 1, "true =>");
                self.tail(no, depth + 1, "false =>");
            }
            Tail::Let(..) => {
                self.line(depth, lead);
                self.block(tail, depth + 1);
            }
        }
    }

    /// Bindings one per line, then the value they lead to.
    fn block(&mut self, tail: &Tail, depth: usize) {
        match tail {
            Tail::Let(name, value, body) => {
                self.tail(value, depth, &format!("{name} ="));
                self.block(body, depth);
            }
            other => self.tail(other, depth, ""),
        }
    }
}

fn signature(def: &Def) -> String {
    let types: Vec<&str> = def.params.iter().map(|(_, ty)| ty.osprey()).collect();
    let result = Ty::osprey(def.result);
    match types.as_slice() {
        [] => result.to_owned(),
        [one] => format!("{one} -> {result}"),
        many => format!("({}) -> {result}", many.join(", ")),
    }
}

/// `term` as text, parenthesised when it binds less tightly than `floor`.
fn show(term: &Expr, floor: u8) -> String {
    let (text, binding) = written(term);
    if binding < floor {
        format!("({text})")
    } else {
        text
    }
}

/// The text of `term` and how tightly it binds.
fn written(term: &Expr) -> (String, u8) {
    match term {
        Expr::Num(text) if text.starts_with('-') => (text.clone(), 0),
        Expr::Num(text) | Expr::Name(text) => (text.clone(), ATOM),
        Expr::Int(i64::MIN) => ("satSub (-9223372036854775807, 1)".to_owned(), APPLICATION),
        Expr::Int(value) if *value < 0 => (value.to_string(), 0),
        Expr::Int(value) => (value.to_string(), ATOM),
        Expr::Bool(value) => (value.to_string(), ATOM),
        // `Lean::osprey` refuses a module with a record before it writes a line.
        // And one with cells, which only a definition that takes cells can read or store.
        Expr::Read(..) | Expr::Store(..) => (String::new(), ATOM),
        Expr::Field(base, field) => (format!("{}.{field}", show(base, ATOM)), ATOM),
        Expr::Record(_, fields) => {
            let written = fields
                .iter()
                .map(|(name, value)| format!("{name} = {}", show(value, 0)));
            (
                format!("({})", written.collect::<Vec<_>>().join(", ")),
                ATOM,
            )
        }
        Expr::Call(callee, arguments) => call(callee, arguments),
        Expr::Not(operand) => (format!("!{}", show(operand, ATOM)), APPLICATION),
        Expr::Binary(Op::Div, left, right) if !nonzero_literal(right) => {
            call("floatDiv", &[(**left).clone(), (**right).clone()])
        }
        Expr::Binary(op, left, right) => {
            let (symbol, binding) = op.written();
            // Comparisons do not chain; every other operator groups to the left.
            let left_floor = if binding == 3 { binding + 1 } else { binding };
            let text = format!(
                "{} {symbol} {}",
                show(left, left_floor),
                show(right, binding + 1)
            );
            (text, binding)
        }
    }
}

fn call(callee: &str, arguments: &[Expr]) -> (String, u8) {
    match arguments {
        [] => (callee.to_owned(), ATOM),
        [one] => (format!("{callee} {}", show(one, ATOM)), APPLICATION),
        many => {
            let list: Vec<String> = many.iter().map(|argument| show(argument, 0)).collect();
            (format!("{callee} ({})", list.join(", ")), APPLICATION)
        }
    }
}

/// Osprey's `/` asks `Arith.divideByZero` at a zero divisor; only a divisor
/// that is visibly nonzero keeps Lean's IEEE meaning under `/`.
fn nonzero_literal(term: &Expr) -> bool {
    matches!(term, Expr::Num(text) if !is_zero(text))
}
