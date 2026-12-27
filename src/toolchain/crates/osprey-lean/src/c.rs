//! The generated C of [MATH-CODE-C]: the runtime's own pure rules, written
//! from the Lean definitions their theorems are about.
//!
//! The target takes one integer type for each module, `Int64` or `UInt64`, and
//! `Bool`, and a `structure` of them by value. Every operation is spelled with the meaning Lean gives it. Signed
//! sums, differences and products are computed on the unsigned words, so they
//! wrap and are never undefined behaviour, even where the build traps on
//! signed overflow. A quotient rounds toward zero, is `0` by zero and wraps
//! for the least `Int64` by `-1`. `&&` and `||` are written `&` and `|`, which
//! need no branch: every operand is a `bool` or a comparison, so each is `0`
//! or `1`, and only a read of a cell can fail. When the right side reads one,
//! they stay `&&` and `||`, so C reads it only where Lean's answer needs it.

use crate::c_lazy::Bound;
use crate::c_names::{check, spelled};
use crate::c_types::{tail_type, Scope};
use crate::model::{Def, Expr, Module, Op, Record, Tail, Ty};
use crate::refusal::{Code, Refusal};

pub(crate) const INDENT: &str = "  ";

/// How a caller wants the definitions written.
#[derive(Debug, Clone, Copy)]
pub struct CStyle<'a> {
    /// What every function name starts with, such as `osp_list_`.
    pub prefix: &'a str,
    /// What stands before every definition, such as `static inline`.
    pub qualifier: &'a str,
}

/// Lean's `min`, `max` and quotient; `@INT@` is the C type and `@P@` the prefix.
const HELPERS: &[(&str, &str)] = &[
    (
        "min",
        "static inline @INT@ @P@lean_min(@INT@ a, @INT@ b) { return a <= b ? a : b; }\n",
    ),
    (
        "max",
        "static inline @INT@ @P@lean_max(@INT@ a, @INT@ b) { return a <= b ? b : a; }\n",
    ),
    ("leanInt64Div", "DIV"),
    (
        "leanShiftLeft",
        "static inline @INT@ @P@lean_shl(@INT@ a, @INT@ b) { return @WORD@((uint64_t)a << (b & 63)); }\n",
    ),
    ("leanShiftRight", "SHR"),
];

const SIGNED_DIV: &str = "static inline int64_t @P@lean_div(int64_t a, int64_t b) {\n  if (b == 0) return 0;\n  if (b == -1) return @WORD@(UINT64_C(0) - (uint64_t)a);\n  return a / b;\n}\n";
/// The signed number with the bits of `a`. C leaves a cast to the compiler where `a` is above the largest `int64_t`, so
/// what is cast here never is: above it, the complement is what the negative number falls short of `-1`.
/// Two generated headers with one prefix can stand in one file, so it is written once.
const SIGNED: &str = "#ifndef @G@LEAN_SIGNED\n#define @G@LEAN_SIGNED\nstatic inline int64_t @P@lean_signed(uint64_t a) {\n  return (a >> 63) == 0 ? (int64_t)a : -(int64_t)(~a) - 1;\n}\n#endif\n";
/// What is worked out on unsigned words and answers a signed one.
const WRAPS: &[&str] = &[
    "wrapAdd",
    "wrapSub",
    "wrapMul",
    "leanInt64Div",
    "leanShiftLeft",
];
/// C leaves it to the compiler what `>>` does to a negative number, so the number shifted here is never one.
const SIGNED_SHR: &str = "static inline int64_t @P@lean_shr(int64_t a, int64_t b) {\n  if (a >= 0) return a >> (b & 63);\n  return -(int64_t)(~(uint64_t)a >> (b & 63)) - 1;\n}\n";
const UNSIGNED_SHR: &str =
    "static inline uint64_t @P@lean_shr(uint64_t a, uint64_t b) { return a >> (b & 63); }\n";
