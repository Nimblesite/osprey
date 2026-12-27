//! [PROOF-COVERAGE-ANY-INPUT] Which functions a theorem settles for every
//! input. Only those raise the emitted IR score: a theorem that runs a
//! function on inputs somebody picked proves those runs and no others.
//!
//! The reader takes one shape and refuses the rest, so a doubt never counts:
//! `theorem t (x y : Int) (b : Bool) : run M.«f» [.int x, flag b, .int y] = r`.
//! Every argument is a variable of its own, no assumption narrows them (being
//! an `IsInt` is what a 64-bit argument is, so it narrows nothing), and the
//! run starts from an empty memory.

use crate::gates::Declaration;

/// The runs that start from an empty memory and take nothing but arguments.
const RUNS: [&str; 3] = ["run", "observe", "observeResult"];

/// What a theorem lets one argument be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Any integer.
    Int,
    /// `true` or `false`, which is every value of a one-bit argument only.
    Flag,
}

/// One function a theorem settles for every input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    /// The Lean module the theorem stands in.
    pub module: String,
    /// The theorem.
    pub theorem: String,
    /// Its Lean name, without the guillemets.
    pub name: String,
    /// What the theorem lets each argument be, in order.
    pub inputs: Vec<Input>,
}

impl Settled {
    /// Whether the inputs are all that parameters of these C or LLVM types can
    /// be given: an integer for each integer, a flag only for each flag.
    #[must_use]
    pub fn fits(&self, types: &[String]) -> bool {
        self.inputs.len() == types.len()
            && self
                .inputs
                .iter()
                .zip(types)
                .all(|(input, ty)| match kind(ty) {
                    Some(Input::Flag) => true,
                    Some(Input::Int) => *input == Input::Int,
                    None => false,
                })
    }
}

/// What a C parameter (`const bool on`) or an LLVM type (`i1`) can be given;
/// `None` for a pointer, a float or a type this reader does not know.
fn kind(ty: &str) -> Option<Input> {
    const INTEGERS: [&str; 17] = [
        "int", "long", "short", "char", "unsigned", "signed", "size_t", "ssize_t", "int64_t",
        "uint64_t", "int32_t", "uint32_t", "int8_t", "uint8_t", "i8", "i32", "i64",
    ];
    let words: Vec<&str> = ty.split_whitespace().collect();
    if ty.contains(['*', '[', '(']) {
        None
    } else if words.iter().any(|w| ["bool", "_Bool", "i1"].contains(w)) {
        Some(Input::Flag)
    } else {
        words
            .iter()
            .any(|w| INTEGERS.contains(w))
            .then_some(Input::Int)
    }
}

/// The function `declaration` settles for every input, if it does.
pub(crate) fn settled(module: &str, declaration: &Declaration) -> Option<Settled> {
    if declaration.kind != "theorem" {
        return None;
    }
    // A statement may break its line anywhere, so one space stands for any.
    let written = until(&declaration.text, ":=")?;
    let statement = written.split_whitespace().collect::<Vec<_>>().join(" ");
    let (_, named) = statement.split_once("theorem ")?;
    let after_name = named.trim_start().strip_prefix(declaration.name.as_str())?;
    let (binders, conclusion) = after_name.split_at(top_level(after_name, ":")?);
    let variables = variables(binders)?;
    let (left, right) = conclusion
        .get(1..)?
        .split_at(top_level(conclusion.get(1..)?, " = ")?);
    if ["∧", "∨", "→", "↔", "«", ".error"]
        .iter()
        .any(|sign| right.contains(sign))
    {
        return None;
    }
    let (run, rest) = left.split_once('«')?;
    let (name, arguments) = rest.split_once('»')?;
    let mut words = run.split_whitespace();
    if !RUNS.contains(&words.next()?) || !words.next()?.ends_with('.') || words.next().is_some() {
        return None;
    }
    Some(Settled {
        module: module.to_owned(),
        theorem: declaration.name.clone(),
        name: name.to_owned(),
        inputs: inputs(arguments.trim(), &variables)?,
    })
}

/// The variables of a theorem's binders, or `None` when one of them assumes
/// anything or ranges over less than every integer or both flags.
fn variables(binders: &str) -> Option<Vec<(String, Input)>> {
    let mut found = Vec::new();
    let mut rest = binders.trim();
    while !rest.is_empty() {
        let close = if rest.starts_with('(') { ')' } else { '}' };
        let inner = rest.strip_prefix(['(', '{'])?;
        let (group, after) = inner.split_once(close)?;
        let (names, ty) = group.split_once(':')?;
        match ty.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["Int"] => found.extend(names.split_whitespace().map(|n| (n.to_owned(), Input::Int))),
            ["Bool"] => found.extend(
                names
                    .split_whitespace()
                    .map(|n| (n.to_owned(), Input::Flag)),
            ),
            ["IsInt", _] => {}
            _ => return None,
        }
        rest = after.trim_start();
    }
    Some(found)
}

/// Each argument as a variable of its own.
fn inputs(arguments: &str, variables: &[(String, Input)]) -> Option<Vec<Input>> {
    let listed = arguments
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'));
    let each: Vec<&str> = match listed {
        Some(list) if list.trim().is_empty() => Vec::new(),
        Some(list) => list.split(',').map(str::trim).collect(),
        None => arguments.split_whitespace().collect(),
    };
    let mut used: Vec<&str> = Vec::new();
    each.into_iter()
        .map(|argument| {
            let (tag, name) = match argument.split_once(' ') {
                Some((tag, name)) => (tag, name.trim()),
                None => ("", argument),
            };
            let (_, input) = variables.iter().find(|(known, _)| known == name)?;
            let wrapped = match input {
                Input::Int => tag == ".int" || (listed.is_none() && tag.is_empty()),
                Input::Flag => tag == "flag" || tag == "flagArg",
            };
            if !wrapped || used.contains(&name) {
                return None;
            }
            used.push(name);
            Some(*input)
        })
        .collect()
}

fn until<'a>(text: &'a str, sign: &str) -> Option<&'a str> {
    text.get(..top_level(text, sign)?)
}

/// Where `sign` first stands outside every bracket and guillemet.
fn top_level(text: &str, sign: &str) -> Option<usize> {
    let mut depth = 0_i32;
    for (at, c) in text.char_indices() {
        if depth == 0 && text.get(at..).is_some_and(|rest| rest.starts_with(sign)) {
            return Some(at);
        }
        match c {
            '(' | '[' | '{' | '«' => depth = depth.saturating_add(1),
            ')' | ']' | '}' | '»' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}
