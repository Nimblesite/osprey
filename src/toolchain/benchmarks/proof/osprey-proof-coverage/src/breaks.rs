//! [PROOF-COVERAGE-BROKEN] A definition counts only when breaking it makes a
//! theorem about it false. Every run makes the breaks itself, from the source as
//! it is, so a definition that nobody thought of is broken like any other.
//!
//! `scripts/proof/source-breaks.sh` compiles each broken copy and asks Lean which
//! statements it contradicts (`proof-guard/Breaks.lean`).

use crate::gates::read;
use crate::run_id;
use std::path::Path;

/// Where the answers are: `<Proofs>.txt`, `definition<TAB>break<TAB>answer<TAB>theorem<TAB>statement`.
pub const BREAK_DIR: &str = "target/proof/breaks";

/// The inputs at which one break changes only a single answer.
const POINTS: [u32; 3] = [5, 3, 1];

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
    definition: String,
    name: String,
    /// The theorem, with its namespace.
    pub theorem: String,
    /// What it says.
    pub statement: String,
}

/// Every break of every definition in `lean`, whose comments are gone.
///
/// # Errors
/// When a definition is written in a way that this reader cannot break.
pub fn of(lean: &str) -> Result<Vec<Break>, String> {
    let mut found = Vec::new();
    let lines: Vec<&str> = lean.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("def ") else {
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
        let broken = answers(&whole).ok_or_else(|| {
            format!("this reader cannot break the definition {name}, so it would count unquestioned")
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

/// Each break of one definition: another answer everywhere, and another answer
/// for a single value of its first number.
fn answers(definition: &str) -> Option<Vec<(String, String)>> {
    let (header, body) = definition.split_once(":=")?;
    let (parameters, answer) = header.rsplit_once(':')?;
    let answer = answer.trim();
    let other = match answer {
        "Bool" => "!whole",
        "Int64" | "UInt64" | "Int" | "Nat" => "whole + 1",
        "Float" => "whole + 1.0",
        _ => return None,
    };
    let broken = |change: &str| {
        format!("{header}:=\n  let whole : {answer} := (\n    {body}\n    )\n  {change}\n")
    };
    let mut found = vec![("everywhere".to_owned(), broken(other))];
    if let Some(number) = first_number(parameters) {
        found.extend(POINTS.iter().map(|point| {
            let change = format!("if {number} == {point} then {other} else whole");
            (format!("at-{point}"), broken(&change))
        }));
    }
    Some(found)
}

/// The first parameter that is a number: `a` of `(yes : Bool) (a b : Int64)`.
fn first_number(parameters: &str) -> Option<&str> {
    parameters
        .split('(')
        .skip(1)
        .filter_map(|group| group.split(')').next()?.split_once(':'))
        .find(|(_, kind)| ["Int64", "UInt64", "Int", "Nat", "Float"].contains(&kind.trim()))
        .and_then(|(names, _)| names.split_whitespace().next())
}

/// What this run's breaks contradicted in the proof file `module`.
///
/// # Errors
/// When the breaks were not run, or were run for other code.
pub fn contradicted(repo: &Path, module: &str) -> Result<Vec<Contradicted>, String> {
    let file = format!("{BREAK_DIR}/{module}.txt");
    let text = read(&repo.join(&file))
        .map_err(|e| format!("nobody broke what {module} is about in this run ({e})"))?;
    run_id::require(repo, &file, &text)?;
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

/// The theorems that notice every break of `definition`: one for each break, or
/// nothing when some break leaves all of `known` true.
#[must_use]
pub fn noticed<'a>(
    breaks: &[Break],
    definition: &str,
    known: &'a [Contradicted],
) -> Option<Vec<&'a Contradicted>> {
    let its: Vec<&Break> = breaks.iter().filter(|b| b.definition == definition).collect();
    if its.is_empty() {
        return None;
    }
    its.iter()
        .map(|b| {
            known
                .iter()
                .find(|c| c.definition == b.definition && c.name == b.name)
        })
        .collect()
}
