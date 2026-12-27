//! [PROOF-GUARD-KIND] The type of every single theorem, worked out from what the
//! run found and never from its label, with the very checks the score uses:
//!
//! - `generated`: breaking a definition that ships makes it false.
//! - `real code`: it is about code that every release target ships, or that
//!   Osprey emits, whole, and breaking that code makes it false.
//! - `chosen inputs`: the same, but it only says what the code does for inputs
//!   that somebody picked, so no score counts it [PROOF-COVERAGE-ANY-INPUT].
//! - `helper`: a theorem of one of those two stands on it.
//! - `explanatory`: everything else.
//!
//! A theorem whose label says anything else fails, whatever file it is in.

use crate::any_input::Settled;
use crate::breaks;
use crate::compiled;
use crate::crosscheck;
use crate::gates::{declarations, read, Gate};
use crate::manifest::{self, Entry};
use crate::release::Release;
use crate::{answers, generated};
use std::collections::BTreeMap;
use std::path::Path;

/// Why a theorem about chosen inputs is no proof.
const CHOSEN: &str = "it only runs inputs that somebody chose, so it does not notice code that is wrong for another one";

/// What a theorem turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    /// About a definition that the shipped code is generated from.
    Generated,
    /// About the code itself.
    RealCode,
    /// About shipped code run on inputs that somebody picked.
    ChosenInputs,
    /// A step in the proof of one of those two.
    Helper,
    /// Not about code that ships.
    Explanatory,
}

impl Type {
    const fn shown(self) -> &'static str {
        match self {
            Self::Generated => "generated",
            Self::RealCode => "real code",
            Self::ChosenInputs => "real code for chosen inputs only",
            Self::Helper => "helper",
            Self::Explanatory => "explanatory",
        }
    }
}

/// One theorem, its label and its real type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// The file that holds it.
    pub file: String,
    /// Its name, as the file writes it.
    pub theorem: String,
    /// What the manifest calls it.
    pub label: String,
    /// What it is.
    pub real: Type,
    /// Why it is no better than that.
    pub why: Vec<String>,
}

impl Judged {
    /// Whether the label claims something else than what the theorem is.
    #[must_use]
    pub fn mislabelled(&self) -> bool {
        !match self.label.as_str() {
            manifest::PROVES_SOURCE => matches!(self.real, Type::Generated | Type::Helper),
            manifest::PROVES_IR => matches!(self.real, Type::RealCode | Type::Helper),
            "lemmas" => self.real == Type::Helper,
            // What the kernel is tested with, and a model that a test replays:
            // both say that the theorem is about no code that ships.
            "explains" | "replays" | "fixture" => matches!(self.real, Type::Explanatory | Type::ChosenInputs),
            _ => false,
        }
    }
}

/// What the run found out about the theorems of one proof file.
#[derive(Default)]
struct Found {
    /// The type of each theorem about code, by `file<TAB>full name`.
    types: BTreeMap<String, (Type, Vec<String>)>,
    /// Why this run could not check a proof file, for each such file.
    failed: BTreeMap<String, String>,
    /// The theorems each of them stands on.
    needs: BTreeMap<String, Vec<String>>,
}

