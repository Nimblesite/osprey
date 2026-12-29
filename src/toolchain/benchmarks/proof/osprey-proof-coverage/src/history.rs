//! [PROOF-GUARD-AUTHORS] Which session wrote a proof and which one signed it.
//!
//! Every pull request is squashed, so no commit of one is ever there afterwards. What
//! has to last stands in files: the signature with its hashes and breaks, and
//! [`AUTHORS`]. The commits of a pull request are asked while it is open: each line
//! that `main` doesn't have was brought by its signer, and each session that wrote on a
//! proof or its code is recorded. A change that breaks this doesn't merge.

use crate::{gates, signatures};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// What a session id starts with, in a commit and in a signature.
pub const SESSION: &str = "session_";
/// Who wrote on each proof file and on the code it is about: `file | session, session`.
pub const AUTHORS: &str = "scripts/proof/proof-guard/authors.txt";
/// What stands there for a file that no commit named a session for. It never goes, because
/// a later author says nothing about the earlier ones.
const UNKNOWN: &str = "unknown";
/// The branch that has only squashed commits.
const MAIN: &str = "refs/remotes/origin/main";
/// The first lines of [`AUTHORS`].
const HEAD: &str = "# [PROOF-GUARD-AUTHORS] Every session that wrote on a proof file or on the code it is about. None of them may sign it.
# A squash merge drops the commits that say so. `proof-coverage authors` writes this file: it adds, and never takes away.
# unknown: no commit named who wrote it, so nobody can sign.
# file | session, session
";

/// Who wrote on each file.
type Ledger = BTreeMap<String, BTreeSet<String>>;

/// The commits of the open change, and what `main` said before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The last commit that the change and `main` share. `None` when no `main` is known:
    /// then nothing is taken as checked before, and every commit there is gets asked.
    base: Option<String>,
}

impl Change {
    /// What `HEAD` adds to `main`.
    ///
    /// # Errors
    /// When git cannot run, or the two share no commit.
    pub fn of(repo: &Path) -> Result<Self, String> {
        let known = git(repo, &["for-each-ref", "--format=%(objectname)", MAIN], "")?;
        let main = known.trim();
        if main.is_empty() {
            return Ok(Self { base: None });
        }
        let base = git(repo, &["merge-base", main, "HEAD"], "")?;
        Ok(Self {
            base: Some(base.trim().to_owned()),
        })
    }

    /// Whether `signer` brought `line` to `file`, or `main` has it, where only what passed this got to.
    ///
    /// # Errors
    /// When git cannot run.
    pub fn brought(
        &self,
        repo: &Path,
        file: &str,
        line: &str,
        signer: &str,
    ) -> Result<bool, String> {
        if self.before(repo, file)?.lines().any(|l| l.trim() == line) {
            return Ok(true);
        }
        let messages = log(repo, &self.range(), &["-S", line], file)?;
        // The oldest commit is the last.
        Ok(messages
            .last()
            .is_some_and(|first| sessions(first).contains(signer)))
    }

    /// Who wrote on `files`, or why nobody can say it.
    ///
    /// # Errors
    /// When git or [`AUTHORS`] cannot be read.
    pub fn authors(
        &self,
        repo: &Path,
        files: &[&str],
    ) -> Result<Result<BTreeSet<String>, String>, String> {
        let recorded = recorded(repo)?;
        let mut found = BTreeSet::new();
        for file in files {
            if let Some(gap) = self.gap(repo, &recorded, file)? {
                return Ok(Err(gap));
            }
            let mut wrote = recorded.get(*file).cloned().unwrap_or_default();
            wrote.extend(named(repo, "HEAD", file)?);
            if wrote.is_empty() || wrote.contains(UNKNOWN) {
                return Ok(Err(format!("nobody knows who wrote {file}")));
            }
            found.extend(wrote);
        }
        Ok(Ok(found))
    }

    /// Everything about `files` that a squash would lose, because [`AUTHORS`] does not say it.
    ///
    /// # Errors
    /// When git or [`AUTHORS`] cannot be read.
    pub fn gaps(&self, repo: &Path, files: &BTreeSet<String>) -> Result<Vec<String>, String> {
        let recorded = recorded(repo)?;
        let gaps = files.iter().map(|file| self.gap(repo, &recorded, file));
        gaps.filter_map(Result::transpose).collect()
    }

    /// [`AUTHORS`] with everyone who wrote on `files`. Nobody who stood there goes.
    ///
    /// # Errors
    /// When git or [`AUTHORS`] cannot be read.
    pub fn ledger(&self, repo: &Path, files: &BTreeSet<String>) -> Result<String, String> {
        let mut all = recorded(repo)?;
        for (file, sessions) in parsed(&self.before(repo, AUTHORS)?)? {
            all.entry(file).or_default().extend(sessions);
        }
        for file in files {
            let wrote = all.entry(file.clone()).or_default();
            wrote.extend(named(repo, "HEAD", file)?);
            if wrote.is_empty() {
                let _new = wrote.insert(UNKNOWN.to_owned());
            }
        }
        let lines = all.into_iter().map(|(file, sessions)| {
            let names: Vec<String> = sessions.into_iter().collect();
            let names = names.join(", ");
            format!("{file} | {names}\n")
        });
        Ok(HEAD.to_owned() + &lines.collect::<String>())
    }

