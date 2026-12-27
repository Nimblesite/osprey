//! Parses the lowered IR text into [`Module`]. A form it does not know is an
//! error naming the line, never a guess.

use crate::ir::{
    Block, Call, Declaration, Function, GepExpr, Global, Instr, Module, Ty, Typed, Val,
};
use crate::lex::{tokens, Token};

type Parsed<T> = Result<T, String>;

/// A cursor over the tokens of one line.
struct Cursor {
    tokens: Vec<Token>,
    at: usize,
}

/// Words that decorate an instruction or a signature without changing its meaning here.
const NOISE: &[&str] = &[
    "inbounds",
    "nsw",
    "nuw",
    "exact",
    "tail",
    "musttail",
    "notail",
    "fastcc",
    "preserve_mostcc",
    "ccc",
    "internal",
    "private",
    "unnamed_addr",
    "local_unnamed_addr",
    "dso_local",
    "noundef",
    "nonnull",
    "zeroext",
    "signext",
    "noalias",
    "nocapture",
    "readonly",
    "readnone",
    "cold",
    "noinline",
    "nounwind",
    "noreturn",
    "external",
    "weak",
    "linkonce_odr",
    "hidden",
    "volatile",
    "fast",
    "nnan",
    "ninf",
    "nsz",
    "arcp",
    "contract",
    "afn",
    "reassoc",
    "returned",
    "immarg",
    "writeonly",
    "willreturn",
    "disjoint",
    "nneg",
    "samesign",
    "allocptr",
    "mustprogress",
];

impl Cursor {
    fn new(line: &str) -> Parsed<Self> {
        Ok(Self {
            tokens: tokens(line)?,
            at: 0,
        })
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn bump(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn done(&self) -> bool {
        self.at >= self.tokens.len()
    }

    fn eat(&mut self, punct: char) -> bool {
        let hit = self.peek() == Some(&Token::Punct(punct));
        self.at += usize::from(hit);
        hit
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let hit = matches!(self.peek(), Some(Token::Word(found)) if found == word);
        self.at += usize::from(hit);
        hit
    }

    fn expect(&mut self, punct: char) -> Parsed<()> {
        if self.eat(punct) {
            Ok(())
        } else {
            Err(format!("expected `{punct}` at {:?}", self.peek()))
        }
    }

    fn word(&mut self) -> Parsed<String> {
        match self.bump() {
            Some(Token::Word(word)) => Ok(word),
            other => Err(format!("expected a word, found {other:?}")),
        }
    }

    fn local(&mut self) -> Parsed<String> {
        match self.bump() {
            Some(Token::Local(name)) => Ok(name),
            other => Err(format!("expected a local, found {other:?}")),
        }
    }

    /// Skip attribute words, parameter attributes with an argument, and `#n` / `!n` references.
    fn noise(&mut self) {
        loop {
            let skip = match self.peek() {
                Some(Token::Word(word)) => {
                    NOISE.contains(&word.as_str()) || word.starts_with('#') || word.starts_with('!')
                }
                _ => false,
            };
            if !skip {
                return;
            }
            self.at += 1;
        }
    }

    fn label(&mut self) -> Parsed<String> {
        if !self.eat_word("label") {
            return Err(format!("expected `label`, found {:?}", self.peek()));
        }
        self.local()
    }
}

fn int_type(word: &str) -> Option<Ty> {
    word.strip_prefix('i')?.parse().ok().map(Ty::Int)
}

fn base_type(cursor: &mut Cursor) -> Parsed<Ty> {
    match cursor.bump() {
        Some(Token::Punct('[')) => array_type(cursor),
        Some(Token::Punct('{')) => struct_type(cursor),
        Some(Token::Local(name)) => Ok(Ty::Named(name)),
        Some(Token::Word(word)) => match word.as_str() {
            "void" => Ok(Ty::Void),
            "half" => Ok(Ty::Half),
            "float" => Ok(Ty::F32),
            "double" => Ok(Ty::F64),
            "ptr" => Ok(Ty::Ptr),
            _ => int_type(&word).ok_or(format!("unknown type `{word}`")),
        },
        other => Err(format!("expected a type, found {other:?}")),
    }
}

fn array_type(cursor: &mut Cursor) -> Parsed<Ty> {
    let count = match cursor.bump() {
        Some(Token::Number(text)) => text.parse::<u64>().map_err(|e| e.to_string())?,
        other => return Err(format!("expected an array length, found {other:?}")),
    };
    if !cursor.eat_word("x") {
        return Err("expected `x` in an array type".to_string());
    }
    let element = ty(cursor)?;
    cursor.expect(']')?;
    Ok(Ty::Array(count, Box::new(element)))
}

fn struct_type(cursor: &mut Cursor) -> Parsed<Ty> {
    let mut fields = Vec::new();
    while !cursor.eat('}') {
        fields.push(ty(cursor)?);
        let _ = cursor.eat(',');
    }
    Ok(Ty::Struct(fields))
}

/// Skip a parenthesised parameter list of a function type.
fn skip_parens(cursor: &mut Cursor) {
    let mut depth = 1;
    while depth > 0 && !cursor.done() {
        match cursor.bump() {
            Some(Token::Punct('(')) => depth += 1,
            Some(Token::Punct(')')) => depth -= 1,
            _ => {}
        }
    }
}

/// A type. A function type is only ever seen behind a pointer, so it is one.
fn ty(cursor: &mut Cursor) -> Parsed<Ty> {
    let mut parsed = base_type(cursor)?;
    loop {
        if cursor.eat('*') {
            parsed = Ty::Ptr;
        } else if cursor.peek() == Some(&Token::Punct('(')) && function_type_follows(cursor) {
            cursor.at += 1;
            skip_parens(cursor);
        } else {
            return Ok(parsed);
        }
    }
}

/// Whether the `(` at the cursor opens a function type: its list closes on `)*`.
fn function_type_follows(cursor: &Cursor) -> bool {
    let mut depth = 0;
    for (offset, token) in cursor.tokens.iter().enumerate().skip(cursor.at) {
        match token {
            Token::Punct('(') => depth += 1,
            Token::Punct(')') => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return cursor.tokens.get(offset + 1) == Some(&Token::Punct('*'));
        }
    }
    false
}

fn number(text: &str, of: &Ty) -> Parsed<Val> {
    if matches!(of, Ty::F32 | Ty::F64) {
        return float(text).map(Val::Float);
    }
    text.parse::<i128>()
        .map(Val::Int)
        .map_err(|e| format!("`{text}`: {e}"))
}

/// A float as the compiler prints it: decimal, or the hexadecimal bits of the double.
fn float(text: &str) -> Parsed<f64> {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16)
            .map(f64::from_bits)
            .map_err(|e| format!("`{text}`: {e}")),
        None => text.parse::<f64>().map_err(|e| format!("`{text}`: {e}")),
    }
}

