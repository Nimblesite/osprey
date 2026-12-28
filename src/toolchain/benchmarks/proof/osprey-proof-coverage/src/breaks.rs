//! [PROOF-COVERAGE-BROKEN] A definition counts only when breaking it makes a
//! theorem about it false. Every run makes the breaks itself, from the source as
//! it is, so a definition that nobody thought of is broken like any other.
//!
//! `scripts/proof/source-proof-check.sh` compiles each broken copy and asks Lean which
//! statements it contradicts (`proof-guard/Breaks.lean`).

use crate::break_ir;
use crate::gates::Gate;
use crate::report::Function;
use crate::signatures::Counted;
use crate::{answers, evidence};
use records::Record;
use std::collections::BTreeMap;
use std::path::Path;
use trees::Tree;

mod records;
mod trees;
pub(crate) mod useless;

/// Where the answers are: `<Proofs>.txt`, `definition<TAB>break<TAB>answer<TAB>theorem<TAB>statement`.
pub const BREAK_DIR: &str = "target/proof/breaks";

/// The inputs at which one break changes only a single answer: two that a rule
/// often turns on, and an ordinary one that no proof of chosen inputs picks.
pub(crate) const POINTS: [u32; 3] = [5, ORDINARY, 1];

/// The type of memory, one number in each cell ([MATH-CODE-CELLS]).
const CELLS: &str = "Int64 → Int64";

/// The ordinary one.
const ORDINARY: u32 = 23456;

/// One broken copy of a Lean source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    /// The definition it breaks, without its namespace.
    pub definition: String,
    /// What it does: `everywhere`, or `at-5`.
    pub name: String,
    /// The whole file, broken.
    pub text: String,
}

/// One theorem that a break of a definition makes false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contradicted {
    /// The definition that was broken.
    pub definition: String,
    name: String,
    /// The theorem, with its namespace.
    pub theorem: String,
    /// What it says.
    pub statement: String,
}

impl Contradicted {
    /// Whether the break changed the answer for one ordinary input and no other:
    /// only a theorem about every input notices that.
    #[must_use]
    pub fn is_ordinary(&self) -> bool {
        is_ordinary(&self.name)
    }
}

fn is_ordinary(name: &str) -> bool {
    let ordinary = format!("at-{ORDINARY}");
    name.strip_prefix(&ordinary)
        .is_some_and(|part| part.is_empty() || part.starts_with('-'))
}

/// Every break of every definition in `lean`, whose comments are gone. `imported` is the text of the sources that it imports.
///
/// # Errors
/// When a definition is written in a way that this reader cannot break.
pub fn of(lean: &str, imported: &str) -> Result<Vec<Break>, String> {
    let mut found = Vec::new();
    let known: Vec<&str> = imported.lines().chain(lean.lines()).collect();
    let owned = Owned {
        records: records::of(&known),
        trees: trees::of(&known),
    };
    let lean = trees::unended(lean);
    let lines: Vec<&str> = lean.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let Some(rest) = definition(line) else {
            continue;
        };
        let length = lines
            .iter()
            .skip(at.saturating_add(1))
            .take_while(|l| l.is_empty() || l.starts_with(char::is_whitespace))
            .count();
        let end = at.saturating_add(length).saturating_add(1);
        let whole = lines.get(at..end).unwrap_or_default().join("\n");
        let name = rest.split_whitespace().next().unwrap_or_default();
        let broken = answers(&whole, &owned).ok_or_else(|| {
            format!(
                "this reader cannot break the definition {name}, so it would count unquestioned"
            )
        })?;
        for (how, text) in broken {
            let before = lines.get(..at).unwrap_or_default().join("\n");
            let after = lines.get(end..).unwrap_or_default().join("\n");
            found.push(Break {
                definition: name.to_owned(),
                name: how,
                text: format!("{before}\n{text}\n{after}\n"),
            });
        }
    }
    Ok(found)
}

/// The types that a source defines or imports.
struct Owned {
    records: Vec<Record>,
    trees: Vec<Tree>,
}

/// What follows `def` on a line that defines something, past an attribute.
fn definition(line: &str) -> Option<&str> {
    let line = match line.strip_prefix("@[") {
        Some(rest) => rest.split_once(']')?.1.trim_start(),
        None => line,
    };
    line.strip_prefix("partial ")
        .unwrap_or(line)
        .strip_prefix("def ")
}