    /// What a squash of this change would lose about `file`. The commits on `main` stay, and are read each time.
    fn gap(&self, repo: &Path, recorded: &Ledger, file: &str) -> Result<Option<String>, String> {
        if self.base.is_none() {
            // Every commit is there to be asked, so nothing can be lost.
            return Ok(None);
        }
        let Some(known) = recorded.get(file) else {
            return Ok(Some(format!("{AUTHORS} does not say who wrote {file}")));
        };
        let before = parsed(&self.before(repo, AUTHORS)?)?;
        let mut wrote = named(repo, &self.range(), file)?;
        wrote.extend(before.get(file).cloned().unwrap_or_default());
        let missing: Vec<&str> = wrote.difference(known).map(String::as_str).collect();
        Ok((!missing.is_empty()).then(|| {
            format!(
                "{AUTHORS} does not say that {} wrote on {file}",
                missing.join(", ")
            )
        }))
    }

    /// `file` as `main` had it, and nothing when it had none.
    fn before(&self, repo: &Path, file: &str) -> Result<String, String> {
        let Some(base) = &self.base else {
            return Ok(String::new());
        };
        if git(repo, &["ls-tree", "--full-tree", base, "--", file], "")?.is_empty() {
            return Ok(String::new());
        }
        git(repo, &["show", &format!("{base}:{file}")], "")
    }

    /// The commits that `main` doesn't have.
    fn range(&self) -> String {
        self.base
            .as_ref()
            .map_or_else(|| "HEAD".to_owned(), |base| format!("{base}..HEAD"))
    }
}

/// The sessions that the commits of `range` on `file` name.
fn named(repo: &Path, range: &str, file: &str) -> Result<BTreeSet<String>, String> {
    let messages = log(repo, range, &[], file)?;
    Ok(messages.iter().flat_map(|one| sessions(one)).collect())
}

/// The messages of the commits of `range` on `file`, the newest first.
fn log(repo: &Path, range: &str, what: &[&str], file: &str) -> Result<Vec<String>, String> {
    let args = [&["log", "--format=%B%x00"], what, &[range, "--", file]].concat();
    let text = git(repo, &args, "")?;
    let messages = text.split('\0').map(str::trim);
    Ok(messages
        .filter(|one| !one.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Writes [`AUTHORS`] for every proof and the code it is about.
///
/// # Errors
/// When git, the manifest or [`AUTHORS`] cannot be read or written.
pub fn record(repo: &Path) -> Result<String, String> {
    let files = signatures::written(repo, &gates::load(repo)?)?;
    let text = Change::of(repo)?.ledger(repo, &files)?;
    std::fs::write(repo.join(AUTHORS), text).map_err(|e| format!("{AUTHORS}: {e}"))?;
    Ok(format!("wrote {AUTHORS}\n{}", unknown(&recorded(repo)?)))
}

/// Says of each file that nobody knows who wrote it.
fn unknown(recorded: &Ledger) -> String {
    let files = recorded.iter().filter(|(_, who)| who.contains(UNKNOWN));
    files
        .flat_map(|(file, _)| {
            [
                "nobody knows who wrote ",
                file,
                ": no signature about it counts\n",
            ]
        })
        .collect()
}

/// Holds only when a squash of this change loses no author.
///
/// # Errors
/// When [`AUTHORS`] leaves somebody out, or it, git or the manifest cannot be read.
pub fn check(repo: &Path) -> Result<String, String> {
    let files = signatures::written(repo, &gates::load(repo)?)?;
    let change = Change::of(repo)?;
    let gaps = change.gaps(repo, &files)?;
    if gaps.is_empty() {
        return Ok(format!(
            "a squash of this change loses no author\n{}",
            unknown(&recorded(repo)?)
        ));
    }
    Err(format!(
        "{}\nA squash merge would lose this. Run `target/release/proof-coverage authors` and commit {AUTHORS}.",
        gaps.join("\n")
    ))
}

/// What [`AUTHORS`] says now.
fn recorded(repo: &Path) -> Result<Ledger, String> {
    let file = repo.join(AUTHORS);
    if file.is_file() {
        parsed(&gates::read(&file)?)
    } else {
        Ok(Ledger::new())
    }
}

fn parsed(text: &str) -> Result<Ledger, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let wrong = || format!("{AUTHORS}: not `file | session, session`: {line}");
            let (file, names) = line.split_once(" | ").ok_or_else(wrong)?;
            let names: BTreeSet<String> = names.split(", ").map(str::to_owned).collect();
            if names
                .iter()
                .all(|one| one == UNKNOWN || one.starts_with(SESSION))
            {
                Ok((file.to_owned(), names))
            } else {
                Err(wrong())
            }
        })
        .collect()
}

/// Every session id in the message of a commit.
fn sessions(message: &str) -> BTreeSet<String> {
    message
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| word.starts_with(SESSION))
        .map(str::to_owned)
        .collect()
}

/// What git prints.
///
/// # Errors
/// When git cannot run or refuses.
pub fn git(repo: &Path, args: &[&str], input: &str) -> Result<String, String> {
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