const UNSIGNED_DIV: &str =
    "static inline uint64_t @P@lean_div(uint64_t a, uint64_t b) { return b == 0 ? 0 : a / b; }\n";

/// One definition being written, its module and how to write it.
pub(crate) struct Cx<'a> {
    pub(crate) module: &'a Module,
    pub(crate) def: &'a Def,
    pub(crate) signed: bool,
    pub(crate) style: CStyle<'a>,
    /// The names that stand for C text ([`crate::c_lazy`]).
    pub(crate) bound: Vec<Bound<'a>>,
}

/// The C source of `module`, or the first definition the target cannot hold.
pub(crate) fn emit(file: &str, module: &Module, style: CStyle<'_>) -> Result<String, Refusal> {
    let signed = crate::rust::integer_of(module)? == "i64";
    check(module)?;
    let mut out = format!(
        "// Generated from {file} by osprey-lean [MATH-CODE-C]. Do not edit: change the Lean source.\n"
    );
    let calls = |callee: &str| {
        let mut defs = module.defs.iter();
        defs.any(|def| crate::rust::tail_calls(&def.body, callee))
    };
    if signed && WRAPS.iter().any(|callee| calls(callee)) {
        out.push('\n');
        out.push_str(&helper(SIGNED, signed, style.prefix));
    }
    for (callee, text) in HELPERS {
        if calls(callee) {
            out.push('\n');
            out.push_str(&helper(text, signed, style.prefix));
        }
    }
    for record in &module.records {
        out.push('\n');
        out.push_str(&typedef(signed, style, record)?);
    }
    for def in &module.defs {
        out.push('\n');
        out.push_str(&definition(
            file,
            &Cx {
                module,
                def,
                signed,
                style,
                bound: Vec::new(),
            },
        )?);
    }
    Ok(out)
}

fn helper(text: &str, signed: bool, prefix: &str) -> String {
    let body = match (text, signed) {
        ("DIV", true) => SIGNED_DIV,
        ("DIV", false) => UNSIGNED_DIV,
        ("SHR", true) => SIGNED_SHR,
        ("SHR", false) => UNSIGNED_SHR,
        (other, _) => other,
    };
    let word = if signed { "@P@lean_signed" } else { "" };
    body.replace("@WORD@", word)
        .replace("@INT@", int_type(signed))
        .replace("@P@", prefix)
        .replace("@G@", &prefix.to_uppercase())
}

const fn int_type(signed: bool) -> &'static str {
    if signed {
        "int64_t"
    } else {
        "uint64_t"
    }
}

pub(crate) fn c_type(cx: &Cx<'_>, ty: Ty) -> Result<String, Refusal> {
    match ty {
        Ty::Int64 | Ty::UInt64 => Ok(int_type(cx.signed).to_owned()),
        Ty::Bool => Ok("bool".to_owned()),
        Ty::Record(index) => {
            let record = cx.module.records.get(index);
            Ok(record.map_or_else(String::new, |record| record_name(cx.style, record)))
        }
        Ty::Cells if cx.signed => Ok("int64_t *".to_owned()),
        Ty::Cells => Err(refused(cx.def, "its cells hold `Int64` and it is unsigned")),
        Ty::Float => Err(refused(cx.def, "it holds a `Float`")),
    }
}

/// The C type of `record`: the prefix and its name.
fn record_name(style: CStyle<'_>, record: &Record) -> String {
    [style.prefix, &spelled(&record.name)].concat()
}

