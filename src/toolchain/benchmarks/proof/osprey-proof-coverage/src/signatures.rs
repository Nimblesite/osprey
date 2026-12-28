//! [PROOF-GUARD-SIGNED] A theorem counts only when this run passes it and two
//! agents have signed it as falsifiable and linked to the code that ships.
//!
//! A signature is no stored result. It names what was signed by its hash, so a
//! changed proof or changed code voids it, and it brings a break of the shipped
//! code. Every run applies that break, and the theorem has to become false.
//!
//! A session id in a commit is only a claim. It stops careless and stale
//! signatures, and nobody who sets out to lie. The breaks carry the weight.

use crate::answers;
use crate::assumptions;
use crate::breaks;
use crate::evidence;
use crate::gates::{self, read, Gate};
use crate::generated::{stem, without_comments};
use crate::manifest::{self, Entry};
use crate::{refusals, vacuous};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// What a signature is, and `| adds: ...` for a theorem that the tool takes for its definition written again.
const FORM: &str = "proof file#theorem | function | signer | proof hash | code hash | break | input | lazy: break input | given: what makes each assumption true | proves: what it says of the shipped code | valid: why that holds";
/// What the field begins with that brings wrong code inside every limit [PROOF-GUARD-VACUOUS].
const LAZY: &str = "lazy:";
/// What the field begins with that names the code behind each assumption [PROOF-GUARD-ASSUMES].
const GIVEN: &str = "given:";
/// What it says for a theorem that assumes nothing.
const NO_ASSUMPTION: &str = "none";
/// What the two fields begin with that explain the signature to a reader [PROOF-GUARD-COMMENT].
const PROVES: &str = "proves:";
const VALID: &str = "valid:";
/// Fewer words than this explain nothing.
const COMMENT_WORDS: usize = 8;
/// Why a signature with somebody else's words is void.
const COPIED: &str = "its comment is another signer's, word for word";
/// The file with one of those on each line.
pub const SIGNATURES: &str = "scripts/proof/proof-guard/signatures.txt";
/// The folder of the patches that signers break the code with.
const BREAKS: &str = "scripts/proof/proof-guard/signed-breaks/";
/// What this run's own use of each break found out: `proof file#theorem`, signer,
/// `false` or why the theorem survived, the hash of the broken code, the types of the
/// function's parameters, which the run reads from the function, and the hash of the lazy code.
pub const APPLIED: &str = "target/proof/breaks/signed.txt";
/// What the last field of a signature begins with when it says what the theorem adds.
const ADDS: &str = "adds:";
/// Why a signature without that field is void for some theorems [PROOF-GUARD-RESTATES].
const RESTATES: &str = "the theorem looks like its definition written again, and the signature does not say what it adds";
/// Why a theorem counts for nothing when its comment has no line `If false: ...`.
const UNEXPLAINED: &str = "its comment does not say what goes wrong for a user if it is false";
/// How many agents have to sign.
const NEEDED: usize = 2;
/// What a session id starts with, in a commit and in a signature.
const SESSION: &str = "session_";
/// What every list of signatures has to say about them.
pub const LIMIT: &str = "A signer's session id is only a claim: the breaks and the checks of this run carry the weight.";

/// One line of [`SIGNATURES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// `proof file#theorem`, with the theorem's full name.
    pub theorem: String,
    /// The function that the break changes.
    pub function: String,
    /// The session that signed.
    pub signer: String,
    proof_hash: String,
    code_hash: String,
    /// The patch, in [`BREAKS`].
    pub patch: String,
    /// The arguments for which the patch changes the answer.
    pub input: String,
    /// Wrong code that stays inside every limit, which the theorem has to refuse too: its patch and input.
    lazy: String,
    /// What makes each assumption of the theorem true in the shipped code, as the signer read it there.
    given: BTreeSet<String>,
    /// What the theorem proves about the shipped code and why that is valid, in the signer's words.
    comment: [String; 2],
    /// What the theorem says that the code does not say itself, in the signer's words.
    adds: Option<String>,
    line: String,
}

