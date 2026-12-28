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
//! Nobody types any of this in. Each theorem starts as explanatory, on every run.
//! It is promoted when it passes here and two agents have signed it
//! [PROOF-GUARD-SIGNED], and a file with a theorem that is not promoted has to say
//! so in its first lines.

use crate::any_input::Settled;
use crate::breaks;
use crate::compiled;
use crate::crosscheck;
use crate::gates::{declarations, read, Gate};
use crate::manifest::{self, Entry};
use crate::release::Release;
use crate::signatures::{Counted, Flaw, Signed, Standing, LIMIT, SIGNATURES};
use crate::{answers, assumptions, banner, generated};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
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

/// Why a theorem does not count, as one word for a count of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// It passes the tool, and one agent has signed it.
    OneSignature,
    /// It passes the tool, and nobody has signed it.
    Unsigned,
    /// It passes the tool, and somebody's signature is void in this run.
    Rejected,
    /// Its signatures hold, and their breaks change no ordinary answer.
    WeakBreaks,
    /// Its comment does not say what goes wrong for a user when it is false.
    Unexplained,
    /// It assumes something that the shipped code is not shown to check.
    Assumes,
    /// An auditor refused it: it repeats its definition or enforces nothing.
    Mirror,
    /// It accepts useless code.
    Vacuous,
    /// It stays true when the code is broken.
    GotThrough,
    /// It leaves inputs out, and no assumption says so.
    Hole,
    /// Lean cannot work out what it says of broken code.
    Undecided,
    /// It is about inputs that somebody picked.
    Chosen,
    /// Shipped code does not call what it is about.
    Uncalled,
    /// What ships is other code, or runs something the theorem only describes.
    OtherCode,
    /// Lean or the translation of the code stopped at its file.
    Unchecked,
    /// It speaks of no code that ships.
    NoCode,
}

impl Reason {
    /// How the table names it.
    #[must_use]
    pub const fn shown(self) -> &'static str {
        match self {
            Self::OneSignature => "one signature",
            Self::Unsigned => "no signature",
            Self::Rejected => "signature rejected",
            Self::WeakBreaks => "signed with breaks that change no ordinary answer",
            Self::Unexplained => "no `If false` line",
            Self::Assumes => "assumes what the code isn't shown to check",
            Self::Mirror => "mirror, or enforces nothing",
            Self::Vacuous => "accepts useless code",
            Self::GotThrough => "a break got through",
            Self::Hole => "leaves inputs out without saying so",
            Self::Undecided => "Lean can't work out whether a break makes it false",
            Self::Chosen => "only for picked inputs",
            Self::Uncalled => "nothing calls the code",
            Self::OtherCode => "not about the code that ships",
            Self::Unchecked => "its file couldn't be checked",
            Self::NoCode => "about no code",
        }
    }
}

/// One theorem and its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// The file that holds it.
    pub file: String,
    /// Its name, as the file writes it.
    pub theorem: String,
    /// Its name with the namespaces it stands in.
    pub full: String,
    /// What the manifest says that its file holds.
    pub kind: String,
    /// The code that its file is held against, as the manifest says.
    pub held_against: String,
    /// What this run found it to be.
    pub real: Type,
    /// Why it is no better than that.
    pub why: Vec<String>,
    /// The same in one word.
    cause: Option<Reason>,
    /// Who signed it, and why that is not enough.
    pub standing: Standing,
    /// Whether the file opens with one of the [`banner`] notes.
    pub noted: bool,
    /// Whether a theorem of the same file counts. Such a file has no note, and
    /// the list of kinds gives every other theorem in it the label.
    pub beside_counted: bool,
}

impl Judged {
    /// Whether it passes this tool: it is about code that ships, for every
    /// input, or a step in the proof of a theorem that is.
    #[must_use]
    pub const fn passes(&self) -> bool {
        matches!(self.real, Type::Generated | Type::RealCode | Type::Helper)
    }