/// Each break of one definition: another answer everywhere, and another answer
/// for a single value of its first number, and answers that make it useless. An answer of several parts is broken
/// in one part at a time.
fn answers(definition: &str, owned: &Owned) -> Option<Vec<(String, String)>> {
    let (header, body) = definition.split_once(":=")?;
    let (parameters, answer) = header.rsplit_once(':')?;
    let answer = answer.trim();
    let useless = useless::answers(parameters, answer, body, &owned.records);
    let broken = |change: &str| {
        format!("{header}:=\n  let whole : {answer} := (\n    {body}\n    )\n  {change}\n")
    };
    if !owned.trees.is_empty() {
        let changes = trees::answers(parameters, answer, &owned.trees)?;
        let whole = |(name, change): (String, String)| (name, broken(&change));
        return Some(changes.into_iter().chain(useless).map(whole).collect());
    }
    let records = &owned.records;
    let number = first_number(parameters)
        .map(str::to_owned)
        .or_else(|| records::first_number(parameters, records));
    let changes = match records.iter().find(|record| record.name == answer) {
        Some(record) => record.changes(parameters, body)?,
        None => others(answer)?,
    };
    let mut found = Vec::new();
    for (part, other) in changes {
        found.push((format!("everywhere{part}"), broken(&other)));
        let points = POINTS.iter().filter(|_| number.is_some());
        found.extend(points.map(|point| {
            let number = number.as_deref().unwrap_or_default();
            let change = format!("if {number} == {point} then {other} else whole");
            (format!("at-{point}{part}"), broken(&change))
        }));
    }
    found.extend(
        useless
            .into_iter()
            .map(|(name, change)| (name, broken(&change))),
    );
    Some(found)
}

/// Another value of the type `kind` than `name`.
fn other(kind: &str, name: &str) -> Option<String> {
    match kind {
        "Bool" => Some(format!("!{name}")),
        "Float" => Some(format!("{name} + 1.0")),
        CELLS => Some(format!("fun cell => {name} cell + 1")),
        _ => is_number(kind).then(|| format!("{name} + 1")),
    }
}

/// Whether a value of the type `kind` can be compared with a number.
fn is_number(kind: &str) -> bool {
    ["Int64", "UInt64", "Int", "Nat", "Float"].contains(&kind) || kind.starts_with("BitVec ")
}

/// Another answer for each part of an answer of this type, and how the part is
/// called: nothing for the first, `-2` for the second.
fn others(answer: &str) -> Option<Vec<(String, String)>> {
    let types: Vec<&str> = answer.split('×').map(str::trim).collect();
    let last = types.len().checked_sub(1)?;
    let part = |at: usize| match (at, last) {
        (_, 0) => "whole".to_owned(),
        _ => format!(
            "whole{}{}",
            ".2".repeat(at),
            if at < last { ".1" } else { "" }
        ),
    };
    let changed = |at: usize, name: &str| other(types.get(at)?, name);
    let one = |broken: usize| {
        let parts = (0..=last).map(|at| {
            let name = part(at);
            if at == broken {
                changed(at, &name)
            } else {
                Some(name)
            }
        });
        let all = parts.collect::<Option<Vec<_>>>()?.join(", ");
        let shown = if last == 0 { all } else { format!("({all})") };
        let place = broken.saturating_add(1);
        let label = if broken == 0 {
            String::new()
        } else {
            format!("-{place}")
        };
        Some((label, shown))
    };
    (0..=last).map(one).collect()
}

/// The first parameter that is a number: `a` of `(yes : Bool) (a b : Int64)`.
fn first_number(parameters: &str) -> Option<&str> {
    records::groups(parameters)
        .find(|(_, kind)| is_number(kind.trim()))
        .and_then(|(names, _)| names.split_whitespace().next())
}

/// What this run's breaks contradicted in the proof file `module`.
///
/// # Errors
/// When the breaks were not run, or were run for other code.
pub fn contradicted(repo: &Path, module: &str) -> Result<Vec<Contradicted>, String> {
    let file = format!("{BREAK_DIR}/{module}.txt");
    let text = evidence::read(repo, &file)
        .map_err(|e| format!("nobody broke what {module} is about in this run: {e}"))?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t').map(str::to_owned);
            let (definition, name) = (fields.next()?, fields.next()?);
            (fields.next()? == "false").then_some(())?;
            Some(Contradicted {
                definition,
                name,
                theorem: fields.next()?,
                statement: fields.next()?,
            })
        })
        .collect())
}

/// The same for a proof about a Lean source, without what a theorem with a hole
/// has noticed [PROOF-GUARD-HOLES]: nothing about the definition where it leaves
/// inputs out, and nothing about one that it does not name.
///
/// # Errors
/// When the run has not broken it, or has not asked which inputs it leaves out.
pub fn noticed(repo: &Path, module: &str) -> Result<Vec<Contradicted>, String> {
    let named = answers::lines(repo, module, "about")?;
    let holes = answers::holes(repo, module)?;
    let mut found = contradicted(repo, module)?;
    found.retain(|one| {
        let is = |full: &String| full.rsplit('.').next() == Some(&one.definition);
        let mut its = holes
            .iter()
            .filter(|hole| hole.theorem == one.theorem)
            .peekable();
        its.peek().is_none()
            || (named
                .iter()
                .any(|(theorem, code)| *theorem == one.theorem && code.iter().any(is))
                && !its.any(|hole| is(&hole.definition)))
    });
    Ok(found)
}