/// Why no signature can make a theorem count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flaw {
    /// An auditor refused it.
    Refused,
    /// It assumes something that the shipped code is not shown to check [PROOF-GUARD-ASSUMES].
    Unbacked,
    /// It accepts useless code [PROOF-GUARD-VACUOUS].
    Vacuous,
    /// Its comment has no line `If false: ...`.
    Unexplained,
}

/// What the signatures of one theorem are worth in this run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// What is wrong with the theorem itself. No signature outweighs that.
    pub flaw: Option<Flaw>,
    /// Who signed it, when the signature holds.
    pub signed: Vec<String>,
    /// Each signature that does not hold, as `signer: why`.
    pub rejected: Vec<String>,
    /// Why it does not count.
    pub why: Vec<String>,
}

impl Standing {
    /// Whether enough agents have signed.
    #[must_use]
    pub const fn counts(&self) -> bool {
        self.why.is_empty()
    }

    fn flawed(flaw: Flaw, why: String) -> Self {
        Self {
            flaw: Some(flaw),
            why: vec![why],
            ..Self::default()
        }
    }

    fn reject(&mut self, signer: &str, why: &str) {
        self.rejected.push(format!("{signer}: {why}"));
        self.why
            .push(format!("the signature of {signer} is void: {why}"));
    }
}

/// What a run found out when it applied the breaks of one signature.
struct Applied {
    /// The hash of the broken code.
    code: String,
    /// The types of what the function takes.
    types: String,
    /// The hash of the lazy code.
    lazy: String,
}

/// All signatures, and what has to be known to check them.
#[derive(Debug, Default)]
pub struct Book {
    all: Vec<Signature>,
    /// Why each refused theorem is worth nothing, by its full name.
    refused: BTreeMap<String, String>,
}

impl Book {
    /// Every signature in the repository. Without the file there is none.
    ///
    /// # Errors
    /// When a line is not a signature, or its break is not where breaks belong.
    pub fn load(repo: &Path) -> Result<Self, String> {
        let file = repo.join(SIGNATURES);
        if !file.is_file() {
            return Ok(Self::default());
        }
        let text = read(&file)?;
        Ok(Self {
            all: Self::parsed(&text)?,
            refused: text.lines().flat_map(refusals::of).collect(),
        })
    }

