//! [PROOF-COVERAGE-BROKEN] The breaks of one compiled function, made in its LLVM
//! IR: another answer everywhere, another answer at a single input, and each
//! thing it does to memory left out. A theorem that says something about the
//! function is false for at least one of them, and a function counts only when
//! every one of them is noticed.

use crate::answers;
use crate::breaks::useless::{always, same_as};
use crate::breaks::POINTS;
use crate::compiled;
use crate::crosscheck;
use crate::evidence;
use crate::gates::Gate;
use crate::ir_text::symbols;
use crate::release::Release;
use std::fmt::Write as _;
use std::path::Path;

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
        found.extend(useless(&whole, &answer, &parameters));
    }
    let effects = whole.lines().filter(|l| is_effect(l)).count();
    found.extend((0..effects).map(|n| Break {
        name: format!("without-{}", n.saturating_add(1)),
        text: without(&whole, n),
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

/// [PROOF-COVERAGE-USELESS] The function that always gives one answer, and the one that hands back a number it was given. A
/// constant function has none, and a copy that says nothing else than the function itself is no break.
fn useless(whole: &str, ty: &str, parameters: &[(String, String)]) -> Vec<Break> {
    let lines = whole.lines().enumerate();
    let as_it_is: String = lines
        .map(|(at, line)| if at == 0 { unranged(line) } else { line.to_owned() } + "\n")
        .collect();
    let ret = format!("ret {ty} ");
    let mut answers = whole
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(&ret));
    let first = answers.next().unwrap_or_default();
    if !first.starts_with('%') && answers.all(|one| one == first) {
        return Vec::new();
    }
    let is_number = |ty: &str| number(&[(ty.to_owned(), String::new())]).is_some();
    let mut wanted: Vec<(String, &str)> = match ty {
        "i1" => ["true", "false"].map(|v| (always(v), v)).to_vec(),
        "double" => vec![(always("0"), "0.0")],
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
    all.filter(|one| one.text != as_it_is).collect()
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

fn without(whole: &str, effect: usize) -> String {
    let mut seen = 0_usize;
    whole
        .lines()
        .filter(|line| {
            let this = is_effect(line);
            let keep = !(this && seen == effect);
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
    let mut written = 0_usize;
    for name in spoken.iter().filter(|n| !is_number(n)) {
        let Some(symbol) = crosscheck::symbol(repo, gate, name)? else {
            continue;
        };
        if !release.ships(&gate.name, &symbol) || compiled::refusal(repo, gate, &symbol)?.is_some()
        {
            continue;
        }
        let whole = function(&ir, &symbol).ok_or_else(|| format!("{}: no {symbol}", gate.name))?;
        for one in of(&ir, &symbol)? {
            written = written.saturating_add(1);
            let dir = out.join(written.to_string());
            let save = |file: &str, text: &str| {
                std::fs::write(dir.join(file), text).map_err(|e| format!("{}: {e}", dir.display()))
            };
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            save("shipped.ll", &ir.replacen(&whole, &one.text, 1))?;
            save("what", &format!("{symbol}\t«{name}»\t{}\n", one.name))?;
        }
    }
    Ok(format!("{}: {written} breaks\n", gate.name))
}

/// `fn12`, as `ir_lean` numbers every function beside its name.
fn is_number(name: &str) -> bool {
    name.strip_prefix("fn")
        .is_some_and(|n| n.parse::<u32>().is_ok())
}