fn value(cursor: &mut Cursor, of: &Ty) -> Parsed<Val> {
    match cursor.bump() {
        Some(Token::Local(name)) => Ok(Val::Local(name)),
        Some(Token::Global(name)) => Ok(Val::Global(name)),
        Some(Token::Number(text)) => number(&text, of),
        Some(Token::Bytes(bytes)) => Ok(Val::Bytes(bytes)),
        Some(Token::Punct('{')) => aggregate(cursor, '}'),
        Some(Token::Punct('[')) => aggregate(cursor, ']'),
        Some(Token::Word(word)) => constant(cursor, &word),
        other => Err(format!("expected a value, found {other:?}")),
    }
}

fn aggregate(cursor: &mut Cursor, close: char) -> Parsed<Val> {
    let mut items = Vec::new();
    while !cursor.eat(close) {
        items.push(typed(cursor)?);
        let _ = cursor.eat(',');
    }
    Ok(Val::Agg(items))
}

fn constant(cursor: &mut Cursor, word: &str) -> Parsed<Val> {
    match word {
        "true" => Ok(Val::Int(1)),
        "false" => Ok(Val::Int(0)),
        "null" | "zeroinitializer" | "undef" | "poison" => Ok(Val::Zero),
        "bitcast" | "ptrtoint" | "inttoptr" => {
            cursor.expect('(')?;
            let inner = typed(cursor)?;
            if !cursor.eat_word("to") {
                return Err(format!("expected `to` in a constant {word}"));
            }
            drop(ty(cursor)?);
            cursor.expect(')')?;
            Ok(Val::Cast(Box::new(inner.val)))
        }
        "getelementptr" => {
            cursor.noise();
            cursor.expect('(')?;
            let expr = gep(cursor)?;
            cursor.expect(')')?;
            Ok(Val::Gep(Box::new(expr)))
        }
        other => Err(format!("unknown constant `{other}`")),
    }
}

fn typed(cursor: &mut Cursor) -> Parsed<Typed> {
    let ty = ty(cursor)?;
    cursor.noise();
    let val = value(cursor, &ty)?;
    Ok(Typed { ty, val })
}