/// Every theorem of every Lean file in the manifest.
///
/// # Errors
/// When a file or a piece of this run's evidence cannot be read.
pub fn judge(repo: &Path, gates: &[Gate]) -> Result<Vec<Judged>, String> {
    let entries = manifest::load(repo)?;
    let release = Release::load(repo, gates)?;
    let mut found = Found::default();
    for entry in entries.iter().filter(|e| is_lean(e)) {
        if ![manifest::PROVES_SOURCE, manifest::PROVES_IR].contains(&entry.kind.as_str()) {
            continue;
        }
        if let Some(why) = answers::failed(repo, generated::stem(&entry.path))? {
            let _new = found.failed.insert(entry.path.clone(), why);
        } else if entry.kind == manifest::PROVES_SOURCE {
            source_proof(repo, entry, &mut found)?;
        } else {
            ir_proof(repo, entry, gates, &release, &mut found)?;
        }
    }
    let helpers: Vec<&String> = found
        .needs
        .iter()
        .filter(|(name, _)| found.types.get(*name).is_some_and(|t| t.0 != Type::Explanatory))
        .flat_map(|(_, needs)| needs)
        .collect();
    let mut judged = Vec::new();
    for entry in entries.iter().filter(|e| is_lean(e)) {
        let text = generated::without_comments(&read(&repo.join(&entry.path))?);
        for (full, theorem) in theorems(&text) {
            let (real, why) = type_of(&found, &helpers, entry, &full);
            let own = format!("{}#{theorem}", entry.path);
            let label = entries.iter().find(|e| e.path == own).unwrap_or(entry);
            judged.push(Judged {
                file: entry.path.clone(),
                theorem,
                label: label.kind.clone(),
                real,
                why,
            });
        }
    }
    Ok(judged)
}

fn is_lean(entry: &Entry) -> bool {
    !entry.path.contains('#')
        && Path::new(&entry.path)
            .extension()
            .is_some_and(|e| e == "lean")
}

/// Every theorem of a Lean file: its full name, and the name the file gives it.
fn theorems(lean: &str) -> Vec<(String, String)> {
    let mut inside: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for declaration in declarations(lean) {
        let mut words = declaration.text.split_whitespace();
        match (words.next(), words.next()) {
            (Some("namespace"), Some(name)) => inside.push(format!("{name}.")),
            // A section ends with `end` too, and stands in the list without a name.
            (Some("section"), _) | (Some("noncomputable" | "mutual"), Some("section") | None) => {
                inside.push(String::new());
            }
            (Some("end"), _) => {
                let _closed = inside.pop();
            }
            _ if declaration.kind == "theorem" => {
                found.push((format!("{}{}", inside.concat(), declaration.name), declaration.name));
            }
            _ => {}
        }
    }
    found
}

fn type_of(found: &Found, helpers: &[&String], entry: &Entry, theorem: &str) -> (Type, Vec<String>) {
    if let Some(held) = found.types.get(&format!("{}\t{theorem}", entry.path)) {
        return held.clone();
    }
    if helpers.iter().any(|name| *name == theorem) {
        return (Type::Helper, Vec::new());
    }
    if let Some(why) = found.failed.get(&entry.path) {
        return (Type::Explanatory, vec![why.clone()]);
    }
    let why = match entry.kind.as_str() {
        manifest::PROVES_SOURCE | manifest::PROVES_IR => {
            "it is about no code, and only theorems that are explanatory themselves use it"
        }
        "lemmas" => "no theorem about code that ships stands on it",
        "replays" | "explains" => "it is about a model",
        _ => "it is about no code that ships",
    };
    (Type::Explanatory, vec![why.to_owned()])
}

fn keep(found: &mut Found, repo: &Path, entry: &Entry) -> Result<(), String> {
    for (theorem, needs) in answers::lines(repo, generated::stem(&entry.path), "needs")? {
        let _new = found.needs.insert(format!("{}\t{theorem}", entry.path), needs);
    }
    Ok(())
}

