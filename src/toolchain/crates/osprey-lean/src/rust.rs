//! The generated Rust module of [MATH-CODE-RUST]: the compiler's own
//! arithmetic, written from the Lean definitions its theorems are about.
//!
//! The target takes one integer type for each module, `Int64` or `UInt64`, and `Bool`. Every operation is spelled with
//! the meaning Lean gives it: sums, differences and products wrap, a quotient
//! rounds toward zero, is `0` by zero and wraps for the least `Int64` by `-1`.

use crate::model::{Def, Expr, Module, Op, Tail, Ty};
use crate::refusal::{Code, Refusal};
use crate::rust_names::spelled;

const INDENT: &str = "    ";
/// How tightly a method call or a unary operator binds.
const UNARY: u8 = 8;
const ATOM: u8 = 9;

/// Lean's `min` and `max` on a 64-bit integer, and its quotient; `INT` is the Rust type.
const HELPERS: &[(&str, &str)] = &[
    (
        "min",
        "const fn lean_min(a: INT, b: INT) -> INT {\n    if a <= b {\n        a\n    } else {\n        b\n    }\n}\n",
    ),
    (
        "max",
        "const fn lean_max(a: INT, b: INT) -> INT {\n    if a <= b {\n        b\n    } else {\n        a\n    }\n}\n",
    ),
    (
        "leanInt64Div",
        "const fn lean_div(a: INT, b: INT) -> INT {\n    if b == 0 {\n        0\n    } else {\n        a.wrapping_div(b)\n    }\n}\n",
    ),
    (
        "leanShiftLeft",
        "const fn lean_shl(a: INT, b: INT) -> INT {\n    a << (b & 63)\n}\n",
    ),
    (
        "leanShiftRight",
        "const fn lean_shr(a: INT, b: INT) -> INT {\n    a >> (b & 63)\n}\n",
    ),
];

/// One definition being written, and the Rust integer type of its module.
struct Cx<'a> {
    def: &'a Def,
    int: &'static str,
    /// The definitions that another one calls.
    called: &'a [&'a str],
    /// Whether it is written inside [`RULES`].
    inner: bool,
}

/// The module that holds the body of each definition that another one calls. The caller gets the body, so that every
/// function outside it is compiled whole, with no call to follow, and can be compared with its definition
/// ([PROOF-CONSTRUCTED]).
const RULES: &str = "rule";

/// The Rust source of `module`, or the first definition the target cannot hold.
pub(crate) fn emit(file: &str, module: &Module) -> Result<String, Refusal> {
    let int = integer_of(module)?;
    crate::rust_names::check(module)?;
    let mut out = format!(
        "// Generated from {file} by osprey-math [MATH-CODE-RUST]. Do not edit: change the Lean source.\n"
    );
    for (callee, text) in HELPERS {
        if module.defs.iter().any(|def| tail_calls(&def.body, callee)) {
            out.push('\n');
            out.push_str(&text.replace("INT", int));
        }
    }
    let names = module.defs.iter().map(|def| def.name.as_str());
    let called: Vec<&str> = names
        .filter(|name| module.defs.iter().any(|def| tail_calls(&def.body, name)))
        .collect();
    let cx = |def, inner| Cx {
        def,
        int,
        called: &called,
        inner,
    };
    for def in &module.defs {
        out.push('\n');
        out.push_str(&definition(file, &cx(def, false))?);
    }
    let mut rules = module
        .defs
        .iter()
        .filter(|def| called.contains(&def.name.as_str()));
    if !called.is_empty() {
        out.push_str(&["\nmod ", RULES, " {\n"].concat());
        let text = rules.try_fold(String::new(), |text, def| {
            Ok::<_, Refusal>(text + &function(&cx(def, true), "#[inline]\npub(super)")?)
        })?;
        for line in text.lines() {
            out.push_str(&[INDENT, line, "\n"].concat());
        }
        out.push_str("}\n");
    }
    Ok(out)
}

fn types(module: &Module) -> impl Iterator<Item = (&Def, Ty)> {
    module.defs.iter().flat_map(move |def| {
        let params = def.params.iter().map(|(_, ty)| *ty);
        let all = params.chain(std::iter::once(def.result));
        all.flat_map(move |ty| parts(module, ty).into_iter().map(move |part| (def, part)))
    })
}