/// `<base>, <ptr type> <ptr>, <index>...`
fn gep(cursor: &mut Cursor) -> Parsed<GepExpr> {
    let base = ty(cursor)?;
    cursor.expect(',')?;
    let ptr = typed(cursor)?.val;
    let mut indices = Vec::new();
    while cursor.eat(',') {
        indices.push(typed(cursor)?);
    }
    Ok(GepExpr { base, ptr, indices })
}

fn arguments(cursor: &mut Cursor) -> Parsed<Vec<Typed>> {
    cursor.expect('(')?;
    let mut args = Vec::new();
    while !cursor.eat(')') {
        args.push(typed(cursor)?);
        let _ = cursor.eat(',');
    }
    Ok(args)
}

/// The fixed-parameter count of an explicit variadic signature `(a, b, ...)`.
fn variadic_signature(cursor: &mut Cursor) -> Parsed<Option<usize>> {
    if !cursor.eat('(') {
        return Ok(None);
    }
    let mut fixed = 0;
    let mut variadic = false;
    while !cursor.eat(')') {
        if cursor.peek() == Some(&Token::Ellipsis) {
            cursor.at += 1;
            variadic = true;
        } else {
            drop(ty(cursor)?);
            cursor.noise();
            fixed += 1;
        }
        let _ = cursor.eat(',');
    }
    Ok(variadic.then_some(fixed))
}

fn call(cursor: &mut Cursor) -> Parsed<Call> {
    cursor.noise();
    let ret = ty(cursor)?;
    let fixed = variadic_signature(cursor)?;
    let callee = value(cursor, &Ty::Ptr)?;
    let args = arguments(cursor)?;
    Ok(Call {
        ret,
        callee,
        args,
        fixed,
    })
}

const CASTS: &[&str] = &[
    "bitcast", "zext", "sext", "trunc", "ptrtoint", "inttoptr", "sitofp", "uitofp", "fptosi",
    "fptoui", "fpext", "fptrunc",
];
const BINARY: &[&str] = &[
    "add", "sub", "mul", "sdiv", "udiv", "srem", "urem", "and", "or", "xor", "shl", "lshr", "ashr",
    "fadd", "fsub", "fmul", "fdiv", "frem",
];

fn two_operands(cursor: &mut Cursor) -> Parsed<(Ty, Val, Val)> {
    cursor.noise();
    let left = typed(cursor)?;
    cursor.expect(',')?;
    let right = value(cursor, &left.ty)?;
    Ok((left.ty, left.val, right))
}

fn phi(cursor: &mut Cursor, dst: String) -> Parsed<Instr> {
    let ty = ty(cursor)?;
    let mut incoming = Vec::new();
    while cursor.eat('[') {
        let from = value(cursor, &ty)?;
        cursor.expect(',')?;
        incoming.push((from, cursor.local()?));
        cursor.expect(']')?;
        let _ = cursor.eat(',');
    }
    Ok(Instr::Phi { dst, ty, incoming })
}

fn select(cursor: &mut Cursor, dst: String) -> Parsed<Instr> {
    let cond = typed(cursor)?.val;
    cursor.expect(',')?;
    let then = typed(cursor)?;
    cursor.expect(',')?;
    let otherwise = typed(cursor)?.val;
    Ok(Instr::Select {
        dst,
        cond,
        ty: then.ty,
        then: then.val,
        otherwise,
    })
}

fn cast(cursor: &mut Cursor, dst: String, op: &str) -> Parsed<Instr> {
    let value = typed(cursor)?;
    if !cursor.eat_word("to") {
        return Err(format!("expected `to` in {op}"));
    }
    Ok(Instr::Cast {
        dst,
        op: op.to_string(),
        value,
        to: ty(cursor)?,
    })
}

fn extract(cursor: &mut Cursor, dst: String) -> Parsed<Instr> {
    let aggregate = typed(cursor)?.val;
    cursor.expect(',')?;
    Ok(Instr::Extract {
        dst,
        aggregate,
        index: field_index(cursor)?,
    })
}

fn insert(cursor: &mut Cursor, dst: String) -> Parsed<Instr> {
    let aggregate = typed(cursor)?.val;
    cursor.expect(',')?;
    let value = typed(cursor)?;
    cursor.expect(',')?;
    Ok(Instr::Insert {
        dst,
        aggregate,
        index: field_index(cursor)?,
        value,
    })
}

fn field_index(cursor: &mut Cursor) -> Parsed<u32> {
    match cursor.bump() {
        Some(Token::Number(text)) => text.parse().map_err(|e| format!("`{text}`: {e}")),
        other => Err(format!("expected a field index, found {other:?}")),
    }
}

