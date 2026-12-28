//! [PROOF-COVERAGE-BROKEN] The breaks of one compiled function, made in its LLVM
//! IR: another answer everywhere, another answer at a single input, and each
//! thing it does to memory left out. A theorem that says something about the
//! function is false for at least one of them, and a function counts only when
//! every one of them is noticed.

use crate::answers;
use crate::breaks::useless::{self, always, ignores, same_as, NOTHING};
use crate::breaks::{POINTS, TOGETHER};
use crate::compiled;
use crate::crosscheck;
use crate::evidence;
use crate::gates::Gate;
use crate::ir_text::symbols;
use crate::release::Release;
use std::fmt::Write as _;
use std::path::Path;

/// The end of a 32-bit integer: inside most limits, and hardly ever right.
const MOST: &str = "2147483647";

/// One broken copy of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    /// What was done to it: `everywhere`, `at-5` or `without-2`.
    pub name: String,
    /// The function, broken.
    pub text: String,
}

/// Every break of the function `name` of the module `ir`.
///
/// # Errors
/// When the module defines no such function.
pub fn of(ir: &str, name: &str) -> Result<Vec<Break>, String> {
    let whole = function(ir, name).ok_or_else(|| format!("the IR defines no function {name}"))?;
    let mut found = Vec::new();
    if let Some((answer, parameters)) = signature(&whole, name) {
        if let Some(broken) = answers(&whole, &answer, None) {
            found.push(Break {
                name: "everywhere".to_owned(),
                text: broken,
            });
        }
        for point in number(&parameters)
            .into_iter()
            .flat_map(|n| POINTS.map(|p| (n.clone(), p)))
        {
            let ((ty, value), at) = point;
            if let Some(text) = answers(&whole, &answer, Some(&format!("{ty} {value}, {at}"))) {
                found.push(Break {
                    name: format!("at-{at}"),
                    text,
                });
            }
        }
        if !is_constant(&whole, &answer) {
            found.extend(made_useless(&whole, &answer, &parameters, false));
        }
        found.extend(ignoring(&whole, &parameters));
        if answer == "void" && whole.lines().any(is_effect) {
            found.push(Break {
                name: NOTHING.to_owned(),
                text: without(&whole, |_| true),
            });
        }
    }
    let effects = whole.lines().filter(|l| is_effect(l)).count();
    found.extend((0..effects).map(|n| Break {
        name: format!("without-{}", n.saturating_add(1)),
        text: without(&whole, |this| this == n),
    }));
    Ok(found)
}

/// The text of the function `name`, from `define` to its closing brace.
fn function(ir: &str, name: &str) -> Option<String> {
    let mut all = symbols(ir).into_iter();
    all.find(|(symbol, text)| symbol == name && text.starts_with("define "))
        .map(|(_, text)| text)
}

/// The type a function answers with, and its parameters as `(type, name)`.
fn signature(whole: &str, name: &str) -> Option<(String, Vec<(String, String)>)> {
    let line = whole.lines().next()?;
    let at = [format!("@{name}("), format!("@\"{name}\"(")];
    let (before, after) = at.iter().find_map(|n| line.split_once(n.as_str()))?;
    let answer = before.split_whitespace().next_back()?.to_owned();
    let mut depth = 0_i32;
    let end = after.find(|c: char| {
        depth = match c {
            '(' => depth.saturating_add(1),
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        depth < 0
    })?;
    let parameters = after
        .get(..end)?
        .split(", ")
        .filter_map(|p| {
            let mut words = p.split_whitespace();
            Some((words.next()?.to_owned(), words.next_back()?.to_owned()))
        })
        .collect();
    Some((answer, parameters))
}

/// The first parameter that is a number of more than one bit.
fn number(parameters: &[(String, String)]) -> Option<(String, String)> {
    let is = |ty: &str| {
        ty != "i1"
            && ty
                .strip_prefix('i')
                .is_some_and(|n| n.parse::<u32>().is_ok())
    };
    parameters.iter().find(|(ty, _)| is(ty)).cloned()
}

/// The function with another answer, everywhere or only where the integers of
/// `only` are equal. Nothing for an answer that is no number and no pointer.
fn answers(whole: &str, ty: &str, only: Option<&str>) -> Option<String> {
    let other = |value: &str, at: usize| -> Option<(String, String)> {
        let name = format!("%osprey.other.{at}");
        if ty == "ptr" || ty.ends_with('*') {
            return Some((
                format!("  {name} = select i1 true, {ty} null, {ty} null\n"),
                name,
            ));
        }
        let made = if ty == "double" {
            format!("  {name} = fadd double {value}, 1.0\n")
        } else if ty
            .strip_prefix('i')
            .is_some_and(|n| n.parse::<u32>().is_ok())
        {
            let one = if ty == "i1" { "true" } else { "1" };
            format!("  {name} = xor {ty} {value}, {one}\n")
        } else {
            return None;
        };
        Some((made, name))
    };
    let mut text = String::new();
    for (at, line) in whole.lines().enumerate() {
        let Some(rest) = line.trim_start().strip_prefix(&format!("ret {ty} ")) else {
            text.push_str(&if at == 0 {
                unranged(line)
            } else {
                line.to_owned()
            });
            text.push('\n');
            continue;
        };
        let value = rest.split(',').next()?.trim();
        let (made, broken) = other(value, at)?;
        text.push_str(&made);
        if let Some(only) = only {
            let _written = write!(
                text,
                "  %osprey.only.{at} = icmp eq {only}\n  %osprey.answer.{at} = select i1 %osprey.only.{at}, {ty} {broken}, {ty} {value}\n  ret {ty} %osprey.answer.{at}\n"
            );
        } else {
            let _written = writeln!(text, "  ret {ty} {broken}");
        }
    }
    text.contains("osprey.").then_some(text)
}

/// The function without what its first line promises.
fn answered(whole: &str) -> String {
    let lines = whole.lines().enumerate();
    lines
        .map(|(at, line)| if at == 0 { unranged(line) } else { line.to_owned() } + "\n")
        .collect()
}

/// Whether the function gives one answer for whatever it is given.
fn is_constant(whole: &str, ty: &str) -> bool {
    let ret = format!("ret {ty} ");
    let mut answers = whole
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(&ret));
    let first = answers.next().unwrap_or("%");
    !first.starts_with('%') && answers.all(|one| one == first)
}