/// The types of a record's fields, or the one type `ty` is.
fn parts(module: &Module, ty: Ty) -> Vec<Ty> {
    let Ty::Record(index) = ty else {
        return vec![ty];
    };
    let record = module.records.get(index);
    record.map_or_else(Vec::new, |record| {
        record.fields.iter().map(|(_, ty)| *ty).collect()
    })
}

/// The one Rust integer type of `module`: a module is signed or unsigned, never both.
pub(crate) fn integer_of(module: &Module) -> Result<&'static str, Refusal> {
    let unsigned = types(module).find(|(_, ty)| *ty == Ty::UInt64);
    let signed = types(module).find(|(_, ty)| *ty == Ty::Int64);
    match (unsigned, signed) {
        (Some(_), Some((def, _))) => Err(refused(def, "its module mixes `Int64` and `UInt64`")),
        (Some(_), None) => Ok("u64"),
        _ => Ok("i64"),
    }
}

/// Osprey has no unsigned word: a `UInt64` definition is Rust only.
pub(crate) fn osprey_can_hold(module: &Module) -> Result<(), Refusal> {
    match types(module).find(|(_, ty)| *ty == Ty::UInt64) {
        Some((def, _)) => {
            let message = format!(
                "`{}` cannot be Osprey: it holds a `UInt64`, and Osprey has no unsigned word. Use `Int64`.",
                def.name
            );
            Err(Refusal::at(Code::UnsupportedType, (1, 0), message))
        }
        None => Ok(()),
    }
}

pub(crate) fn tail_calls(tail: &Tail, callee: &str) -> bool {
    match tail {
        Tail::Expr(expr) => expr_calls(expr, callee),
        Tail::If(test, yes, no) => {
            expr_calls(test, callee) || tail_calls(yes, callee) || tail_calls(no, callee)
        }
        Tail::Let(_, value, body) => tail_calls(value, callee) || tail_calls(body, callee),
    }
}

fn expr_calls(expr: &Expr, callee: &str) -> bool {
    match expr {
        Expr::Call(name, args) => name == callee || args.iter().any(|arg| expr_calls(arg, callee)),
        Expr::Not(inner) => expr_calls(inner, callee),
        Expr::Binary(_, left, right) => expr_calls(left, callee) || expr_calls(right, callee),
        Expr::Field(base, _) => expr_calls(base, callee),
        Expr::Record(_, fields) => fields.iter().any(|(_, value)| expr_calls(value, callee)),
        Expr::Read(cells, number) => expr_calls(cells, callee) || expr_calls(number, callee),
        Expr::Store(cells, slot, value) => [cells, slot, value]
            .into_iter()
            .any(|part| expr_calls(part, callee)),
        Expr::Num(_) | Expr::Int(_) | Expr::Bool(_) | Expr::Name(_) => false,
    }
}