/// A `structure` as a C struct with the same fields in the same order.
fn typedef(signed: bool, style: CStyle<'_>, record: &Record) -> Result<String, Refusal> {
    let mut out = String::new();
    let doc = record.doc.as_deref().unwrap_or_default();
    doc.lines().for_each(|line| out.extend(["// ", line, "\n"]));
    out.push_str("typedef struct {\n");
    for (field, ty) in &record.fields {
        let ty = match ty {
            Ty::Int64 | Ty::UInt64 => int_type(signed),
            Ty::Bool => "bool",
            Ty::Cells if signed => "int64_t *",
            Ty::Float | Ty::Record(_) | Ty::Cells => {
                let message = format!(
                    "`{}` cannot be C: `{field}` is no word or `Bool`",
                    record.name
                );
                return Err(Refusal::at(Code::UnsupportedType, (1, 0), message));
            }
        };
        out.extend([format!("{INDENT}{ty} {};\n", spelled(field))]);
    }
    out.extend([format!("}} {};\n", record_name(style, record))]);
    Ok(out)
}

/// A whole record: a compound literal that names every field.
fn record_value(cx: &Cx<'_>, ty: Ty, fields: &[(String, Expr)]) -> Result<String, Refusal> {
    let mut values = Vec::with_capacity(fields.len());
    for (field, value) in fields {
        values.push(format!(".{} = {}", spelled(field), show(cx, value)?));
    }
    Ok(format!("({}){{{}}}", c_type(cx, ty)?, values.join(", ")))
}

pub(crate) fn refused(def: &Def, why: &str) -> Refusal {
    let message = format!(
        "`{}` cannot be C: {why}. The C target takes `Int64` or `UInt64`, `Bool`, and a `structure` of them.",
        def.name
    );
    Refusal::at(Code::UnsupportedType, (1, 0), message)
}

/// The literal of a definition that is one: C writes it as a macro, so it
/// may stand where C wants a constant, such as an array's length.
fn constant(def: &Def) -> Option<i64> {
    match (&def.body, def.params.is_empty()) {
        (Tail::Expr(Expr::Int(value)), true) => Some(*value),
        _ => None,
    }
}

/// The macro's name: the prefix and the name, in capitals.
fn macro_name(cx: &Cx<'_>, name: &str) -> String {
    [cx.style.prefix, &spelled(name)].concat().to_uppercase()
}

fn definition(file: &str, cx: &Cx<'_>) -> Result<String, Refusal> {
    let def = cx.def;
    if let Some(value) = constant(def) {
        let doc = def.doc.as_deref().unwrap_or_default();
        let mut out = String::new();
        doc.lines().for_each(|line| out.extend(["// ", line, "\n"]));
        out.extend([format!(
            "#define {} {}\n",
            macro_name(cx, &def.name),
            literal(cx, value)?
        )]);
        return Ok(out);
    }
    let mut params = Vec::with_capacity(def.params.len());
    for (name, ty) in &def.params {
        params.push(format!("{} {}", c_type(cx, *ty)?, spelled(name)));
    }
    let list = if params.is_empty() {
        "void".to_owned()
    } else {
        params.join(", ")
    };
    let doc = def.doc.clone().filter(|doc| !doc.is_empty());
    let doc = doc.unwrap_or_else(|| format!("`{}`, generated from {file}.", def.name));
    let mut out = String::new();
    doc.lines()
        .for_each(|line| out.push_str(format!("// {line}\n").trim_end_matches(' ')));
    let name = [cx.style.prefix, &spelled(&def.name)].concat();
    let result = c_type(cx, def.result)?;
    out.extend([format!(
        "{} {result} {name}({list}) {{\n",
        cx.style.qualifier
    )]);
    let mut body = String::new();
    block(cx, &def.body, 1, &mut Scope::of(def), &mut body)?;
    // C builds refuse a parameter left unmentioned.
    let read = |name: &str| {
        def.body
            .any(&|part| matches!(part, Expr::Name(found) if found == name))
    };
    for (name, _) in &def.params {
        let c = spelled(name);
        if !read(name) || !holds(&body, &c) {
            out.extend([format!("{INDENT}(void){c};\n")]);
        }
    }
    out.push_str(&body);
    out.push_str("}\n");
    Ok(out)
}