fn source_proof(repo: &Path, entry: &Entry, found: &mut Found) -> Result<(), String> {
    let module = generated::stem(&entry.path);
    let made_false = breaks::contradicted(repo, module)?;
    let runs = generated::that_run(repo, &entry.evidence)?;
    let any_input = answers::general(repo, module)?;
    for (theorem, code) in answers::lines(repo, module, "about")? {
        let broken: Vec<&str> = made_false
            .iter()
            .filter(|c| c.theorem == theorem)
            .map(|c| c.definition.as_str())
            .collect();
        let held = if broken.is_empty() {
            let undecided = breaks::undecided(repo, module, &theorem)?;
            let why = if undecided {
                "Lean cannot work out whether it is false when the code is broken"
            } else {
                "it stays true when the code is broken"
            };
            (Type::Explanatory, vec![why.to_owned()])
        } else if broken.iter().any(|d| runs.iter().any(|r| r == d)) {
            let general = any_input.contains(&theorem);
            if general {
                (Type::Generated, Vec::new())
            } else {
                (Type::ChosenInputs, vec![CHOSEN.to_owned()])
            }
        } else {
            let why = format!("nothing calls {}", code.join(", "));
            (Type::Explanatory, vec![why])
        };
        let _new = found.types.insert(format!("{}\t{theorem}", entry.path), held);
    }
    keep(found, repo, entry)
}

fn ir_proof(
    repo: &Path,
    entry: &Entry,
    gates: &[Gate],
    release: &Release<'_>,
    found: &mut Found,
) -> Result<(), String> {
    let module = generated::stem(&entry.path);
    let gate = gates
        .iter()
        .find(|g| g.modules.contains(&entry.path))
        .ok_or_else(|| format!("{}: no gate proves it", entry.path))?;
    let made_false = breaks::if_broken(repo, &gate.name)?;
    let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (theorem, code) in answers::lines(repo, module, "about")? {
        let mut why = Vec::new();
        for name in code.iter().filter_map(|c| Some(c.split_once('.')?.1)) {
            let Some(symbol) = crosscheck::symbol(repo, gate, name)? else {
                continue;
            };
            if !known.contains_key(&symbol) {
                let reasons = release
                    .refusal(&gate.name, &symbol)
                    .into_iter()
                    .chain(compiled::refusal(repo, gate, &symbol)?);
                let _new = known.insert(symbol.clone(), reasons.collect());
            }
            why.extend(known.get(&symbol).into_iter().flatten().cloned());
        }
        if !made_false.iter().any(|c| c.theorem == theorem) {
            why.push("no break of the compiled code has shown it to be false".to_owned());
        }
        let settles = |s: &Settled| {
            s.module == module && (theorem == s.theorem || theorem.ends_with(&format!(".{}", s.theorem)))
        };
        let real = if !why.is_empty() {
            Type::Explanatory
        } else if gate.settled.iter().any(settles) || made_false.iter().any(|c| c.theorem == theorem && c.is_ordinary()) {
            Type::RealCode
        } else {
            why.push(CHOSEN.to_owned());
            Type::ChosenInputs
        };
        why.sort();
        why.dedup();
        let _new = found
            .types
            .insert(format!("{}\t{theorem}", entry.path), (real, why));
    }
    keep(found, repo, entry)
}

/// Where the rule stands that a wrong label breaks.
const RULE: &str = "Prove real behaviour or get out: AGENTS.md#-warning-prove-real-behaviour-or-get-out-";

/// Every wrong label, then how many theorems of each label are of each type.
#[must_use]
pub fn text(judged: &[Judged]) -> String {
    let wrong = judged.iter().filter(|j| j.mislabelled()).map(|j| {
        format!(
            "{}: {} is labelled `{}` and is {}: {}",
            j.file,
            j.theorem,
            j.label,
            j.real.shown(),
            j.why.join("; ")
        )
    });
    let mut counts: BTreeMap<(&str, Type), usize> = BTreeMap::new();
    for one in judged {
        let count = counts.entry((&one.label, one.real)).or_default();
        *count = count.saturating_add(1);
    }
    let table = counts
        .iter()
        .map(|((label, real), count)| format!("  labelled `{label}`, really {}: {count}", real.shown()));
    let failed = judged.iter().filter(|j| j.mislabelled()).count();
    let total = format!("{failed} of {} theorems have a wrong label", judged.len());
    let rule = (failed > 0).then(|| RULE.to_owned());
    wrong
        .chain(rule)
        .chain(std::iter::once(total))
        .chain(table)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}