fn rust_type(cx: &Cx<'_>, ty: Ty) -> Result<&'static str, Refusal> {
    match ty {
        Ty::Int64 | Ty::UInt64 => Ok(cx.int),
        Ty::Bool => Ok("bool"),
        Ty::Float => Err(refused(cx.def, "it holds a `Float`")),
        Ty::Record(_) => Err(refused(cx.def, "it holds a `structure`")),
        Ty::Cells => Err(refused(cx.def, "it holds cells")),
    }
}

fn refused(def: &Def, why: &str) -> Refusal {
    let message = format!(
        "`{}` cannot be Rust: {why}. The Rust target takes `Int64` or `UInt64`, and `Bool`.",
        def.name
    );
    Refusal::at(Code::UnsupportedType, (1, 0), message)
}

fn definition(file: &str, cx: &Cx<'_>) -> Result<String, Refusal> {
    let def = cx.def;
    let doc = def.doc.clone().filter(|doc| !doc.is_empty());
    let doc = doc.unwrap_or_else(|| format!("`{}`, generated from {file}.", def.name));
    let mut out = String::new();
    doc.lines()
        .for_each(|line| out.push_str(format!("/// {line}\n").trim_end_matches(' ')));
    // Its own function in the release build, so the compiled code can be compared with the definition.
    out.push_str(&function(cx, "#[must_use]\n#[inline(never)]\npub(crate)")?);
    out.push_str(&kept(cx)?);
    Ok(out)
}

/// The function itself. Outside [`RULES`], one that others call is a call of its rule.
fn function(cx: &Cx<'_>, visible: &str) -> Result<String, Refusal> {
    let def = cx.def;
    let mut params = Vec::with_capacity(def.params.len());
    for (name, ty) in &def.params {
        params.push(format!("{}: {}", spelled(name), rust_type(cx, *ty)?));
    }
    let name = spelled(&def.name);
    let result = rust_type(cx, def.result)?;
    let params = params.join(", ");
    let mut out = format!("{visible} const fn {name}({params}) -> {result} {{\n");
    if !cx.inner && cx.called.contains(&def.name.as_str()) {
        let names = def.params.iter().map(|(name, _)| spelled(name));
        let names = names.collect::<Vec<_>>().join(", ");
        out.push_str(&[INDENT, RULES, "::", &name, "(", &names, ")\n"].concat());
    } else {
        block(cx, &def.body, 1, &mut out)?;
    }
    out.push_str("}\n");
    Ok(out)
}

/// A pointer to the definition's function. Without one the optimizer may fit the function to the arguments its
/// callers happen to pass, and the compiled code would no longer be the definition ([PROOF-CONSTRUCTED]).
fn kept(cx: &Cx<'_>) -> Result<String, Refusal> {
    let result = rust_type(cx, cx.def.result)?;
    let types = cx.def.params.iter().map(|(_, ty)| rust_type(cx, *ty));
    let types = types.collect::<Result<Vec<_>, _>>()?.join(", ");
    let name = spelled(&cx.def.name);
    let pointer = name.to_uppercase();
    Ok(format!(
        "#[used]\nstatic {pointer}_KEPT: fn({types}) -> {result} = {name};\n"
    ))
}

/// The statements of a block: its bindings, then the value it ends in.
fn block(cx: &Cx<'_>, tail: &Tail, depth: usize, out: &mut String) -> Result<(), Refusal> {
    let pad = INDENT.repeat(depth);
    match tail {
        Tail::Let(name, value, body) => {
            out.push_str(&[&pad, "let ", &spelled(name), " = "].concat());
            value_of(cx, value, depth, out)?;
            out.push_str(";\n");
            block(cx, body, depth, out)
        }
        other => {
            out.push_str(&pad);
            value_of(cx, other, depth, out)?;
            out.push('\n');
            Ok(())
        }
    }
}

/// A term where a value stands: an expression, an `if`, or a block of bindings.
fn value_of(cx: &Cx<'_>, tail: &Tail, depth: usize, out: &mut String) -> Result<(), Refusal> {
    let pad = INDENT.repeat(depth);
    match tail {
        Tail::Expr(expr) => out.push_str(&show(cx, expr, 0)?),
        Tail::If(test, yes, no) => {
            out.push_str(&["if ", &show(cx, test, 0)?, " {\n"].concat());
            block(cx, yes, depth + 1, out)?;
            if matches!(**no, Tail::If(..)) {
                out.push_str(&[&pad, "} else "].concat());
                return value_of(cx, no, depth, out);
            }
            out.push_str(&[&pad, "} else {\n"].concat());
            block(cx, no, depth + 1, out)?;
            out.push_str(&[&pad, "}"].concat());
        }
        Tail::Let(..) => {
            out.push_str("{\n");
            block(cx, tail, depth + 1, out)?;
            out.push_str(&[&pad, "}"].concat());
        }
    }
    Ok(())
}

/// `term` as text, in parentheses when it binds less tightly than `floor`.
fn show(cx: &Cx<'_>, term: &Expr, floor: u8) -> Result<String, Refusal> {
    let (text, binding) = written(cx, term)?;
    Ok(if binding < floor {
        format!("({text})")
    } else {
        text
    })
}

fn written(cx: &Cx<'_>, term: &Expr) -> Result<(String, u8), Refusal> {
    match term {
        Expr::Num(_) => Err(refused(cx.def, "it holds a `Float` literal")),
        Expr::Int(i64::MIN) => Ok(("i64::MIN".to_owned(), ATOM)),
        Expr::Int(value) if *value < 0 => Ok((grouped(*value), UNARY)),
        Expr::Int(value) => Ok((grouped(*value), ATOM)),
        Expr::Bool(value) => Ok((value.to_string(), ATOM)),
        Expr::Name(name) => Ok((spelled(name), ATOM)),
        Expr::Not(operand) => Ok((format!("!{}", show(cx, operand, UNARY)?), UNARY)),
        Expr::Call(callee, arguments) => call(cx, callee, arguments),
        Expr::Field(..) | Expr::Record(..) => Err(refused(cx.def, "it holds a `structure`")),
        Expr::Read(..) | Expr::Store(..) => Err(refused(cx.def, "it holds cells")),
        Expr::Binary(Op::Div, ..) => Err(refused(cx.def, "it divides `Float` values")),
        Expr::Binary(op, left, right) => binary(cx, *op, left, right),
    }
}

fn binary(cx: &Cx<'_>, op: Op, left: &Expr, right: &Expr) -> Result<(String, u8), Refusal> {
    let (symbol, binding) = op.written();
    // Comparisons do not chain; every other operator groups to the left.
    let left_floor = if binding == 3 { binding + 1 } else { binding };
    let text = format!(
        "{} {symbol} {}",
        show(cx, left, left_floor)?,
        show(cx, right, binding + 1)?
    );
    Ok((text, binding))
}

/// The wrapping method of `i64` that an Osprey builtin stands for.
fn method(callee: &str) -> Option<&'static str> {
    match callee {
        "wrapAdd" => Some("wrapping_add"),
        "wrapSub" => Some("wrapping_sub"),
        "wrapMul" => Some("wrapping_mul"),
        _ => None,
    }
}

