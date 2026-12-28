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
use std::ops::Range;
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

/// The definition that a break names when it breaks several of a file in one way.
pub const TOGETHER: &str = "together";

/// The type of memory, one number in each cell ([MATH-CODE-CELLS]).
const CELLS: &str = "Int64 → Int64";

/// The ordinary one.
const ORDINARY: u32 = 23456;

/// One broken copy of a Lean source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    /// The definition it breaks, without its namespace, or [`TOGETHER`].
    pub definition: String,
    /// Every definition that it changes, between semicolons: a theorem that speaks of none of them can't notice it.
    pub changed: String,
    /// What it does: `everywhere`, or `at-5`.
    pub name: String,
    /// The whole file, broken.
    pub text: String,
}

/// What Lean answers for a theorem that a break makes false.
pub const FALSE: &str = "false";

/// What this run found out about one theorem and one break of a definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tried {
    /// The definition that was broken, or [`TOGETHER`].
    pub definition: String,
    /// What the break is called.
    pub name: String,
    /// [`FALSE`], `true` or `undecidable`.
    pub answer: String,
    /// The theorem, with its namespace.
    pub theorem: String,
    /// What it says.
    pub statement: String,
}

impl Tried {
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
    let known: Vec<&str> = imported.lines().chain(lean.lines()).collect();
    let owned = Owned {
        records: records::of(&known),
        trees: trees::of(&known),
    };
    let lean = trees::unended(lean);
    let lines: Vec<&str> = lean.lines().collect();
    let mut all = Vec::new();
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
        let (alone, at_once) = answers(name, &whole, &owned).ok_or_else(|| {
            format!(
                "this reader cannot break the definition {name}, so it would count unquestioned"
            )
        })?;
        all.push(Broken {
            definition: name.to_owned(),
            place: at..end,
            alone,
            at_once,
        });
    }
    let alone = all.iter().flat_map(|one| {
        let alone = |(how, text): &(String, String)| Break {
            definition: one.definition.clone(),
            changed: one.definition.clone(),
            name: how.clone(),
            text: with(&lines, &[(&one.place, text)]),
        };
        one.alone.iter().map(alone)
    });
    Ok(alone.chain(together(&lines, &all)).collect())
}

/// Every broken copy of one definition.
struct Broken {
    definition: String,
    /// Its lines in the source.
    place: Range<usize>,
    /// Its breaks.
    alone: Ways,
    /// More that are made only together with those of other definitions: a definition that answers the same for whatever it is
    /// given may be right to, so it is no break of that one alone.
    at_once: Ways,
}

/// What each break of a definition is called, and the definition with it.
type Ways = Vec<(String, String)>;

impl Broken {
    fn ways(&self) -> impl Iterator<Item = &(String, String)> {
        self.alone.iter().chain(&self.at_once)
    }
}

/// The source with other definitions in some places.
fn with(lines: &[&str], others: &[(&Range<usize>, &String)]) -> String {
    let mut text = String::new();
    for (at, line) in lines.iter().enumerate() {
        match others.iter().find(|(place, _)| place.contains(&at)) {
            Some((place, other)) if place.start == at => text.push_str(other),
            Some(_) => continue,
            None => text.push_str(line),
        }
        text.push('\n');
    }
    text
}