/// Whether the C text `body` holds the name `name`.
fn holds(body: &str, name: &str) -> bool {
    let word = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    body.split(|letter| !word(letter))
        .any(|found| found == name)
}

/// The statements of a body: its bindings and branches, each ending in a `return`.
fn block<'a>(
    cx: &Cx<'a>,
    tail: &'a Tail,
    depth: usize,
    scope: &mut Scope<'a>,
    out: &mut String,
) -> Result<(), Refusal> {
    let pad = INDENT.repeat(depth);
    match tail {
        Tail::Expr(Expr::Record(index, fields)) if crate::cells::stores(fields) => {
            crate::cells::answer(cx, *index, fields, depth, out)?;
        }
        Tail::Expr(Expr::Record(index, fields)) => {
            let value = record_value(cx, Ty::Record(*index), fields)?;
            out.extend([format!("{pad}return {value};\n")]);
        }
        Tail::Expr(Expr::Call(callee, arguments)) => {
            out.extend([format!("{pad}return {};\n", call(cx, callee, arguments)?)]);
        }
        Tail::Expr(expr) => out.extend([format!("{pad}return {};\n", show(cx, expr)?)]),
        Tail::If(test, yes, no) => {
            out.extend([format!("{pad}if {} {{\n", condition(cx, test)?)]);
            block(cx, yes, depth + 1, &mut scope.clone(), out)?;
            out.extend([format!("{pad}}}\n")]);
            block(cx, no, depth, scope, out)?;
        }
        Tail::Let(name, value, body) => {
            let ty = tail_type(cx, scope, value)?;
            if cx.waits(name, value, body) {
                scope.bind(name, ty);
                return block(&cx.with(name, value)?, body, depth, scope, out);
            }
            let text = value_of(cx, value)?;
            out.extend([format!(
                "{pad}const {} {} = {text};\n",
                c_type(cx, ty)?,
                spelled(name)
            )]);
            scope.bind(name, ty);
            block(cx, body, depth, scope, out)?;
        }
    }
    Ok(())
}

/// An `if`'s test in its one pair of parentheses. Some terms bring their own,
/// and clang refuses an equality in two (`-Wparentheses-equality`).
fn condition(cx: &Cx<'_>, test: &Expr) -> Result<String, Refusal> {
    let shown = show(cx, test)?;
    Ok(if enclosed(&shown) {
        shown
    } else {
        format!("({shown})")
    })
}

/// Whether the first parenthesis of `text` opens it and closes at its end.
fn enclosed(text: &str) -> bool {
    let mut depth = 0_usize;
    let closes = text.char_indices().find_map(|(at, letter)| {
        depth = match letter {
            '(' => depth + 1,
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        (depth == 0).then_some(at)
    });
    text.starts_with('(') && closes == text.len().checked_sub(1)
}

/// A body or a `let` value as one C expression: an `if` is a conditional
/// expression, and a `let` name stands for its value.
pub(crate) fn value_of<'a>(cx: &Cx<'a>, tail: &'a Tail) -> Result<String, Refusal> {
    match tail {
        Tail::Expr(expr) => show(cx, expr),
        Tail::If(test, yes, no) => Ok(format!(
            "({} ? {} : {})",
            show(cx, test)?,
            value_of(cx, yes)?,
            value_of(cx, no)?
        )),
        Tail::Let(name, value, body) => value_of(&cx.with(name, value)?, body),
    }
}