    /// The signatures in `text`, one on each line that is no comment.
    ///
    /// # Errors
    /// When a line is not a signature, or its break is not where breaks belong.
    pub fn parsed(text: &str) -> Result<Vec<Signature>, String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(signature)
            .collect()
    }

    /// Every theorem that somebody signed.
    pub fn theorems(&self) -> impl Iterator<Item = &str> {
        self.all.iter().map(|s| s.theorem.as_str())
    }

    /// What the signatures of `theorem` in the proof file `entry` are worth.
    ///
    /// # Errors
    /// When git or a file that was signed cannot be read.
    pub fn standing(
        &self,
        repo: &Path,
        entry: &Entry,
        gates: &[Gate],
        theorem: &str,
    ) -> Result<Standing, String> {
        let key = format!("{}#{theorem}", entry.path);
        let signatures: Vec<&Signature> = self.all.iter().filter(|s| s.theorem == key).collect();
        if let Some(found) = self.flawed(repo, entry, gates, theorem, signatures.is_empty())? {
            return Ok(found);
        }
        let mut standing = Standing::default();
        let mut broken = BTreeSet::new();
        let mut ordinary = false;
        let mut rows = BTreeSet::new();
        if signatures.is_empty() {
            standing.why.push("nobody signed it".to_owned());
            return Ok(standing);
        }
        let signed = Signed::of(repo, entry, gates)?;
        let applied = applied(repo)?;
        let restates = answers::restates(repo, stem(&entry.path), theorem)?;
        for one in signatures {
            if restates && one.adds.is_none() {
                standing.reject(&one.signer, RESTATES);
                continue;
            }
            if self.copies(one) {
                standing.reject(&one.signer, COPIED);
                continue;
            }
            match signed.fault(repo, one, &applied)? {
                Err(why) => standing.reject(&one.signer, &why),
                Ok(_) if standing.signed.contains(&one.signer) => {}
                Ok(found)
                    if ![&found.code, &found.lazy]
                        .into_iter()
                        .all(|one| broken.insert(one.clone())) =>
                {
                    standing.reject(&one.signer, "its break makes the same code as another one");
                }
                Ok(Applied { types, .. }) => {
                    standing.signed.push(one.signer.clone());
                    if only_flags(&types) {
                        let _new = rows.insert(one.input.split_whitespace().collect::<Vec<_>>());
                    } else {
                        ordinary = ordinary || shows_ordinary(&types, &one.input);
                    }
                }
            }
        }
        if standing.signed.len() < NEEDED {
            standing.why.push(format!(
                "{} of {NEEDED} agents have signed it",
                standing.signed.len()
            ));
        } else if ordinary || rows.len() >= NEEDED {
            // Enough hold, so a void one beside them changes nothing.
            standing.why.clear();
        } else if rows.is_empty() {
            standing
                .why
                .push("no break changes the answer for an ordinary input".to_owned());
        } else {
            standing
                .why
                .push("both breaks change the answer for the same flags".to_owned());
        }
        Ok(standing)
    }

    /// Whether another signer of the same theorem explains it in the same words.
    fn copies(&self, one: &Signature) -> bool {
        let same = |(a, b): (&String, &String)| a == b;
        self.all
            .iter()
            .filter(|other| other.theorem == one.theorem && other.signer != one.signer)
            .any(|other| one.comment.iter().zip(&other.comment).any(same))
    }

    /// What is wrong with the theorem whoever signs it.
    fn flawed(
        &self,
        repo: &Path,
        entry: &Entry,
        gates: &[Gate],
        theorem: &str,
        unsigned: bool,
    ) -> Result<Option<Standing>, String> {
        // A proof file that nobody asked about in this run has no answer, and no signature to hold up.
        let known = |found: Result<Option<String>, String>| match found {
            Err(_) if unsigned => Ok(None),
            found => found,
        };
        if let Some(why) = self.refused.get(theorem) {
            let why = format!("an auditor refused it: {why}");
            return Ok(Some(Standing::flawed(Flaw::Refused, why)));
        }
        if let Some(why) = known(assumptions::unbacked(repo, entry, theorem))? {
            return Ok(Some(Standing::flawed(Flaw::Unbacked, why)));
        }
        if let Some(why) = known(vacuous::accepts(repo, entry, gates, theorem))? {
            return Ok(Some(Standing::flawed(Flaw::Vacuous, why)));
        }
        let unexplained = !unsigned && answers::unexplained(repo, stem(&entry.path), theorem)?;
        Ok(unexplained.then(|| Standing::flawed(Flaw::Unexplained, UNEXPLAINED.to_owned())))
    }
}

/// Which theorems of the proof files count [PROOF-GUARD-SIGNED].
#[derive(Debug)]
pub struct Counted<'a> {
    repo: &'a Path,
    gates: &'a [Gate],
    entries: Vec<Entry>,
    book: Book,
}

impl<'a> Counted<'a> {
    /// Everything that has to be known to say it.
    ///
    /// # Errors
    /// When the manifest or a signature cannot be read.
    pub fn load(repo: &'a Path, gates: &'a [Gate]) -> Result<Self, String> {
        Ok(Self {
            repo,
            gates,
            entries: manifest::load(repo)?,
            book: Book::load(repo)?,
        })
    }