/// The source with several of its definitions useless at once [PROOF-COVERAGE-TOGETHER].
fn together(lines: &[&str], all: &[Broken]) -> Vec<Break> {
    let names = all
        .iter()
        .map(|one| one.ways().map(|(how, _)| how.as_str()).collect());
    let ways: Vec<Vec<&str>> = names.collect();
    let made = useless::together(&ways).into_iter();
    made.map(|(name, its)| {
        let taken = its.into_iter().filter_map(|(at, way)| {
            let one = all.get(at)?;
            Some((one, &one.ways().nth(way)?.1))
        });
        let taken: Vec<(&Broken, &String)> = taken.collect();
        let changed: Vec<&str> = taken.iter().map(|(b, _)| b.definition.as_str()).collect();
        let others: Vec<_> = taken.iter().map(|(b, text)| (&b.place, *text)).collect();
        Break {
            definition: TOGETHER.to_owned(),
            changed: changed.join(";"),
            name,
            text: with(lines, &others),
        }
    })
    .collect()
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
fn answers(name: &str, definition: &str, owned: &Owned) -> Option<(Ways, Ways)> {
    let (header, body) = definition.split_once(":=")?;
    let (parameters, answer) = header.rsplit_once(':')?;
    let answer = answer.trim();
    let broken = |(how, change): (String, String)| {
        let whole = format!("{header}:=\n  let whole : {answer} := (\n    {body}\n    )\n");
        (how, format!("{whole}  {change}\n"))
    };
    let mut alone: Ways = changes(parameters, answer, body, owned)?
        .into_iter()
        .map(broken)
        .collect();
    let useless = useless::answers(parameters, answer, body, &owned.records);
    let useless: Ways = useless.into_iter().map(broken).collect();
    let ignoring = useless::ignoring(name, parameters, body).into_iter();
    alone.extend(ignoring.map(|(how, body)| (how, format!("{header}:=\n  {body}\n"))));
    if !useless::is_constant(parameters, body) {
        alone.extend(useless);
        return Some((alone, Vec::new()));
    }
    if records::groups(parameters).next().is_some() {
        return Some((alone, useless));
    }
    // A name for a value: with a limit of nothing, a theorem that assumes something below the limit says nothing.
    let nothing = useless::nothing(answer, body).map(broken);
    alone.extend(nothing);
    Some((alone, Vec::new()))
}

/// Another answer everywhere, and for a single value of the first number, each as the end of the definition.
fn changes(parameters: &str, answer: &str, body: &str, owned: &Owned) -> Option<Ways> {
    if !owned.trees.is_empty() {
        return trees::answers(parameters, answer, &owned.trees);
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
        let points = POINTS.iter().filter(|_| number.is_some()).map(|point| {
            let number = number.as_deref().unwrap_or_default();
            let change = format!("if {number} == {point} then {other} else whole");
            (format!("at-{point}{part}"), change)
        });
        found.push((format!("everywhere{part}"), other.clone()));
        found.extend(points);
    }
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

/// What this run's breaks did to the theorems of the proof file or the gate `of`.
///
/// # Errors
/// When the breaks were not run, or were run for other code.
pub fn tried(repo: &Path, of: &str) -> Result<Vec<Tried>, String> {
    let text = evidence::read(repo, &format!("{BREAK_DIR}/{of}.txt"))
        .map_err(|e| format!("nobody broke what {of} is about in this run: {e}"))?;
    let one = |line: &str| {
        let mut fields = line.split('\t').map(str::to_owned);
        Some(Tried {
            definition: fields.next()?,
            name: fields.next()?,
            answer: fields.next()?,
            theorem: fields.next()?,
            statement: fields.next()?,
        })
    };
    Ok(text.lines().filter_map(one).collect())
}

/// The breaks of one definition that made a theorem of `module` false.
///
/// # Errors
/// When the breaks were not run, or were run for other code.
pub fn contradicted(repo: &Path, module: &str) -> Result<Vec<Tried>, String> {
    let mut found = tried(repo, module)?;
    found.retain(|one| one.answer == FALSE && one.definition != TOGETHER);
    Ok(found)
}

/// The same for a proof about a Lean source, without what a theorem with a hole
/// has noticed [PROOF-GUARD-HOLES]: nothing about the definition where it leaves
/// inputs out, and nothing about one that it does not name.
///
/// # Errors
/// When the run has not broken it, or has not asked which inputs it leaves out.
pub fn noticed(repo: &Path, module: &str) -> Result<Vec<Tried>, String> {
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
pub fn if_broken(repo: &Path, gate: &str) -> Result<Vec<Tried>, String> {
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
    let all = tried(repo, module)?;
    let mut its = all.iter().filter(|one| one.theorem == theorem);
    Ok(its.all(|one| one.answer == "undecidable"))
}

/// The breaks of `definition` among `breaks`.
#[must_use]
pub fn names(breaks: &[Break], definition: &str) -> Vec<String> {
    let its = breaks.iter().filter(|b| b.definition == definition);
    its.map(|b| b.name.clone()).collect()
}

/// Leaves `function` its proof only when this run broke it in each of these ways
/// and every break made a theorem false, and adds what those theorems say.
pub fn hold(function: &mut Function, breaks: &[String], known: &[Tried], name: &str) {
    let mut says = Vec::new();
    // The ordinary input comes first: a run breaks a function in no other way
    // when no theorem notices that one.
    let (ordinary, others): (Vec<&String>, Vec<&String>) =
        breaks.iter().partition(|b| is_ordinary(b));
    for how in ordinary.into_iter().chain(others) {
        let noticed: Vec<&Tried> = known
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
        let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(failed)?;
        std::fs::write(dir.join(name), &one.text).map_err(failed)?;
        std::fs::write(dir.join("changed"), format!("{}\n", one.changed)).map_err(failed)?;
    }
    Ok(format!("{} breaks\n", all.len()))
}
