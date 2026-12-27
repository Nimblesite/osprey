//! [PROOF-COVERAGE-RELEASE] A proof about the C runtime counts only when it is
//! about what ships. A gate proves the IR that one compiler makes under the
//! gate's own command. So its function counts only if
//!
//! - the release build's own commands (`scripts/proof/release-ir.sh`) give the
//!   same IR for it, and for everything it calls, in every archive that holds it;
//! - every release target is built for the gate's triple with the gate's very
//!   compiler, as the published archives say ([`BUILDS`]).
//!
//! What cannot be confirmed stays in the total, unproven.

use crate::evidence;
use crate::gates::{read, Gate};
use crate::ir_text::Module;
use crate::report::{Function, Report};
use crate::units::{relative, sorted_entries};
use std::path::{Path, PathBuf};

/// `target | triple | compiler` for each release target, from the archives of
/// the last release (`scripts/proof/record-release-builds.sh`).
pub const BUILDS: &str = "scripts/proof/release-builds.txt";
/// The IR that the release build's own commands give for the gates' C files.
pub const RELEASE_IR: &str = "target/proof/release";

#[derive(Debug)]
struct Build {
    target: String,
    triple: String,
    compiler: String,
}

/// One runtime gate's IR beside the same C file's in every release archive.
#[derive(Debug)]
struct Compared<'a> {
    gate: &'a str,
    proved: Module,
    shipped: Vec<Module>,
}

impl Compared<'_> {
    fn same(&self, function: &str) -> bool {
        let proved = self.proved.reached_from(function);
        proved.is_some()
            && self
                .shipped
                .iter()
                .all(|module| module.reached_from(function) == proved)
    }
}

/// What every release target ships, beside what the runtime gates prove.
#[derive(Debug)]
pub struct Release<'a> {
    builds: Vec<Build>,
    compared: Vec<Compared<'a>>,
}

impl<'a> Release<'a> {
    /// # Errors
    /// When the list of release builds, a gate's IR or the release IR of its C
    /// file is missing: nothing is then known about what ships.
    pub fn load(repo: &Path, gates: &'a [Gate]) -> Result<Self, String> {
        Ok(Self {
            builds: builds(&read(&repo.join(BUILDS))?)?,
            compared: compared(repo, gates)?,
        })
    }

    fn of(&self, gate: &str) -> Option<&Compared<'a>> {
        self.compared.iter().find(|c| c.gate == gate)
    }

    /// Whether the release build's own commands make the very code of `function`
    /// that `gate` is about, whichever compiler runs them. True for a program.
    #[must_use]
    pub fn ships(&self, gate: &str, function: &str) -> bool {
        self.of(gate).is_none_or(|c| c.same(function))
    }

    /// The release targets that ship `function` exactly as `gate` proves it.
    fn targets(&self, gate: &str, function: &str) -> Vec<String> {
        let same = self.of(gate).filter(|c| c.same(function));
        let built = |b: &&Build| {
            same.is_some_and(|c| c.proved.triple == b.triple && c.proved.compiler == b.compiler)
        };
        let theirs = self.builds.iter().filter(built);
        theirs.map(|b| b.target.clone()).collect()
    }

    /// Why what `gate` proves about `function` is not about what ships, or
    /// nothing when it is, and when the gate is not about the C runtime.
    #[must_use]
    pub fn refusal(&self, gate: &str, function: &str) -> Option<String> {
        let compared = self.of(gate)?;
        if compared.proved.reached_from(function).is_none() {
            return Some(format!("{gate} has no IR of {function}"));
        }
        if compared
            .shipped
            .iter()
            .any(|m| m.reached_from(function).is_none())
        {
            return Some(format!("{function} is inlined away in the release build"));
        }
        if !compared.same(function) {
            return Some(format!(
                "the release build compiles {function} to other code"
            ));
        }
        let on = self.targets(gate, function);
        let other = self.builds.iter().filter(|b| !on.contains(&b.target));
        let other: Vec<String> = other
            .map(|b| format!("{} ({})", b.target, b.compiler))
            .collect();
        (!other.is_empty()).then(|| {
            format!(
                "{function} is proven as {} compiles it, and another compiler builds {}",
                compared.proved.compiler,
                other.join(", ")
            )
        })
    }
}

/// `report` of the C runtime with every proof that is not about the release
/// builds in no score.
#[must_use]
pub fn confirmed(report: Report, release: &Release<'_>) -> Report {
    let functions = report
        .functions
        .into_iter()
        .map(|function| confirm(function, release))
        .collect();
    Report {
        release_targets: release.builds.iter().map(|b| b.target.clone()).collect(),
        ..Report::new(report.unit, report.kind, functions)
    }
}

fn confirm(mut function: Function, release: &Release<'_>) -> Function {
    let name = function.name.clone();
    let proofs = std::mem::take(&mut function.proofs);
    for gate in proofs {
        function.same_ir |= release.of(&gate).is_some_and(|c| c.same(&name));
        function.targets.extend(release.targets(&gate, &name));
        match release.refusal(&gate, &name) {
            Some(why) => {
                function.other_build.push(gate);
                function.because.push(why);
            }
            None => function.proofs.push(gate),
        }
    }
    function.targets.sort();
    function.targets.dedup();
    function
}

fn builds(text: &str) -> Result<Vec<Build>, String> {
    let found = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| {
            let mut fields = line.splitn(3, " | ").map(|f| f.trim().to_owned());
            match (fields.next(), fields.next(), fields.next()) {
                (Some(target), Some(triple), Some(compiler)) => Ok(Build {
                    target,
                    triple,
                    compiler,
                }),
                _ => Err(format!(
                    "{BUILDS}: not `target | triple | compiler`: {line}"
                )),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if found.is_empty() {
        return Err(format!("{BUILDS} lists no release target"));
    }
    Ok(found)
}

/// Every `.ll` file under `dir`; an archive's own objects are in a folder.
fn modules(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .flat_map(|path| {
            if path.is_dir() {
                modules(&path)
            } else {
                vec![path]
            }
        })
        .filter(|path| path.extension().is_some_and(|e| e == "ll"))
        .collect()
}

fn compared<'a>(repo: &Path, gates: &'a [Gate]) -> Result<Vec<Compared<'a>>, String> {
    let released = modules(&repo.join(RELEASE_IR))
        .iter()
        .map(|file| evidence::read(repo, &relative(repo, file)).map(|text| Module::parse(&text)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut found = Vec::new();
    for gate in gates {
        let Some((file, ir)) = gate.runtime() else {
            continue;
        };
        // The archives here are not for Windows: what builds that release is in `BUILDS`.
        let shipped: Vec<Module> = released
            .iter()
            .filter(|_| !gate.for_windows())
            .filter(|m| Path::new(&m.source).file_name() == Path::new(file).file_name())
            .cloned()
            .collect();
        if shipped.is_empty() && !gate.for_windows() {
            return Err(format!(
                "no release IR of {file} in {RELEASE_IR}; run scripts/proof/release-ir.sh first"
            ));
        }
        let proved = Module::parse(&evidence::read(repo, ir)?);
        if Path::new(&proved.source).file_name() != Path::new(file).file_name() {
            return Err(format!(
                "{ir} is the IR of {}, not of {file}",
                proved.source
            ));
        }
        found.push(Compared {
            gate: &gate.name,
            proved,
            shipped,
        });
    }
    Ok(found)
}