/// An instruction that defines `dst`.
fn definition(cursor: &mut Cursor, dst: String) -> Parsed<Instr> {
    cursor.noise();
    let op = cursor.word()?;
    match op.as_str() {
        "alloca" => Ok(Instr::Alloca {
            dst,
            ty: ty(cursor)?,
            local: false,
        }),
        "load" => {
            cursor.noise();
            let ty = ty(cursor)?;
            cursor.expect(',')?;
            Ok(Instr::Load {
                dst,
                ty,
                ptr: typed(cursor)?.val,
            })
        }
        "getelementptr" => {
            cursor.noise();
            Ok(Instr::Gep {
                dst,
                expr: gep(cursor)?,
            })
        }
        "icmp" | "fcmp" => {
            cursor.noise();
            let pred = cursor.word()?;
            let (ty, left, right) = two_operands(cursor)?;
            Ok(Instr::Compare {
                dst,
                float: op == "fcmp",
                pred,
                ty,
                left,
                right,
            })
        }
        "fneg" => {
            let value = typed(cursor)?;
            Ok(Instr::Negate { dst, value })
        }
        "phi" => phi(cursor, dst),
        "select" => select(cursor, dst),
        "call" => Ok(Instr::Call {
            dst: Some(dst),
            call: call(cursor)?,
        }),
        "extractvalue" => extract(cursor, dst),
        "insertvalue" => insert(cursor, dst),
        _ if CASTS.contains(&op.as_str()) => cast(cursor, dst, &op),
        _ if BINARY.contains(&op.as_str()) => {
            let (ty, left, right) = two_operands(cursor)?;
            Ok(Instr::Binary {
                dst,
                op,
                ty,
                left,
                right,
            })
        }
        _ => Err(format!("unknown instruction `{op}`")),
    }
}

fn branch(cursor: &mut Cursor) -> Parsed<Instr> {
    if matches!(cursor.peek(), Some(Token::Word(word)) if word == "label") {
        return Ok(Instr::Jump(cursor.label()?));
    }
    let cond = typed(cursor)?.val;
    cursor.expect(',')?;
    let then = cursor.label()?;
    cursor.expect(',')?;
    Ok(Instr::Branch {
        cond,
        then,
        otherwise: cursor.label()?,
    })
}

fn switch(cursor: &mut Cursor) -> Parsed<Instr> {
    let value = typed(cursor)?;
    cursor.expect(',')?;
    let default = cursor.label()?;
    cursor.expect('[')?;
    let mut cases = Vec::new();
    while !cursor.eat(']') {
        let case = typed(cursor)?;
        cursor.expect(',')?;
        match case.val {
            Val::Int(number) => cases.push((number, cursor.label()?)),
            other => return Err(format!("a switch case must be an integer, found {other:?}")),
        }
    }
    Ok(Instr::Switch {
        value,
        default,
        cases,
    })
}

fn effect(cursor: &mut Cursor) -> Parsed<Instr> {
    cursor.noise();
    let op = cursor.word()?;
    match op.as_str() {
        "store" => {
            cursor.noise();
            let value = typed(cursor)?;
            cursor.expect(',')?;
            Ok(Instr::Store {
                value,
                ptr: typed(cursor)?.val,
            })
        }
        "call" => Ok(Instr::Call {
            dst: None,
            call: call(cursor)?,
        }),
        "ret" if cursor.eat_word("void") => Ok(Instr::Ret(None)),
        "ret" => Ok(Instr::Ret(Some(typed(cursor)?))),
        "br" => branch(cursor),
        "switch" => switch(cursor),
        "unreachable" => Ok(Instr::Unreachable),
        _ => Err(format!("unknown instruction `{op}`")),
    }
}

fn instruction(line: &str) -> Parsed<Instr> {
    let mut cursor = Cursor::new(line)?;
    if let (Some(Token::Local(dst)), Some(Token::Punct('='))) =
        (cursor.tokens.first().cloned(), cursor.tokens.get(1))
    {
        cursor.at = 2;
        return definition(&mut cursor, dst);
    }
    effect(&mut cursor)
}

/// A function's name, return type, named parameters and whether it is variadic.
type Signature = (String, Ty, Vec<(Ty, String)>, bool);