    /// What the signatures of `theorem` in the proof file `path` are worth.
    ///
    /// # Errors
    /// When git or a file that was signed cannot be read.
    pub fn standing(&self, path: &str, theorem: &str) -> Result<Standing, String> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.path == path)
            .ok_or_else(|| format!("{path} has no line in {}", manifest::MANIFEST))?;
        self.book.standing(self.repo, entry, self.gates, theorem)
    }

    /// Whether `theorem` counts in one of the proof files `paths`.
    ///
    /// # Errors
    /// When git or a file that was signed cannot be read.
    pub fn any(&self, paths: &[String], theorem: &str) -> Result<bool, String> {
        for path in paths {
            if self.standing(path, theorem)?.counts() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Every theorem that somebody signed, as `proof file#theorem`.
    pub fn signed(&self) -> impl Iterator<Item = &str> {
        self.book.theorems()
    }
}

fn signature(line: &str) -> Result<Signature, String> {
    let fields: Vec<&str> = line.split(" | ").map(str::trim).collect();
    let (fields, adds) = match fields.split_last() {
        Some((last, before)) if last.starts_with(ADDS) => (before, last.strip_prefix(ADDS)),
        _ => (fields.as_slice(), None),
    };
    let [theorem, function, signer, proof_hash, code_hash, patch, input, lazy, given, proves, valid] =
        fields
    else {
        return Err(format!("{SIGNATURES}: not `{FORM}`: {line}"));
    };
    let (Some(lazy), Some(given)) = (lazy.strip_prefix(LAZY), given.strip_prefix(GIVEN)) else {
        return Err(format!("{SIGNATURES}: not `{FORM}`: {line}"));
    };
    let (lazy, given) = (lazy.trim(), given.trim());
    let comment = [
        explained(proves, PROVES, line)?,
        explained(valid, VALID, line)?,
    ];
    if !signer.starts_with(SESSION) {
        return Err(format!(
            "{SIGNATURES}: the signer is a session id, `{SESSION}...`: {line}"
        ));
    }
    if [*patch, lazy]
        .iter()
        .any(|one| !one.starts_with(BREAKS) || one.contains(".."))
    {
        return Err(format!(
            "{SIGNATURES}: a break is a patch in {BREAKS}: {line}"
        ));
    }
    let own = |field: &&str| (*field).to_owned();
    Ok(Signature {
        theorem: own(theorem),
        function: own(function),
        signer: own(signer),
        proof_hash: own(proof_hash),
        code_hash: own(code_hash),
        patch: own(patch),
        input: own(input),
        lazy: lazy.to_owned(),
        given: given
            .split(", ")
            .filter(|one| !one.is_empty() && *one != NO_ASSUMPTION)
            .map(str::to_owned)
            .collect(),
        comment,
        adds: adds
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned),
        line: line.to_owned(),
    })
}

/// The words of a field that begins with `label`, however they are spaced and capitalised.
fn explained(field: &str, label: &str, line: &str) -> Result<String, String> {
    let words: Vec<String> = field
        .strip_prefix(label)
        .ok_or_else(|| format!("{SIGNATURES}: not `{FORM}`: {line}"))?
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    if words.len() < COMMENT_WORDS {
        return Err(format!(
            "{SIGNATURES}: `{label}` explains nothing in fewer than {COMMENT_WORDS} words: {line}"
        ));
    }
    Ok(words.join(" "))
}

/// The files among the proofs that the Lean `text` imports.
fn beside(repo: &Path, text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("import "))
        .map(|name| format!("{}/{}.lean", gates::LEAN_DIR, name.trim().replace('.', "/")))
        .filter(|file| repo.join(file).is_file())
        .collect()
}