    /// Whether it is a step in the proof of another theorem, which is no claim of its own.
    #[must_use]
    pub const fn is_step(&self) -> bool {
        matches!(self.real, Type::Helper)
    }

    /// Whether the tool finds nothing wrong with it: only signatures are left to give.
    #[must_use]
    pub const fn stands(&self) -> bool {
        self.passes() && self.standing.flaw.is_none()
    }

    /// Whether it counts: it passes, and enough agents have signed it. A step
    /// needs no signature of its own when the theorem it serves has them.
    #[must_use]
    pub const fn promoted(&self) -> bool {
        self.passes() && self.standing.counts()
    }

    /// Why it does not count, or nothing when it does.
    #[must_use]
    pub fn reason(&self) -> Option<Reason> {
        if self.promoted() {
            None
        } else if self.standing.flaw == Some(Flaw::Refused) {
            Some(Reason::Mirror)
        } else if !self.passes() {
            Some(self.cause.unwrap_or(Reason::NoCode))
        } else if let Some(flaw) = self.standing.flaw {
            Some(match flaw {
                Flaw::Refused => Reason::Mirror,
                Flaw::Unbacked => Reason::Assumes,
                Flaw::Vacuous => Reason::Vacuous,
                Flaw::Unexplained => Reason::Unexplained,
            })
        } else if !self.standing.rejected.is_empty() {
            Some(Reason::Rejected)
        } else {
            Some(match self.standing.signed.len() {
                0 => Reason::Unsigned,
                1 => Reason::OneSignature,
                _ => Reason::WeakBreaks,
            })
        }
    }

    /// `counts` or why not, on one line.
    fn state(&self) -> String {
        let passes = if self.stands() {
            "passes the tool"
        } else {
            "does not pass the tool"
        };
        let signed = if self.standing.signed.is_empty() {
            "signed by nobody".to_owned()
        } else {
            format!("signed by {}", self.standing.signed.join(", "))
        };
        let counts = if self.promoted() {
            "counts"
        } else {
            banner::EXPLANATORY
        };
        let why: Vec<&str> = self
            .why
            .iter()
            .chain(&self.standing.why)
            .map(String::as_str)
            .collect();
        format!(
            "{}: {}: {counts}: {}, {passes}, {signed}: {}",
            self.file,
            self.theorem,
            self.real.shown(),
            why.join("; ")
        )
        .trim_end_matches([':', ' '])
        .to_owned()
    }

    /// What is wrong with where the theorem stands, if anything is.
    #[must_use]
    pub fn fault(&self) -> Option<String> {
        let reasons: Vec<&str> = self
            .why
            .iter()
            .chain(&self.standing.why)
            .map(String::as_str)
            .collect();
        let why = || format!("it is {}: {}", self.real.shown(), reasons.join("; "));
        match self.kind.as_str() {
            "fixture" => None,
            manifest::SOURCE | "tool" => Some(format!("no theorem may stand in a file listed as `{}`; {}", self.kind, why())),
            _ if self.promoted() && self.noted && self.real != Type::Helper => {
                Some("it is proved of code that ships, and its file says that it only explains: take the note off, or move it out".to_owned())
            }
            _ if !self.promoted() && !self.noted && !self.beside_counted => {
                Some(format!("{}. Fix the proof, or move it to a file that opens with the note `{}`", why(), banner::EXPLANATORY))
            }
            _ => None,
        }
    }
}

/// What a theorem turned out to be, why it is no better, and that in one word.
type Held = (Type, Vec<String>, Option<Reason>);

/// What the run found out about the theorems of one proof file.
#[derive(Default)]
struct Found {
    /// The type of each theorem about code, by `file<TAB>full name`.
    types: BTreeMap<String, Held>,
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
    judge_these(repo, gates, &manifest::load(repo)?)
}