/// Rust's and C's operator for a bit operation. Rust parenthesises one inside any other operator.
pub(crate) fn bit_operator(callee: &str) -> Option<&'static str> {
    match callee {
        "bitAnd" => Some("&"),
        "bitOr" => Some("|"),
        "bitXor" => Some("^"),
        _ => None,
    }
}

fn call(cx: &Cx<'_>, callee: &str, arguments: &[Expr]) -> Result<(String, u8), Refusal> {
    if let (Some(name), [left, right]) = (method(callee), arguments) {
        let receiver = match left {
            // A bare literal has no type to call a method on.
            // `-5_i64.wrapping_add(a)` would negate the sum, so the sign stays inside.
            Expr::Int(value) if *value >= 0 => format!("{}_{}", grouped(*value), cx.int),
            Expr::Int(value) if *value > i64::MIN => format!("({}_{})", grouped(*value), cx.int),
            other => show(cx, other, ATOM)?,
        };
        return Ok((format!("{receiver}.{name}({})", show(cx, right, 0)?), UNARY));
    }
    if let (Some(symbol), [left, right]) = (bit_operator(callee), arguments) {
        let (left, right) = (show(cx, left, 1)?, show(cx, right, 1)?);
        return Ok((format!("{left} {symbol} {right}"), 0));
    }
    let helper = |name: &str| {
        if cx.inner {
            format!("super::{name}")
        } else {
            name.to_owned()
        }
    };
    let name = match callee {
        "min" => helper("lean_min"),
        "max" => helper("lean_max"),
        "leanInt64Div" => helper("lean_div"),
        "leanShiftLeft" => helper("lean_shl"),
        "leanShiftRight" => helper("lean_shr"),
        other if crate::model::reserved(other) => {
            return Err(refused(cx.def, &format!("it calls `{other}`")));
        }
        other if !cx.inner && cx.called.contains(&other) => {
            format!("{RULES}::{}", spelled(other))
        }
        other => spelled(other),
    };
    let mut list = Vec::with_capacity(arguments.len());
    for argument in arguments {
        list.push(show(cx, argument, 0)?);
    }
    Ok((format!("{name}({})", list.join(", ")), ATOM))
}

/// How many digits a literal may have before Rust style groups them in threes.
const UNGROUPED_DIGITS: usize = 4;

/// An integer literal as Rust style writes it: `65_536`, `-3`.
fn grouped(value: i64) -> String {
    let plain = value.unsigned_abs().to_string();
    let sign = if value < 0 { "-" } else { "" };
    if plain.len() <= UNGROUPED_DIGITS {
        return [sign, &plain].concat();
    }
    let head = plain.len() % 3;
    let mut out = String::from(sign);
    for (index, digit) in plain.chars().enumerate() {
        if index != 0 && index % 3 == head {
            out.push('_');
        }
        out.push(digit);
    }
    out
}