/// What somebody signs when they sign a theorem of one proof file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    /// The hash of the proof file and of every library file under it.
    pub proof_hash: String,
    /// The hash of the code that ships, as the theorems see it.
    pub code_hash: String,
    /// By theorem, the hash of what it says and the hash of the definitions that it
    /// speaks of, as Lean holds them. Nothing beside them in either file counts.
    pub claims: BTreeMap<String, (String, String)>,
    /// Every session that wrote on the proof or on that code.
    authors: BTreeSet<String>,
}

impl Signed {
    /// For the proof file `entry`.
    ///
    /// # Errors
    /// When git or one of the files cannot be read.
    pub fn of(repo: &Path, entry: &Entry, gates: &[Gate]) -> Result<Self, String> {
        let (written, code) = if entry.kind == manifest::PROVES_SOURCE {
            let mut code = without_comments(&read(&repo.join(&entry.evidence))?);
            // What the source itself is written with.
            let used: Vec<String> = beside(repo, &code);
            for file in used {
                code.push_str(&without_comments(&read(&repo.join(file))?));
            }
            (entry.evidence.clone(), code)
        } else {
            let gate = gates
                .iter()
                .find(|g| g.modules.contains(&entry.path))
                .ok_or_else(|| format!("{}: no gate proves it", entry.path))?;
            let mut code = String::new();
            for file in &gate.emitted {
                code.push_str(&evidence::read(repo, file)?);
            }
            let from = match &gate.target {
                gates::Target::Runtime { file, .. } => file,
                gates::Target::Program { program, .. } => program,
            };
            (from.clone(), code)
        };
        let mut proof = String::new();
        let mut files = vec![entry.path.clone()];
        let mut at = 0;
        while let Some(file) = files.get(at).cloned() {
            at = at.saturating_add(1);
            let text = without_comments(&read(&repo.join(&file))?);
            for file in beside(repo, &text) {
                if !files.contains(&file) {
                    files.push(file);
                }
            }
            proof.push_str(&text);
        }
        let messages = git(
            repo,
            &["log", "--format=%B", "--", &entry.path, &written],
            "",
        )?;
        Ok(Self {
            proof_hash: hash(repo, &proof)?,
            code_hash: hash(repo, &code)?,
            claims: claims(repo, entry)?,
            authors: sessions(&messages),
        })
    }

    /// What this run found out about the breaks of `one`, or why it is void.
    fn fault(
        &self,
        repo: &Path,
        one: &Signature,
        applied: &str,
    ) -> Result<Result<Applied, String>, String> {
        let void = |why: &str| Ok(Err(why.to_owned()));
        // A signature names the whole files, or only what its theorem says and speaks of.
        let name = one.theorem.split_once('#').map_or("", |(_, name)| name);
        let (says, speaks_of) = self.claims.get(name).map_or(("", ""), |(a, b)| (a, b));
        if one.proof_hash != self.proof_hash && one.proof_hash != says {
            return void("the proof has changed since");
        }
        if one.code_hash != self.code_hash && one.code_hash != speaks_of {
            return void("the code has changed since");
        }
        if self.authors.contains(&one.signer) {
            return void("the signer wrote on the proof or on the code");
        }
        // The oldest commit that brought this very line.
        let messages = git(
            repo,
            &[
                "log",
                "--format=%H%n%B%x00",
                "-S",
                &one.line,
                "--",
                SIGNATURES,
            ],
            "",
        )?;
        let first = messages
            .trim_end_matches(['\0', '\n'])
            .rsplit('\0')
            .next()
            .unwrap_or_default();
        if !sessions(first).contains(&one.signer) {
            return void("another session committed it, or nobody did");
        }
        let path = one.theorem.split_once('#').map_or("", |(path, _)| path);
        let needed = assumptions::backings(repo, stem(path), name)?;
        if one.given != needed {
            let needed: Vec<String> = needed.into_iter().collect();
            return Ok(Err(format!(
                "it has to name what makes each assumption true, `{GIVEN} {}`",
                if needed.is_empty() {
                    NO_ASSUMPTION.to_owned()
                } else {
                    needed.join(", ")
                }
            )));
        }
        let mine = format!("{}\t{}\t", one.theorem, one.signer);
        let found = applied.lines().find_map(|l| l.strip_prefix(&mine));
        match found.map(|rest| rest.split_once('\t').unwrap_or((rest, ""))) {
            Some((breaks::FALSE, rest)) => {
                let mut rest = rest.split('\t');
                let mut next = || rest.next().unwrap_or_default().to_owned();
                Ok(Ok(Applied {
                    code: next(),
                    types: next(),
                    lazy: next(),
                }))
            }
            Some((why, _)) => void(why),
            None => void("this run did not apply its break"),
        }
    }
}