/// Every theorem of the proofs about a Lean source that a build writes shipped
/// code from. No other proof is in the answer.
///
/// # Errors
/// When a file or a piece of this run's evidence cannot be read.
pub fn judge_generated(repo: &Path) -> Result<Vec<Judged>, String> {
    let mut entries = manifest::load(repo)?;
    entries.retain(|e| e.kind == manifest::PROVES_SOURCE);
    judge_these(repo, &[], &entries)
}

fn judge_these(repo: &Path, gates: &[Gate], entries: &[Entry]) -> Result<Vec<Judged>, String> {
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
    let counted = Counted::load(repo, gates)?;
    let mut helpers: BTreeMap<&str, Standing> = BTreeMap::new();
    for (name, needs) in &found.needs {
        if !matches!(
            found.types.get(name),
            Some((Type::Generated | Type::RealCode, ..))
        ) {
            continue;
        }
        let (file, theorem) = name.split_once('\t').unwrap_or_default();
        let standing = counted.standing(file, theorem)?;
        for need in needs {
            let held = helpers.entry(need).or_insert_with(|| standing.clone());
            if standing.counts() {
                held.clone_from(&standing);
            }
        }
    }
    let mut judged = Vec::new();
    let mut unknown: Vec<&str> = counted
        .signed()
        .filter(|name| {
            let of_these = |e: &Entry| name.split('#').next() == Some(&e.path);
            !gates.is_empty() || entries.iter().any(of_these)
        })
        .collect();
    for entry in entries.iter().filter(|e| is_lean(e)) {
        let whole = read(&repo.join(&entry.path))?;
        let noted = banner::opens_with(&whole).is_some();
        let text = generated::without_comments(&whole);
        for (full, theorem) in theorems(&text) {
            let (real, why, cause) = type_of(&found, &helpers, entry, &full);
            let standing = match (real, helpers.get(full.as_str())) {
                (Type::Helper, Some(served)) => served.clone(),
                _ => counted.standing(&entry.path, &full)?,
            };
            unknown.retain(|name| *name != format!("{}#{full}", entry.path));
            judged.push(Judged {
                file: entry.path.clone(),
                theorem,
                full,
                kind: entry.kind.clone(),
                held_against: entry.evidence.clone(),
                real,
                why,
                cause,
                standing,
                noted,
                beside_counted: false,
            });
        }
    }
    let counted_in: BTreeSet<String> = judged
        .iter()
        .filter(|j| j.promoted())
        .map(|j| j.file.clone())
        .collect();
    for one in &mut judged {
        one.beside_counted = counted_in.contains(&one.file);
    }
    if let Some(name) = unknown.first() {
        return Err(format!(
            "{SIGNATURES} signs {name}, and there is no such theorem"
        ));
    }
    Ok(judged)
}

/// The proof hash and code hash of every proof file about a Lean source, which need no run. Under each file that this run
/// has checked stand the two hashes of each theorem, of what it says and of the code it speaks of: only those void a signature
/// that gives them.
///
/// # Errors
/// If the manifest, a proof or a source cannot be read.
pub fn hashes(repo: &Path) -> Result<String, String> {
    let mut text = String::new();
    for entry in manifest::load(repo)?
        .iter()
        .filter(|e| e.kind == manifest::PROVES_SOURCE)
    {
        let signed = Signed::of(repo, entry, &[])?;
        let _written = writeln!(
            text,
            "{} | {} | {} | {}",
            entry.path, entry.evidence, signed.proof_hash, signed.code_hash
        );
        for (theorem, (says, speaks_of)) in &signed.claims {
            let _written = writeln!(
                text,
                "{}#{theorem} | {} | {says} | {speaks_of}",
                entry.path, entry.evidence
            );
        }
    }
    Ok(text)
}