/// [PROOF-COVERAGE-USELESS] The function that always gives one answer, and the one that hands back a number it was given. A copy
/// that says nothing else than the function itself is no break.
fn made_useless(
    whole: &str,
    ty: &str,
    parameters: &[(String, String)],
    even_right: bool,
) -> Vec<Break> {
    let as_it_is = answered(whole);
    let is_number = |ty: &str| number(&[(ty.to_owned(), String::new())]).is_some();
    let mut wanted: Vec<(String, &str)> = match ty {
        "i1" => ["true", "false"].map(|v| (always(v), v)).to_vec(),
        "double" => vec![(always("0"), "0.0")],
        "ptr" => vec![(always("none"), "null")],
        "i32" | "i64" => ["0", MOST].map(|v| (always(v), v)).to_vec(),
        _ if is_number(ty) => vec![(always("0"), "0")],
        _ => Vec::new(),
    };
    let same = parameters
        .iter()
        .filter(|(of, _)| is_number(ty) && of == ty);
    wanted.extend(same.map(|(_, name)| (same_as(name.trim_start_matches('%')), name.as_str())));
    let all = wanted.into_iter().map(|(name, value)| Break {
        name,
        text: answering(whole, ty, value),
    });
    all.filter(|one| even_right || one.text != as_it_is)
        .collect()
}

/// The function that reads one of its numbers or flags as always the same, whatever the caller gives, for each one it reads.
fn ignoring(whole: &str, parameters: &[(String, String)]) -> Vec<Break> {
    let (first, body) = whole.split_once('\n').unwrap_or((whole, ""));
    let fixed = |ty: &str| match ty {
        "i1" => ["true", "false"].as_slice(),
        "double" => &["0.0"],
        "i32" | "i64" => &["0", MOST],
        _ if number(&[(ty.to_owned(), String::new())]).is_some() => &["0"],
        _ => &[],
    };
    let read = parameters
        .iter()
        .flat_map(|(ty, name)| fixed(ty).iter().map(move |value| (name, *value)));
    read.filter_map(|(name, value)| {
        let other = instead(body, name, value);
        (other != body).then(|| Break {
            name: ignores(name.trim_start_matches('%'), value),
            text: format!("{first}\n{other}"),
        })
    })
    .collect()
}

/// `body` with `value` wherever it reads `name`.
fn instead(body: &str, name: &str, value: &str) -> String {
    let mut parts = body.split(name);
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let goes_on = |c: char| c.is_alphanumeric() || ['_', '.', '$', '-'].contains(&c);
        text.push_str(if part.starts_with(goes_on) {
            name
        } else {
            value
        });
        text.push_str(part);
    }
    text
}

/// The function with `value` in place of every answer.
fn answering(whole: &str, ty: &str, value: &str) -> String {
    let ret = format!("ret {ty} ");
    let line = |(at, line): (usize, &str)| match line.trim_start().starts_with(&ret) {
        true => format!("  {ret}{value}\n"),
        false if at == 0 => unranged(line) + "\n",
        false => format!("{line}\n"),
    };
    whole.lines().enumerate().map(line).collect()
}

/// The first line of a function without what it promises about its answer: a
/// broken one keeps no such promise.
fn unranged(line: &str) -> String {
    let Some((before, after)) = line.split_once(" range(") else {
        return line.to_owned();
    };
    match after.split_once(") ") {
        Some((_, rest)) if !before.contains('@') => format!("{before} {rest}"),
        _ => line.to_owned(),
    }
}

