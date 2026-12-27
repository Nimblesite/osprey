//! Writes the definitions as LLVM IR, and the Rust module that holds them.

use super::{Body, Def, Module, Op, Term, Ty};
use crate::refusal::{Code, Refusal};

/// The type the generated constants have, written into the module itself.
const HOLDER: &str = "\
/// One function of the generated IR at one width.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Generated {
    /// How many bits its words have.
    pub(crate) width: u32,
    /// Its name in the program, without the `@`.
    pub(crate) symbol: &'static str,
    /// The LLVM type it answers.
    pub(crate) result: &'static str,
    /// Its definition.
    pub(crate) ir: &'static str,
    /// The intrinsic it calls, declared.
    pub(crate) declares: Option<&'static str>,
    /// The generated functions it calls.
    pub(crate) calls: &'static [&'static [Self]],
}
";

/// The Rust module: a constant for each definition, with a function per width.
pub(super) fn rust(file: &str, module: &Module) -> Result<String, Refusal> {
    let mut out = format!(
        "// Generated from {file} by osprey-lean [MATH-CODE-LLVM]. Do not edit: change the Lean source.\n\n{HOLDER}"
    );
    for def in &module.defs {
        let doc = def.doc.replace('\n', "\n/// ");
        let name = constant(def);
        out += "\n/// ";
        out += &doc;
        out += "\npub(crate) const ";
        out += &name;
        out += ": &[Generated] = &[\n";
        for width in def.widths() {
            out.push_str(&entry(module, def, width)?);
        }
        out.push_str("];\n");
    }
    Ok(out)
}

/// `addSigned` is `ADD_SIGNED`.
fn constant(def: &Def) -> String {
    crate::rust_names::spelled(&def.name).to_uppercase()
}

fn entry(module: &Module, def: &Def, width: u32) -> Result<String, Refusal> {
    let mut writer = Writer {
        module,
        def,
        width,
        text: String::new(),
        block: "entry".to_owned(),
        named: Vec::new(),
        registers: 0,
        branches: 0,
        declares: None,
        calls: Vec::new(),
    };
    writer.function()?;
    let declares = writer.declares.as_ref().map(|text| format!("{text:?}"));
    let declares = declares.map_or_else(|| "None".to_owned(), |text| format!("Some({text})"));
    Ok(format!(
        "    Generated {{\n        width: {width},\n        symbol: {:?},\n        result: {:?},\n        ir: {:?},\n        declares: {declares},\n        calls: &[{}],\n    }},\n",
        symbol(module, def, width),
        results(def, width),
        writer.text,
        writer.calls.join(", "),
    ))
}

fn symbol(module: &Module, def: &Def, width: u32) -> String {
    format!("osp.{}.{}.i{width}", module.name, def.name)
}

fn llvm(ty: Ty, width: u32) -> String {
    match ty {
        Ty::Word => format!("i{width}"),
        Ty::Bool => "i1".to_owned(),
    }
}

fn results(def: &Def, width: u32) -> String {
    let fields: Vec<String> = def.results.iter().map(|ty| llvm(*ty, width)).collect();
    match fields.as_slice() {
        [one] => one.clone(),
        _ => format!("{{ {} }}", fields.join(", ")),
    }
}

struct Writer<'a> {
    module: &'a Module,
    def: &'a Def,
    width: u32,
    text: String,
    /// The block being written.
    block: String,
    /// The operand each `let` in scope stands for.
    named: Vec<(String, String)>,
    registers: usize,
    branches: usize,
    declares: Option<String>,
    calls: Vec<String>,
}

/// Where a branch ends and the answers it ends with.
type Leaf = (String, Vec<String>);