/// One line to complete for each theorem that passes this tool: what it covers,
/// and the hashes that somebody who signs it signs.
///
/// # Errors
/// When a file or a piece of this run's evidence cannot be read.
pub fn to_sign(repo: &Path, gates: &[Gate]) -> Result<String, String> {
    let entries = manifest::load(repo)?;
    let mut text = format!("{LIMIT}\n");
    let judged = judge(repo, gates)?;
    for entry in entries.iter().filter(|e| is_lean(e)) {
        let mut mine = judged
            .iter()
            .filter(|j| j.file == entry.path && matches!(j.real, Type::Generated | Type::RealCode))
            .peekable();
        if mine.peek().is_none() {
            continue;
        }
        let signed = Signed::of(repo, entry, gates)?;
        let about = answers::lines(repo, generated::stem(&entry.path), "about")?;
        for one in mine {
            let code = about
                .iter()
                .find(|(name, _)| *name == one.full)
                .map(|(_, code)| code.join(", "));
            let _written = writeln!(
                text,
                "{}#{} | {} | session_ | {} | {} | scripts/proof/proof-guard/signed-breaks/ | ",
                entry.path,
                one.full,
                code.unwrap_or_default(),
                signed.proof_hash,
                signed.code_hash
            );
        }
    }
    Ok(text)
}

fn is_lean(entry: &Entry) -> bool {
    Path::new(&entry.path)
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
                found.push((
                    format!("{}{}", inside.concat(), declaration.name),
                    declaration.name,
                ));
            }
            _ => {}
        }
    }
    found
}

fn type_of(
    found: &Found,
    helpers: &BTreeMap<&str, Standing>,
    entry: &Entry,
    theorem: &str,
) -> Held {
    if let Some(held) = found.types.get(&format!("{}\t{theorem}", entry.path)) {
        return held.clone();
    }
    if helpers.contains_key(theorem) {
        return (Type::Helper, Vec::new(), None);
    }
    if let Some(why) = found.failed.get(&entry.path) {
        return (
            Type::Explanatory,
            vec![why.clone()],
            Some(Reason::Unchecked),
        );
    }
    let why = match entry.kind.as_str() {
        manifest::PROVES_SOURCE | manifest::PROVES_IR => {
            "it is about no code, and only theorems that are explanatory themselves use it"
        }
        "lemmas" => "no theorem about code that ships stands on it",
        "replays" => "it is about a model",
        manifest::SHOWN => "it is held against no code",
        _ => "it is about no code that ships",
    };
    (
        Type::Explanatory,
        vec![why.to_owned()],
        Some(Reason::NoCode),
    )
}

fn keep(found: &mut Found, repo: &Path, entry: &Entry) -> Result<(), String> {
    for (theorem, needs) in answers::lines(repo, generated::stem(&entry.path), "needs")? {
        let _new = found
            .needs
            .insert(format!("{}\t{theorem}", entry.path), needs);
    }
    Ok(())
}

/// Why no break of shipped code has shown that `theorem` is false.
fn got_through(repo: &Path, module: &str, theorem: &str) -> Result<(String, Reason), String> {
    let mut holes = answers::holes(repo, module)?.into_iter();
    Ok(if let Some(hole) = holes.find(|h| h.theorem == theorem) {
        let (definition, place) = (hole.definition, hole.place);
        if hole.shown {
            let why = format!("it says nothing about some inputs of {definition}, and no assumption tells: {place}");
            (why, Reason::Hole)
        } else {
            let why = format!("nobody knows what it says of some inputs of {definition}: {place}");
            (why, Reason::Undecided)
        }
    } else if breaks::undecided(repo, module, theorem)? {
        let why = "Lean cannot work out whether it is false when the code is broken";
        (why.to_owned(), Reason::Undecided)
    } else {
        (
            "it stays true when the code is broken".to_owned(),
            Reason::GotThrough,
        )
    })
}

