//! [PROOF-COVERAGE-CROSSCHECK] The measure agrees with the proof runs it
//! claims. After the gates have run, each gate's own translated Lean module
//! (`<out>/emitted/<Namespace>.lean`) says which functions that run translated
//! (`/-- `@symbol` -/`) and what it named them (`def «name» : Nat := index`).
//! The functions the reports count as proved by a gate must be exactly the
//! functions its run translated and its theorems name: one counted that the
//! run did not translate is an overcount, one the run proved that is not
//! counted is an undercount, and either fails.

use crate::gates::Gate;
use crate::report::{Function, Kind, Report};
use crate::{answers, evidence, generated};
use std::path::Path;

/// One function a gate's run translated, with every name its module gives it.
struct Translated {
    symbol: String,
    names: Vec<String>,
}

/// Fails unless every gate's proved functions in `reports` equal what its run
/// translated and its theorems name.
///
/// # Errors
/// When a gate's run output is missing, or any gate's counts disagree with it.
pub fn check(repo: &Path, gates: &[Gate], reports: &[Report]) -> Result<(), String> {
    let mut disagreements = Vec::new();
    for gate in gates {
        if unquestioned(repo, gate)? {
            let rests = |f: &&Function| f.proofs.contains(&gate.name);
            let counted = reports.iter().flat_map(|r| &r.functions).filter(rests);
            disagreements.extend(counted.map(|f| {
                format!(
                    "{}: {} is counted as proved and this run questioned no proof of it",
                    gate.name, f.name
                )
            }));
            continue;
        }
        let modules = gate
            .emitted
            .iter()
            .map(|path| evidence::read(repo, path))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{}: run the proof gates first ({e})", gate.name))?;
        let mut proved: Vec<String> = modules
            .iter()
            .flat_map(|module| translated(module))
            .filter(|f| gate.names(&f.names))
            .map(|f| f.symbol)
            .collect();
        let mut counted: Vec<String> = reports
            .iter()
            .filter(|r| r.kind != Kind::Feature)
            .flat_map(|r| &r.functions)
            .filter(|f| f.proved_by(&gate.name))
            .map(|f| f.name.clone())
            .collect();
        if proved.is_empty() {
            disagreements.push(format!("{}: its run proved no function", gate.name));
        }
        // No function of the report may rest on it.
        if gate.for_windows() {
            proved.clear();
        }
        proved.sort();
        proved.dedup();
        counted.sort();
        counted.dedup();
        for symbol in counted.iter().filter(|s| !proved.contains(s)) {
            disagreements.push(format!(
                "{}: {symbol} is counted as proved but its run did not prove it",
                gate.name
            ));
        }
        for symbol in proved.iter().filter(|s| !counted.contains(s)) {
            disagreements.push(format!(
                "{}: its run proved {symbol} but the measure does not count it",
                gate.name
            ));
        }
    }
    if disagreements.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "proof coverage disagrees with the proof runs:\n{}",
            disagreements.join("\n")
        ))
    }
}

/// Whether this run took no answer about any proof of `gate`: they are explanatory, or the shipped code holds none of its
/// functions. Then there is nothing to compare, and nothing may rest on it.
fn unquestioned(repo: &Path, gate: &Gate) -> Result<bool, String> {
    for module in &gate.modules {
        if answers::failed(repo, generated::stem(module))?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The symbol of the function that a gate's run translated as `name`.
///
/// # Errors
/// When the run's module is not from this run.
pub fn symbol(repo: &Path, gate: &Gate, name: &str) -> Result<Option<String>, String> {
    for path in &gate.emitted {
        let module = evidence::read(repo, path)?;
        let named = |f: &Translated| f.symbol == name || f.names.iter().any(|n| n == name);
        if let Some(found) = translated(&module).into_iter().find(named) {
            return Ok(Some(found.symbol));
        }
    }
    Ok(None)
}

/// Every function a translated Lean module holds a body for, with its names.
fn translated(module: &str) -> Vec<Translated> {
    let lines: Vec<&str> = module.lines().collect();
    let names: Vec<(String, String)> = lines
        .iter()
        .filter_map(|l| {
            let (name, index) = l.strip_prefix("def «")?.split_once("» : Nat := ")?;
            Some((index.trim().to_owned(), name.to_owned()))
        })
        .collect();
    lines
        .windows(2)
        .filter_map(|pair| {
            let [doc, def] = pair else { return None };
            let symbol = doc.strip_prefix("/-- `@")?.strip_suffix("` -/")?;
            let index = def.strip_prefix("def fn")?.split_whitespace().next()?;
            let all = names
                .iter()
                .filter(|(i, _)| i == index)
                .map(|(_, n)| n.clone())
                .collect();
            Some(Translated {
                symbol: symbol.to_owned(),
                names: all,
            })
        })
        .collect()
}
