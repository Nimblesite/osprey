//! [PROOF-COVERAGE-GENERATED] Osprey packages, and the part of them that is
//! correct by construction: `osprey math` generates it from a Lean `source`
//! file whose theorems hold for the very definitions that ship. A definition
//! counts when a theorem states something about it, or when one that counts
//! calls it. All other code of the package counts as unproved.

use crate::gates::{declarations, mentions, read, Declaration};
use crate::manifest::{self, Entry};
use crate::report::{code_lines, Function, Kind, Report};
use crate::rust_source;
use crate::units::{relative, sorted_entries};
use std::path::{Path, PathBuf};

/// Where the packages live.
pub const PACKAGES: &str = "src/osprey/packages";
/// The editor extension.
const EDITOR: &str = "src/toolchain/vscode-extension";
/// Extensions of the source an Osprey package is written in.
const EXTENSIONS: [&str; 8] = ["osp", "ospml", "py", "ts", "tsx", "dart", "part", "lean"];
/// What a report says proved a generated definition.
pub(crate) const GENERATED_FROM: &str = "generated from";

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
        if file.extension().is_some_and(|e| e == "lean") {
            functions.extend(definitions(repo, &shown, &text, &manifest)?);
        } else {
            let lines = lines_of(&shown, &text);
            functions.push(Function::new(shown.clone(), &shown, lines, Vec::new()));
        }
    }
    Ok(Report::new(relative(repo, dir), Kind::Osprey, functions))
}

/// The functions of `crate_dir` that its build generates from Lean, measured as
/// the Rust the compiler runs. One counts as proven when the Lean definition it
/// is generated from does; a helper that the generator adds never does.
///
/// # Errors
/// When a source cannot be read or generates nothing.
pub fn rust(repo: &Path, crate_dir: &Path) -> Result<Vec<Function>, String> {
    if !repo.join(manifest::MANIFEST).is_file() {
        return Ok(Vec::new());
    }
    let manifest = manifest::load(repo)?;
    let inside = format!("{}/", relative(repo, crate_dir));
    let mut functions = Vec::new();
    for source in manifest
        .iter()
        .filter(|e| e.kind == manifest::SOURCE && e.path.starts_with(&inside))
    {
        let text = read(&repo.join(&source.path))?;
        let proven = definitions(repo, &source.path, &text, &manifest)?;
        let emitted = osprey_lean::generate_rust(&source.path, &text).map_err(|e| e.to_string())?;
        for definition in rust_source::parse(&emitted)?.functions {
            let mut from = proven
                .iter()
                .filter(|f| snake_case(&f.name) == definition.name);
            let origin = match (from.next(), from.next()) {
                (Some(one), None) => Some(one),
                // Two Lean names that become one Rust name: a theorem about one
                // of them says nothing certain about the code.
                _ => None,
            };
            functions.push(Function {
                proven_in: origin.map_or_else(Vec::new, |f| f.proven_in.clone()),
                ..Function::new(
                    definition.name.clone(),
                    &source.path,
                    definition.lines,
                    origin.map_or_else(Vec::new, |f| f.proofs.clone()),
                )
            });
        }
    }
    Ok(functions)
}

/// `alignedFits` as the generated Rust spells it: `aligned_fits`.
fn snake_case(name: &str) -> String {
    let mut spelled = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !spelled.is_empty() {
            spelled.push('_');
        }
        spelled.push(c.to_ascii_lowercase());
    }
    spelled
}

/// The editor extension's own source, one entry for each file. Nothing
/// generates it from a proven definition.
///
/// # Errors
/// When a source cannot be read.
pub fn editor(repo: &Path) -> Result<Report, String> {
    let dir = repo.join(EDITOR);
    let functions = source_files(&dir.join("client/src"))
        .iter()
        .map(|file| {
            let shown = relative(repo, file);
            let lines = lines_of(&shown, &read(file)?);
            Ok(Function::new(shown.clone(), &shown, lines, Vec::new()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    Ok(Report::new(name.into_owned(), Kind::Editor, functions))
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
        .map(|d| Function::new(d.name.clone(), file, code_lines(d.text.lines()), Vec::new()))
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
            if function.proven_in.is_empty() {
                function.proven_in.push(file.to_owned());
            }
            function.proven_in.push(proof.path.clone());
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
