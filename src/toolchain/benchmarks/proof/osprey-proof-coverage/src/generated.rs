//! [PROOF-COVERAGE-GENERATED] Osprey packages, and the part of them that is
//! correct by construction: `osprey math` generates it from a Lean `source`
//! file whose theorems hold for the very definitions that ship. A definition
//! counts when a program can run it [PROOF-COVERAGE-CALLED] and, in this very
//! run, each way of breaking it made a theorem about it false
//! [PROOF-COVERAGE-BROKEN]. All other code of the package counts as unproved.

use crate::answers;
use crate::breaks;
use crate::called::Calls;
use crate::gates::{declarations, read, Declaration};
use crate::manifest::{self, Entry};
use crate::report::{code_lines, Function, Kind, Report};
use crate::rust_source;
use crate::signatures::Counted;
use crate::units::{relative, sorted_entries};
use std::path::{Path, PathBuf};

/// Where the packages live.
pub const PACKAGES: &str = "src/osprey/packages";
/// The editor extension.
const EDITOR: &str = "src/toolchain/vscode-extension";
/// Extensions of the source an Osprey package is written in.
const EXTENSIONS: [&str; 8] = ["osp", "ospml", "py", "ts", "tsx", "dart", "part", "lean"];
/// Why the proof of a definition that no program runs is refused.
const UNCALLED: &str = "nothing calls it";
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
    let mut calls = Calls::default();
    let files = source_files(&dir.join("src"));
    for file in files.iter().filter(|f| !is_lean(f)) {
        calls.osprey(&relative(repo, file), &read(file)?);
    }
    for file in files {
        let shown = relative(repo, &file);
        let text = read(&file)?;
        if is_lean(&file) {
            let lean =
                osprey_lean::Lean::read(&file, &text).map_err(|e| format!("{shown}: {e}"))?;
            let as_it_is: fn(&str) -> String = str::to_owned;
            let callers = (&calls, lean.name(), as_it_is);
            functions.extend(definitions(repo, (&shown, &text), &manifest, callers)?);
        } else {
            let lines = lines_of(&shown, &text);
            functions.push(Function::new(shown.clone(), &shown, lines, Vec::new()));
        }
    }
    Ok(Report::new(relative(repo, dir), Kind::Osprey, functions))
}

fn is_lean(file: &Path) -> bool {
    file.extension().is_some_and(|e| e == "lean")
}

/// The definitions of the Lean source `file` that a program can run, by the same
/// measure as the score: nothing refused them because nothing calls them.
pub(crate) fn that_run(repo: &Path, file: &str) -> Result<Vec<String>, String> {
    let dir = file.split_once("/src/").map_or("", |(before, _)| before);
    let functions = if file.starts_with(PACKAGES) {
        package(repo, &repo.join(dir))?.functions
    } else {
        crate::units::rust_crate(repo, &repo.join(dir))?.functions
    };
    let text = read(&repo.join(file))?;
    let names = declarations(&without_comments(&text))
        .into_iter()
        .map(|d| d.name);
    Ok(names
        .filter(|name| {
            functions.iter().any(|f| {
                f.file == file
                    && (f.name == *name || f.name == snake_case(name))
                    && !f.because.iter().any(|b| b == UNCALLED)
            })
        })
        .collect())
}

/// The functions of `crate_dir` that its build generates from Lean, measured as
/// the Rust the compiler runs. One counts as proven when the Lean definition it
/// is generated from does; a helper that the generator adds never does. `files`
/// are the sources of the crate, without its tests.
///
/// # Errors
/// When a source cannot be read or generates nothing.
pub fn rust(repo: &Path, crate_dir: &Path, files: &[PathBuf]) -> Result<Vec<Function>, String> {
    if !repo.join(manifest::MANIFEST).is_file() {
        return Ok(Vec::new());
    }
    let manifest = manifest::load(repo)?;
    let mut calls = Calls::default();
    for file in files {
        calls.rust(&read(file)?)?;
    }
    let inside = format!("{}/", relative(repo, crate_dir));
    let mut functions = Vec::new();
    for source in manifest
        .iter()
        .filter(|e| e.kind == manifest::SOURCE && e.path.starts_with(&inside))
    {
        let text = read(&repo.join(&source.path))?;
        let proven = definitions(
            repo,
            (&source.path, &text),
            &manifest,
            (&calls, stem(&source.path), snake_case),
        )?;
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
            let mut function = origin
                .cloned()
                .unwrap_or_else(|| Function::new(String::new(), &source.path, 0, Vec::new()));
            function.name = definition.name;
            function.lines = definition.lines;
            functions.push(function);
        }
    }
    Ok(functions)
}

/// The module that a build script names after its Lean source.
pub(crate) fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or_default();
    name.strip_suffix(".lean").unwrap_or(name)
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
/// `calls` says what its callers call, by the name of the generated module and
/// their spelling of a definition.
fn definitions(
    repo: &Path,
    (file, text): (&str, &str),
    manifest: &[Entry],
    (calls, module, spelled): (&Calls, &str, fn(&str) -> String),
) -> Result<Vec<Function>, String> {
    let ships = manifest
        .iter()
        .any(|e| e.path == file && e.kind == manifest::SOURCE);
    let plain = without_comments(text);
    let defined: Vec<Declaration> = declarations(&plain)
        .into_iter()
        .filter(|d| !d.kind.is_empty() && d.kind != "theorem")
        .collect();
    let mut functions: Vec<Function> = defined
        .iter()
        .map(|d| Function::new(d.name.clone(), file, code_lines(d.text.lines()), Vec::new()))
        .collect();
    let proofs: Vec<&Entry> = manifest
        .iter()
        .filter(|e| ships && e.kind == manifest::PROVES_SOURCE && e.evidence == file)
        .collect();
    if proofs.is_empty() {
        return Ok(functions);
    }
    let broken = breaks::of(&plain).map_err(|e| format!("{file}: {e}"))?;
    let mut known = Vec::new();
    // Which gate proves what matters for compiled code only.
    let counted = Counted::load(repo, &[])?;
    for proof in &proofs {
        let module = stem(&proof.path);
        let sound = answers::general(repo, module)?;
        let made_false = breaks::contradicted(repo, module)?;
        for one in made_false {
            if sound.contains(&one.theorem) && counted.standing(&proof.path, &one.theorem)?.counts()
            {
                known.push(one);
            }
        }
    }
    let runs = calls.reach(module, &defined, spelled);
    for (function, runs) in functions.iter_mut().zip(runs) {
        function.proofs = proofs
            .iter()
            .map(|proof| format!("{GENERATED_FROM} {file}, {}", proof.path))
            .collect();
        function.proven_in = std::iter::once(file.to_owned())
            .chain(proofs.iter().map(|proof| proof.path.clone()))
            .collect();
        let name = function.name.clone();
        breaks::hold(function, &breaks::names(&broken, &name), &known, &name);
        if !runs {
            function.refuse(UNCALLED.to_owned());
        }
    }
    Ok(functions)
}

/// `lean` without its comments; the line breaks stay.
pub(crate) fn without_comments(lean: &str) -> String {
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