/// `[linkage] <ret> @name(<params>)`, shared by `define` and `declare`.
fn signature(cursor: &mut Cursor) -> Parsed<Signature> {
    cursor.noise();
    let ret = ty(cursor)?;
    cursor.noise();
    let name = match cursor.bump() {
        Some(Token::Global(name)) => name,
        other => return Err(format!("expected a function name, found {other:?}")),
    };
    cursor.expect('(')?;
    let (mut params, mut variadic) = (Vec::new(), false);
    while !cursor.eat(')') {
        if cursor.peek() == Some(&Token::Ellipsis) {
            cursor.at += 1;
            variadic = true;
        } else {
            let ty = ty(cursor)?;
            cursor.noise();
            let name = match cursor.peek() {
                Some(Token::Local(name)) => name.clone(),
                _ => String::new(),
            };
            cursor.at += usize::from(!name.is_empty());
            params.push((ty, name));
        }
        let _ = cursor.eat(',');
    }
    Ok((name, ret, params, variadic))
}

fn global(line: &str, name: String) -> Parsed<Global> {
    let mut cursor = Cursor::new(line)?;
    cursor.at = 2;
    let external = matches!(cursor.peek(), Some(Token::Word(word)) if word == "external");
    cursor.noise();
    if !(cursor.eat_word("global") || cursor.eat_word("constant")) {
        return Err(format!(
            "expected `global` or `constant`, found {:?}",
            cursor.peek()
        ));
    }
    let ty = ty(&mut cursor)?;
    let init = if external || cursor.done() || cursor.peek() == Some(&Token::Punct(',')) {
        None
    } else {
        Some(value(&mut cursor, &ty)?)
    };
    let align = match (cursor.eat(','), cursor.eat_word("align"), cursor.bump()) {
        (true, true, Some(Token::Number(text))) => text
            .parse()
            .map_err(|e| format!("global alignment `{text}` is not a number: {e}"))?,
        _ => 1,
    };
    Ok(Global {
        name,
        ty,
        init,
        align,
    })
}

/// The body lines of a function, up to its closing brace.
fn blocks<'a>(lines: &mut impl Iterator<Item = (usize, &'a str)>) -> Result<Vec<Block>, String> {
    let mut out: Vec<Block> = Vec::new();
    for (number, line) in lines {
        let text = line.trim();
        if text == "}" {
            return Ok(out);
        }
        if text.is_empty() || text.starts_with(';') {
            continue;
        }
        if let Some(label) = text.strip_suffix(':').filter(|label| !label.contains(' ')) {
            out.push(Block {
                label: label.to_string(),
                instrs: Vec::new(),
            });
            continue;
        }
        let instr = instruction(text).map_err(|e| format!("line {}: {e}: `{text}`", number + 1))?;
        match out.last_mut() {
            // What follows a terminator is an unnamed block nothing reaches.
            Some(block) if block.instrs.last().is_some_and(Instr::ends_block) => {}
            Some(block) => block.instrs.push(instr),
            None => out.push(Block {
                label: "entry".to_string(),
                instrs: vec![instr],
            }),
        }
    }
    Err("a function body does not close".to_string())
}

fn top_level<'a>(
    module: &mut Module,
    line: &str,
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
) -> Parsed<()> {
    let mut cursor = Cursor::new(line)?;
    match cursor.bump() {
        Some(Token::Word(word)) if word == "define" => {
            let (name, ret, params, _) = signature(&mut cursor)?;
            let outlined = line.contains(" noinline ");
            module.functions.push(Function {
                name,
                ret,
                params,
                blocks: blocks(lines)?,
                outlined,
                inlined: line.contains(" alwaysinline "),
            });
        }
        Some(Token::Word(word)) if word == "declare" => {
            let (name, ret, params, variadic) = signature(&mut cursor)?;
            let params = params.into_iter().map(|(ty, _)| ty).collect();
            module.declarations.push(Declaration {
                name,
                ret,
                params,
                variadic,
            });
        }
        Some(Token::Global(name)) => module.globals.push(global(line, name)?),
        Some(Token::Local(name)) => {
            cursor.expect('=')?;
            if !cursor.eat_word("type") {
                return Err("expected `type`".to_string());
            }
            module.types.push((name, ty(&mut cursor)?));
        }
        _ => {}
    }
    Ok(())
}

/// Parse a whole module.
pub(crate) fn module(text: &str) -> Parsed<Module> {
    let mut module = Module::default();
    let mut lines = text.lines().enumerate();
    while let Some((number, line)) = lines.next() {
        top_level(&mut module, line, &mut lines).map_err(|e| {
            if e.starts_with("line ") {
                e
            } else {
                format!("line {}: {e}: `{line}`", number + 1)
            }
        })?;
    }
    Ok(module)
}