fn source_proof(repo: &Path, entry: &Entry, found: &mut Found) -> Result<(), String> {
    let module = generated::stem(&entry.path);
    let made_false = breaks::noticed(repo, module)?;
    let runs = generated::that_run(repo, &entry.evidence)?;
    let any_input = answers::general(repo, module)?;
    for (theorem, code) in answers::lines(repo, module, "about")? {
        let broken: Vec<&str> = made_false
            .iter()
            .filter(|c| c.theorem == theorem)
            .map(|c| c.definition.as_str())
            .collect();
        let held = if broken.is_empty() {
            let (why, cause) = got_through(repo, module, &theorem)?;
            (Type::Explanatory, vec![why], Some(cause))
        } else if broken.iter().any(|d| runs.iter().any(|r| r == d)) {
            let general = any_input.contains(&theorem);
            if let Some(why) = assumptions::idle(repo, module, &theorem, &runs)? {
                (Type::Explanatory, vec![why], Some(Reason::Assumes))
            } else if general {
                (Type::Generated, Vec::new(), None)
            } else {
                (
                    Type::ChosenInputs,
                    vec![CHOSEN.to_owned()],
                    Some(Reason::Chosen),
                )
            }
        } else {
            let why = format!("nothing calls {}", code.join(", "));
            (Type::Explanatory, vec![why], Some(Reason::Uncalled))
        };
        let _new = found
            .types
            .insert(format!("{}\t{theorem}", entry.path), held);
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
        let mut cause = (!why.is_empty()).then_some(Reason::OtherCode);
        if !made_false.iter().any(|c| c.theorem == theorem) {
            cause = cause.or(Some(Reason::GotThrough));
            why.push("no break of the compiled code has shown it to be false".to_owned());
        }
        let settles = |s: &Settled| {
            s.module == module
                && (theorem == s.theorem || theorem.ends_with(&format!(".{}", s.theorem)))
        };
        let real = if !why.is_empty() {
            Type::Explanatory
        } else if gate.settled.iter().any(settles)
            || made_false
                .iter()
                .any(|c| c.theorem == theorem && c.is_ordinary())
        {
            Type::RealCode
        } else {
            why.push(CHOSEN.to_owned());
            cause = Some(Reason::Chosen);
            Type::ChosenInputs
        };
        why.sort();
        why.dedup();
        let _new = found
            .types
            .insert(format!("{}\t{theorem}", entry.path), (real, why, cause));
    }
    keep(found, repo, entry)
}

/// Where the rule stands that such a theorem breaks.
const RULE: &str =
    "What makes a proof real: docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-";

/// Every theorem that stands where it may not, then how many are of each type.
#[must_use]
pub fn text(judged: &[Judged]) -> String {
    let faults: Vec<String> = judged
        .iter()
        .filter_map(|j| Some(format!("{}: {}: {}", j.file, j.theorem, j.fault()?)))
        .collect();
    let failed = faults.len();
    let mut counts: BTreeMap<Type, usize> = BTreeMap::new();
    // Other people's theorems, which the kernel is tested with, are none of ours.
    let ours: Vec<&Judged> = judged.iter().filter(|j| j.kind != "fixture").collect();
    for one in &ours {
        let count = counts.entry(one.real).or_default();
        *count = count.saturating_add(1);
    }
    let promoted = ours.iter().filter(|j| j.promoted()).count();
    let passing = ours.iter().filter(|j| j.stands()).count();
    let refused = ours.iter().filter(|j| j.passes() && !j.stands()).count();
    let states: Vec<String> = ours.iter().map(|j| j.state()).collect();
    let table = counts
        .iter()
        .map(|(real, count)| format!("  {}: {count}", real.shown()));
    states
        .into_iter()
        .chain((failed > 0).then(|| "\nWrong:".to_owned()))
        .chain(faults)
        .chain((failed > 0).then(|| RULE.to_owned()))
        .chain([
            format!("{failed} theorems stand where they may not"),
            format!("{passing} of {} theorems pass the tool, and {promoted} of those count: two agents have signed them", ours.len()),
            format!("{refused} more are about shipped code and are refused: the line of each says why"),
            LIMIT.to_owned(),
        ])
        .chain(table)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}