/// `term` as C text that needs no parentheses around it.
pub(crate) fn show(cx: &Cx<'_>, term: &Expr) -> Result<String, Refusal> {
    match term {
        Expr::Num(_) => Err(refused(cx.def, "it holds a `Float` literal")),
        Expr::Int(value) => literal(cx, *value),
        Expr::Bool(value) => Ok(value.to_string()),
        Expr::Name(name) => {
            let text = cx.bound(name).map(|bound| bound.text.clone());
            Ok(text.unwrap_or_else(|| spelled(name)))
        }
        Expr::Not(operand) => Ok(format!("!{}", show(cx, operand)?)),
        Expr::Field(base, field) => Ok(format!("{}.{}", show(cx, base)?, spelled(field))),
        Expr::Record(..) if cx.reads(term) => {
            let why = "it reads a cell into a record that is not its whole answer";
            Err(refused(cx.def, why))
        }
        Expr::Record(index, fields) => record_value(cx, Ty::Record(*index), fields),
        Expr::Read(cells, number) => Ok(format!("{}[{}]", show(cx, cells)?, show(cx, number)?)),
        Expr::Store(..) => {
            let why = "it stores a cell anywhere but in a field of the record it answers";
            Err(refused(cx.def, why))
        }
        Expr::Call(callee, arguments) => {
            cx.only_whole(callee)?;
            call(cx, callee, arguments)
        }
        Expr::Binary(Op::Div, ..) => Err(refused(cx.def, "it divides `Float` values")),
        Expr::Binary(op, left, right) => {
            let symbol = match op {
                Op::And | Op::Or if cx.reads(right) => op.written().0,
                Op::And => "&",
                Op::Or => "|",
                other => other.written().0,
            };
            Ok(format!(
                "({} {symbol} {})",
                show(cx, left)?,
                show(cx, right)?
            ))
        }
    }
}

fn literal(cx: &Cx<'_>, value: i64) -> Result<String, Refusal> {
    match (cx.signed, value) {
        (true, i64::MIN) => Ok("INT64_MIN".to_owned()),
        (true, value) if value < 0 => Ok(format!("(-INT64_C({}))", value.unsigned_abs())),
        (true, value) => Ok(format!("INT64_C({value})")),
        (false, value) if value >= 0 => Ok(format!("UINT64_C({value})")),
        (false, _) => Err(refused(cx.def, "it holds a negative `UInt64` literal")),
    }
}

/// The C operator that an Osprey wrapping builtin stands for.
fn wrapping(callee: &str) -> Option<&'static str> {
    match callee {
        "wrapAdd" => Some("+"),
        "wrapSub" => Some("-"),
        "wrapMul" => Some("*"),
        _ => None,
    }
}

fn call(cx: &Cx<'_>, callee: &str, arguments: &[Expr]) -> Result<String, Refusal> {
    if let (Some(symbol), [left, right]) = (wrapping(callee), arguments) {
        let (left, right) = (show(cx, left)?, show(cx, right)?);
        return Ok(if cx.signed {
            let prefix = cx.style.prefix;
            format!("{prefix}lean_signed((uint64_t){left} {symbol} (uint64_t){right})")
        } else {
            format!("({left} {symbol} {right})")
        });
    }
    if let (Some(symbol), [left, right]) = (crate::rust::bit_operator(callee), arguments) {
        return Ok(format!(
            "({} {symbol} {})",
            show(cx, left)?,
            show(cx, right)?
        ));
    }
    let prefix = cx.style.prefix;
    let name = match callee {
        "min" => format!("{prefix}lean_min"),
        "max" => format!("{prefix}lean_max"),
        "leanInt64Div" => format!("{prefix}lean_div"),
        "leanShiftLeft" => format!("{prefix}lean_shl"),
        "leanShiftRight" => format!("{prefix}lean_shr"),
        other if crate::model::reserved(other) => {
            return Err(refused(cx.def, &format!("it calls `{other}`")));
        }
        other => {
            if let Some(text) = cx.in_place(other, arguments)? {
                return Ok(text);
            }
            let known = cx.module.defs.iter().find(|def| def.name == other);
            if known.and_then(constant).is_some() {
                return Ok(macro_name(cx, other));
            }
            [prefix, &spelled(other)].concat()
        }
    };
    let mut list = Vec::with_capacity(arguments.len());
    for argument in arguments {
        list.push(show(cx, argument)?);
    }
    Ok(format!("{name}({})", list.join(", ")))
}