/// Whether `line` does something other than work out a value.
fn is_effect(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix("tail ").unwrap_or(line);
    let says_nothing = ["lifetime.", "dbg.", "assume", "experimental.noalias"];
    line.starts_with("store ")
        || (line.starts_with("call void ")
            && !says_nothing
                .iter()
                .any(|w| line.contains(&format!("@llvm.{w}"))))
}

/// The function without each effect for whose number `gone` answers yes.
fn without(whole: &str, gone: impl Fn(usize) -> bool) -> String {
    let mut seen = 0_usize;
    whole
        .lines()
        .filter(|line| {
            let this = is_effect(line);
            let keep = !(this && gone(seen));
            seen = seen.saturating_add(usize::from(this));
            keep
        })
        .fold(String::new(), |text, line| text + line + "\n")
}

/// Writes every break of every function that a sound theorem of `gate` speaks of
/// to `out`, each in a folder of its own: the whole module broken, and `what`:
/// `function<TAB>its name in Lean<TAB>break`. A function whose proofs are refused
/// already, because it is not what ships or its module only declares what it
/// calls, needs no break.
///
/// # Errors
/// When the evidence is not from this run or a file cannot be written.
pub fn write(
    repo: &Path,
    gate: &Gate,
    release: &Release<'_>,
    out: &Path,
) -> Result<String, String> {
    let ir = evidence::read(repo, gate.ir())?;
    let mut spoken = Vec::new();
    for module in &gate.modules {
        for (_, code) in answers::lines(repo, crate::generated::stem(module), "about")? {
            spoken.extend(
                code.iter()
                    .filter_map(|c| Some(c.split_once('.')?.1.to_owned())),
            );
        }
    }
    spoken.sort();
    spoken.dedup();
    let mut broken = Vec::new();
    for name in spoken.iter().filter(|n| !is_number(n)) {
        let Some(symbol) = crosscheck::symbol(repo, gate, name)? else {
            continue;
        };
        if !release.ships(&gate.name, &symbol) || compiled::refusal(repo, gate, &symbol)?.is_some()
        {
            continue;
        }
        let whole = function(&ir, &symbol).ok_or_else(|| format!("{}: no {symbol}", gate.name))?;
        let at_once = signature(&whole, &symbol)
            .filter(|(answer, _)| is_constant(&whole, answer))
            .map(|(answer, given)| made_useless(&whole, &answer, &given, true));
        broken.push(Broken {
            alone: of(&ir, &symbol)?,
            at_once: at_once.unwrap_or_default(),
            name: format!("«{name}»"),
            symbol,
            whole,
        });
    }
    let alone = broken.iter().flat_map(|function| {
        let alone = |one: &Break| {
            let what = format!("{}\t{}\t{}\n", function.symbol, function.name, one.name);
            (what, ir.replacen(&function.whole, &one.text, 1))
        };
        function.alone.iter().map(alone)
    });
    let all: Vec<(String, String)> = alone.chain(together(&ir, &broken)).collect();
    for (at, (what, text)) in all.iter().enumerate() {
        let dir = out.join(at.saturating_add(1).to_string());
        let save = |file: &str, text: &str| {
            std::fs::write(dir.join(file), text).map_err(|e| format!("{}: {e}", dir.display()))
        };
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        save("shipped.ll", text)?;
        save("what", what)?;
    }
    Ok(format!("{}: {} breaks\n", gate.name, all.len()))
}

/// Every broken copy of one function.
struct Broken {
    symbol: String,
    /// Its name in Lean.
    name: String,
    /// Its text as it ships.
    whole: String,
    alone: Vec<Break>,
    /// More that are made only together with those of other functions: a function that gives one answer may be right to, so it is no
    /// break of that one alone.
    at_once: Vec<Break>,
}

impl Broken {
    fn ways(&self) -> impl Iterator<Item = &Break> {
        self.alone.iter().chain(&self.at_once)
    }
}

/// The module with several functions useless at once [PROOF-COVERAGE-TOGETHER], and what each such break is.
fn together(ir: &str, all: &[Broken]) -> Vec<(String, String)> {
    let names = all
        .iter()
        .map(|one| one.ways().map(|way| way.name.as_str()).collect());
    let ways: Vec<Vec<&str>> = names.collect();
    let made = useless::together(&ways).into_iter();
    made.map(|(how, its)| {
        let taken: Vec<(&Broken, &Break)> = its
            .into_iter()
            .filter_map(|(at, way)| {
                all.get(at)
                    .and_then(|one| Some((one, one.ways().nth(way)?)))
            })
            .collect();
        let broken: Vec<&str> = taken.iter().map(|(one, _)| one.name.as_str()).collect();
        let text = taken.iter().fold(ir.to_owned(), |text, (one, way)| {
            text.replacen(&one.whole, &way.text, 1)
        });
        (format!("{TOGETHER}\t{}\t{how}\n", broken.join(";")), text)
    })
    .collect()
}

/// `fn12`, as `ir_lean` numbers every function beside its name.
fn is_number(name: &str) -> bool {
    name.strip_prefix("fn")
        .is_some_and(|n| n.parse::<u32>().is_ok())
}