/// The same for a gate that proves compiled code, or nothing when no step of the
/// run breaks what it is about.
///
/// # Errors
/// When the answers are not from this run.
pub fn if_broken(repo: &Path, gate: &str) -> Result<Vec<Contradicted>, String> {
    if repo.join(format!("{BREAK_DIR}/{gate}.txt")).is_file() {
        contradicted(repo, gate)
    } else {
        Ok(Vec::new())
    }
}

/// Whether Lean could never work out what `theorem` says of broken code.
///
/// # Errors
/// When the answers are not from this run.
pub fn undecided(repo: &Path, module: &str, theorem: &str) -> Result<bool, String> {
    let text = evidence::read(repo, &format!("{BREAK_DIR}/{module}.txt"))?;
    let mut answers = text
        .lines()
        .map(|line| line.split('\t').skip(2).take(2).collect::<Vec<_>>())
        .filter(|fields| fields.get(1) == Some(&theorem));
    Ok(answers.all(|fields| fields.first() == Some(&"undecidable")))
}

/// The breaks of `definition` among `breaks`.
#[must_use]
pub fn names(breaks: &[Break], definition: &str) -> Vec<String> {
    let its = breaks.iter().filter(|b| b.definition == definition);
    its.map(|b| b.name.clone()).collect()
}

/// Leaves `function` its proof only when this run broke it in each of these ways
/// and every break made a theorem false, and adds what those theorems say.
pub fn hold(function: &mut Function, breaks: &[String], known: &[Contradicted], name: &str) {
    let mut says = Vec::new();
    // The ordinary input comes first: a run breaks a function in no other way
    // when no theorem notices that one.
    let (ordinary, others): (Vec<&String>, Vec<&String>) =
        breaks.iter().partition(|b| is_ordinary(b));
    for how in ordinary.into_iter().chain(others) {
        let noticed: Vec<&Contradicted> = known
            .iter()
            .filter(|c| c.definition == name && c.name == *how)
            .collect();
        if noticed.is_empty() {
            function.refuse(format!("no theorem is false when it is broken ({how})"));
            return;
        }
        says.extend(noticed.iter().map(|c| c.statement.clone()));
    }
    if breaks.is_empty() {
        function.refuse("nothing can break it".to_owned());
        return;
    }
    says.sort();
    says.dedup();
    function.says.extend(says);
}

/// Holds the proofs of the function `symbol`, which `gates` prove, to every break
/// of its compiled code. A gate with no list of breaks shows nothing.
///
/// # Errors
/// When the IR or the list of a gate is not from this run.
pub fn hold_compiled(
    repo: &Path,
    gates: &[Gate],
    function: &mut Function,
    symbol: &str,
) -> Result<(), String> {
    let symbol = symbol.split('(').next().unwrap_or_default();
    let (mut known, mut wanted) = (Vec::new(), Vec::new());
    let counted = Counted::load(repo, gates)?;
    for gate in gates.iter().filter(|g| function.proved_by(&g.name)) {
        // Git answers for each signature, so ask once for each theorem that noticed a break of this function.
        let mut counts = BTreeMap::new();
        let noticed = if_broken(repo, &gate.name)?;
        for one in noticed.into_iter().filter(|c| c.definition == symbol) {
            if !counts.contains_key(&one.theorem) {
                let _new = counts.insert(
                    one.theorem.clone(),
                    counted.any(&gate.modules, &one.theorem)?,
                );
            }
            if counts.get(&one.theorem) == Some(&true) {
                known.push(one);
            }
        }
        let ir = evidence::read(repo, gate.ir())?;
        for one in break_ir::of(&ir, symbol).unwrap_or_default() {
            if !wanted.contains(&one.name) {
                wanted.push(one.name);
            }
        }
    }
    if !function.proofs.is_empty() {
        hold(function, &wanted, &known, symbol);
    }
    Ok(())
}

/// Writes every break of `source` to `<out>/<definition>/<break>/`, under the
/// name of the source, and returns how many there are.
///
/// # Errors
/// When a definition cannot be broken or a file cannot be written.
pub fn write(source: &Path, lean: &str, imported: &str, out: &Path) -> Result<String, String> {
    let name = source.file_name().ok_or("the source has no name")?;
    let all = of(lean, imported)?;
    for one in &all {
        let dir = out.join(&one.definition).join(&one.name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        std::fs::write(dir.join(name), &one.text).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(format!("{} breaks\n", all.len()))
}
