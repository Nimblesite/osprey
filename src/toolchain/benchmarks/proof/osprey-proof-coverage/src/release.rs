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

struct Build {
    target: String,
    triple: String,
    compiler: String,
}

/// One runtime gate's IR beside the same C file's in every release archive.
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

/// `report` of the C runtime with every proof that is not about the release
/// builds in no score.
///
/// # Errors
/// When the list of release builds, a gate's IR or the release IR of its C file
/// is missing: nothing is then known about what ships.
pub fn confirmed(repo: &Path, report: Report, gates: &[Gate]) -> Result<Report, String> {
    let builds = builds(&read(&repo.join(BUILDS))?)?;
    let compared = compared(repo, gates)?;
    let functions = report
        .functions
        .into_iter()
        .map(|function| confirm(function, &compared, &builds))
        .collect();
    Ok(Report {
        release_targets: builds.into_iter().map(|b| b.target).collect(),
        ..Report::new(report.unit, report.kind, functions)
    })
}

fn confirm(mut function: Function, compared: &[Compared<'_>], builds: &[Build]) -> Function {
    let same: Vec<&Compared<'_>> = compared
        .iter()
        .filter(|c| function.proofs.iter().any(|p| p == c.gate) && c.same(&function.name))
        .collect();
    function.same_ir = !same.is_empty();
    function.targets = builds
        .iter()
        .filter(|b| {
            same.iter()
                .any(|c| c.proved.triple == b.triple && c.proved.compiler == b.compiler)
        })
        .map(|b| b.target.clone())
        .collect();
    if function.targets.len() < builds.len() {
        function.other_build.append(&mut function.proofs);
    }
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
        let shipped: Vec<Module> = released
            .iter()
            .filter(|m| Path::new(&m.source).file_name() == Path::new(file).file_name())
            .cloned()
            .collect();
        if shipped.is_empty() {
            return Err(format!(
                "no release IR of {file} in {RELEASE_IR}; run scripts/proof/release-ir.sh first"
            ));
        }
        let proved = Module::parse(&evidence::read(repo, ir)?);
        if Path::new(&proved.source).file_name() != Path::new(file).file_name() {
            return Err(format!("{ir} is the IR of {}, not of {file}", proved.source));
        }
        found.push(Compared {
            gate: &gate.name,
            proved,
            shipped,
        });
    }
    Ok(found)
}