impl Writer<'_> {
    fn line(&mut self, text: &str) {
        self.text.push_str("  ");
        self.text.push_str(text);
        self.text.push('\n');
    }

    /// Name what `instruction` answers. No parameter can be called `rN.`-anything, so the names never meet.
    fn register(&mut self, instruction: &str) -> String {
        let name = format!("%r.{}", self.registers);
        self.registers += 1;
        self.line(&format!("{name} = {instruction}"));
        name
    }

    fn function(&mut self) -> Result<(), Refusal> {
        let (def, width) = (self.def, self.width);
        let params: Vec<String> = def
            .params
            .iter()
            .map(|(name, ty)| format!("{} %{name}", llvm(*ty, width)))
            .collect();
        let kind = if def.outlined {
            "noinline cold"
        } else {
            "alwaysinline"
        };
        let result = results(def, width);
        let name = symbol(self.module, def, width);
        self.text = format!(
            "define internal {result} @{name}({}) {kind} {{\nentry:\n",
            params.join(", ")
        );
        if let Body::Checked(intrinsic, left, right) = &def.body {
            self.checked(intrinsic, left, right)?;
        } else {
            let mut leaves = Vec::new();
            self.body(&def.body, &mut leaves)?;
            let answers = self.joined(&leaves);
            self.answer(&answers);
        }
        self.text.push('}');
        Ok(())
    }

    /// The pair an intrinsic answers is the function's answer.
    fn checked(&mut self, intrinsic: &str, left: &Term, right: &Term) -> Result<(), Refusal> {
        let ty = llvm(Ty::Word, self.width);
        let name = format!("llvm.{intrinsic}.with.overflow.{ty}");
        self.declares = Some(format!("declare {{ {ty}, i1 }} @{name}({ty}, {ty})"));
        let (left, right) = (self.operand(left)?, self.operand(right)?);
        let pair = self.register(&format!(
            "call {{ {ty}, i1 }} @{name}({ty} {left}, {ty} {right})"
        ));
        self.line(&format!("ret {{ {ty}, i1 }} {pair}"));
        Ok(())
    }

    /// Write `body` from the current block; each of its ends is a leaf.
    fn body(&mut self, body: &Body, leaves: &mut Vec<Leaf>) -> Result<(), Refusal> {
        match body {
            Body::Checked(..) => Err(self.refused(
                Code::UnsupportedTerm,
                "an overflow test stands only in a definition that is one checked operation",
            )),
            Body::Values(values) => {
                let mut answers = Vec::with_capacity(values.len());
                for value in values {
                    answers.push(self.operand(value)?);
                }
                leaves.push((self.block.clone(), answers));
                Ok(())
            }
            Body::Let(name, value, rest) => {
                let value = self.operand(value)?;
                self.named.push((name.clone(), value));
                let written = self.body(rest, leaves);
                drop(self.named.pop());
                written
            }
            Body::If(test, yes, no) => {
                let test = self.operand(test)?;
                let number = self.branches;
                self.branches += 1;
                self.line(&format!(
                    "br i1 {test}, label %yes.{number}, label %no.{number}"
                ));
                for (side, body) in [("yes", yes), ("no", no)] {
                    self.start(format!("{side}.{number}"));
                    let before = leaves.len();
                    self.body(body, leaves)?;
                    if leaves.len() == before + 1 {
                        self.line("br label %done");
                    }
                }
                Ok(())
            }
        }
    }

    fn start(&mut self, label: String) {
        self.text += &label;
        self.text += ":\n";
        self.block = label;
    }

    /// The answers where every leaf meets.
    fn joined(&mut self, leaves: &[Leaf]) -> Vec<String> {
        if let [(_, answers)] = leaves {
            return answers.clone();
        }
        self.start("done".to_owned());
        let types = self.def.results.clone();
        let mut out = Vec::with_capacity(types.len());
        for (index, ty) in types.into_iter().enumerate() {
            let edges: Vec<(&str, &str)> = leaves
                .iter()
                .filter_map(|(block, answers)| Some((answers.get(index)?.as_str(), block.as_str())))
                .collect();
            let first = edges.first().map_or("", |(value, _)| *value);
            // A name bound before the branch needs no phi when every leaf answers it.
            if edges.iter().all(|(value, _)| *value == first) {
                out.push(first.to_owned());
                continue;
            }
            let list: Vec<String> = edges
                .iter()
                .map(|(value, block)| format!("[ {value}, %{block} ]"))
                .collect();
            let phi = format!("phi {} {}", llvm(ty, self.width), list.join(", "));
            out.push(self.register(&phi));
        }
        out
    }

    fn answer(&mut self, answers: &[String]) {
        let result = results(self.def, self.width);
        let types = self.def.results.clone();
        let [_, _, ..] = answers else {
            let only = answers.first().cloned().unwrap_or_default();
            return self.line(&format!("ret {result} {only}"));
        };
        let mut whole = "undef".to_owned();
        for (index, (answer, ty)) in answers.iter().zip(types).enumerate() {
            let field = llvm(ty, self.width);
            whole = self.register(&format!(
                "insertvalue {result} {whole}, {field} {answer}, {index}"
            ));
        }
        self.line(&format!("ret {result} {whole}"));
    }

    fn operand(&mut self, term: &Term) -> Result<String, Refusal> {
        match term {
            Term::Bool(value) => Ok(value.to_string()),
            Term::Int(value) => self.literal(*value),
            Term::Least => Ok(format!("-{}", 1_u64 << (self.width - 1))),
            Term::Name(name, _) => {
                let bound = self.named.iter().find(|(known, _)| known == name);
                Ok(bound.map_or_else(|| format!("%{name}"), |(_, value)| value.clone()))
            }
            Term::Binary(op, left, right) => {
                let (left, right) = (self.operand(left)?, self.operand(right)?);
                let ty = llvm(Ty::Word, self.width);
                let instruction = match op {
                    Op::Word(name) | Op::Test(name) => format!("{name} {ty} {left}, {right}"),
                    Op::Both => format!("and i1 {left}, {right}"),
                };
                Ok(self.register(&instruction))
            }
            Term::Call(index, arguments) => self.call(*index, arguments),
        }
    }

    fn call(&mut self, index: usize, arguments: &[Term]) -> Result<String, Refusal> {
        let module = self.module;
        let Some(callee) = module.defs.get(index) else {
            return Err(self.refused(Code::UnknownName, "it calls a definition that is gone"));
        };
        let mut list = Vec::with_capacity(arguments.len());
        for (argument, (_, ty)) in arguments.iter().zip(&callee.params) {
            let value = self.operand(argument)?;
            list.push(format!("{} {value}", llvm(*ty, self.width)));
        }
        let constant = constant(callee);
        if !self.calls.contains(&constant) {
            self.calls.push(constant);
        }
        Ok(self.register(&format!(
            "call {} @{}({})",
            results(callee, self.width),
            symbol(module, callee, self.width),
            list.join(", ")
        )))
    }

    /// A number the width can hold, as signed or as unsigned. Lean would cut a longer one off.
    fn literal(&self, value: i64) -> Result<String, Refusal> {
        let holds = self.width >= i64::BITS || {
            let half = 1_i64 << (self.width - 1);
            (-half..half * 2).contains(&value)
        };
        if holds {
            return Ok(value.to_string());
        }
        let message = format!("{value} is not a word of {} bits", self.width);
        Err(self.refused(Code::LiteralOutOfRange, &message))
    }

    fn refused(&self, code: Code, why: &str) -> Refusal {
        Refusal::at(code, (1, 0), format!("`{}`: {why}", self.def.name))
    }
}
