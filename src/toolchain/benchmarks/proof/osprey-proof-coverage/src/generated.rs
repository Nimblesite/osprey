//! [PROOF-COVERAGE-GENERATED] Osprey packages, and the part of them that is
//! correct by construction: `osprey math` generates it from a Lean `source`
//! file whose theorems hold for the very definitions that ship. A definition
//! counts when a theorem states something about it, or when one that counts
//! calls it. All other code of the package counts as unproved.

use crate::gates::{declarations, mentions, read, Declaration};
use crate::manifest::{self, Entry};
use crate::report::{code_lines, Function, Kind, Report};
use crate::units::{relative, sorted_entries};
use std::path::{Path, PathBuf};

/// Where the packages live.
pub const PACKAGES: &str = "src/osprey/packages";
/// Extensions of the source an Osprey package is written in.
const EXTENSIONS: [&str; 8] = ["osp", "ospml", "py", "ts", "tsx", "dart", "part", "lean"];
/// What a report says proved a generated definition.
const GENERATED_FROM: &str = "generated from";

/// One report per package that has a `src` folder.
///
/// # Errors
/// When the manifest or a source cannot be read.
pub fn packages(repo: &Path) -> Result<Vec<Report>, String> {
    sorted_entries(&repo.join(PACKAGES))
        .iter()
        .filter(|dir| dir.join("src").is_dir())
        .map(|dir| package(repo, dir))
        .collect()
}

/// The package in `dir`: each definition of its Lean sources, and each other
/// source file as one entry.
///
/// # Errors
/// When the manifest or a source cannot be read.
pub fn package(repo: &Path, dir: &Path) -> Result<Report, String> {
    let manifest = manifest::load(repo)?;
    let mut functions = Vec::new();
    for file in source_files(&dir.join("src")) {
        let shown = relative(repo, &file);
        let text = read(&file)?;
        if shown.ends_with(".lean") {
            functions.extend(definitions(repo, &shown, &text, &manifest)?);
        } else {
            functions.push(Function {
                name: shown.clone(),
                lines: lines_of(&shown, &text),
                file: shown,
                proofs: Vec::new(),
            });
        }
    }
    Ok(Report::new(relative(repo, dir), Kind::Osprey, functions))
}

/// Every source file under `dir`, in order.
fn source_files(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .flat_map(|path| {
            if path.is_dir() {
                source_files(&path)
            } else {
                vec![path]
            }
        })
        .filter(|p| {
            p.extension()
                .is_some_and(|e| EXTENSIONS.iter().any(|x| e == *x))
        })
        .collect()
}

fn lines_of(file: &str, text: &str) -> u64 {
    if Path::new(file).extension().is_some_and(|e| e == "py") {
        code_lines(text.lines().filter(|l| !l.trim_start().starts_with('#')))
    } else {
        code_lines(text.lines())
    }
}

/// The definitions of one Lean file, each with the proof file it is proved in.
fn definitions(
    repo: &Path,
    file: &str,
    text: &str,
    manifest: &[Entry],
) -> Result<Vec<Function>, String> {
    let ships = manifest
        .iter()
        .any(|e| e.path == file && e.kind == manifest::SOURCE);
    let defined = without_comments(text);
    let defined: Vec<Declaration> = declarations(&defined)
        .into_iter()
        .filter(|d| !d.kind.is_empty() && d.kind != "theorem")
        .collect();
    let mut functions: Vec<Function> = defined
        .iter()
        .map(|d| Function {
            name: d.name.clone(),
            file: file.to_owned(),
            lines: code_lines(d.text.lines()),
            proofs: Vec::new(),
        })
        .collect();
    let proofs = manifest
        .iter()
        .filter(|e| ships && e.kind == manifest::PROVES_SOURCE && e.evidence == file);
    for proof in proofs {
        let reached = proved(&defined, &without_comments(&read(&repo.join(&proof.path))?));
        for (function, _) in functions.iter_mut().zip(reached).filter(|(_, r)| *r) {
            function
                .proofs
                .push(format!("{GENERATED_FROM} {file}, {}", proof.path));
        }
    }
    Ok(functions)
}

/// Which of `defined` the theorems in `proof` state something about, directly,
/// through a definition of the proof file, or as what another of them calls. A
/// name that only the steps of a proof use does not count.
fn proved(defined: &[Declaration], proof: &str) -> Vec<bool> {
    let stated = declarations(proof);
    let mut text: String = stated
        .iter()
        .filter(|d| d.kind == "theorem")
        .map(|d| d.text.split(":=").next().unwrap_or_default())
        .collect();
    let helpers = || stated.iter().filter(|d| d.kind == "def");
    let mut reached = vec![false; defined.len()];
    let mut told = vec![false; helpers().count()];
    loop {
        let more: String = helpers()
            .zip(told.iter_mut())
            .chain(defined.iter().zip(reached.iter_mut()))
            .filter(|(d, seen)| !**seen && mentions(&text, &d.name))
            .map(|(d, seen)| {
                *seen = true;
                d.text.as_str()
            })
            .collect();
        if more.is_empty() {
            return reached;
        }
        text.push_str(&more);
    }
}

/// `lean` without its comments; the line breaks stay.
fn without_comments(lean: &str) -> String {
    let mut out = String::new();
    let mut depth: u32 = 0;
    let mut rest = lean;
    while let Some(next) = rest.chars().next() {
        let taken = if rest.starts_with("/-") {
            depth = depth.saturating_add(1);
            2
        } else if depth > 0 && rest.starts_with("-/") {
            depth = depth.saturating_sub(1);
            2
        } else if depth == 0 && rest.starts_with("--") {
            rest.find('\n').unwrap_or(rest.len())
        } else {
            if depth == 0 || next == '\n' {
                out.push(next);
            }
            next.len_utf8()
        };
        rest = rest.get(taken..).unwrap_or_default();
    }
    out
}