/// What the guard's auditor spelled out for each theorem of `entry` in this run. Before a run there is nothing.
fn claims(repo: &Path, entry: &Entry) -> Result<BTreeMap<String, (String, String)>, String> {
    let told = answers::lines(repo, stem(&entry.path), "claim").unwrap_or_default();
    let mut found = BTreeMap::new();
    for (theorem, texts) in told {
        if let [says, speaks_of] = texts.as_slice() {
            let _old = found.insert(theorem, (hash(repo, says)?, hash(repo, speaks_of)?));
        }
    }
    Ok(found)
}

fn applied(repo: &Path) -> Result<String, String> {
    if repo.join(APPLIED).is_file() {
        evidence::read(repo, APPLIED)
    } else {
        Ok(String::new())
    }
}

/// Every session id in the messages of some commits.
fn sessions(messages: &str) -> BTreeSet<String> {
    messages
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| word.starts_with(SESSION))
        .map(str::to_owned)
        .collect()
}

/// Whether a function with parameters of these types takes flags and nothing else.
/// It has no ordinary input, so its breaks have to change different answers.
fn only_flags(types: &str) -> bool {
    let mut types = types.split_whitespace().peekable();
    types.peek().is_some() && types.all(|t| t == "Bool" || t == "i1")
}

/// Whether a break changes the answer for an ordinary input. What a function that takes
/// nothing works on is a state with flags in it, so one ordinary number there is enough.
fn shows_ordinary(types: &str, input: &str) -> bool {
    if types.trim().is_empty() {
        input.trim().is_empty() || input.split_whitespace().any(is_ordinary)
    } else {
        is_ordinary(operands(types, input))
    }
}

/// `input` without the width that a function over words of any width takes first.
/// Every width that programs have is a power of two, and it is no operand.
#[must_use]
pub fn operands<'a>(types: &str, input: &'a str) -> &'a str {
    if types.starts_with("Nat BitVec") {
        input.split_once(' ').map_or(input, |(_, rest)| rest)
    } else {
        input
    }
}

/// Whether nothing in `input` is a number that rules turn on: zero, one, a power
/// of two or the end of a type.
#[must_use]
pub fn is_ordinary(input: &str) -> bool {
    input.split_whitespace().all(|word| {
        word.parse::<i128>().map_or(true, |number| {
            let size = number.unsigned_abs();
            size > 1
                && !size.is_power_of_two()
                && !(size > 100 && size.saturating_add(1).is_power_of_two())
        })
    })
}

/// The hash of `text` without its blank lines, which a comment that was taken out leaves.
///
/// # Errors
/// When git cannot run.
pub fn hash(repo: &Path, text: &str) -> Result<String, String> {
    let lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    let text: String = lines.flat_map(|l| [l, "\n"]).collect();
    git(repo, &["hash-object", "--stdin"], &text).map(|h| h.trim().to_owned())
}

fn git(repo: &Path, args: &[&str], input: &str) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("git {}: {e}", args.join(" "));
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(&e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).map_err(|e| failed(&e))?;
    }
    let output = child.wait_with_output().map_err(|e| failed(&e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(failed(&String::from_utf8_lossy(&output.stderr).trim()))
    }
}
