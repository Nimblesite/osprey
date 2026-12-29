//! [PROOF-COVERAGE-GENERATED] Osprey packages, and the part of them that is
//! correct by construction: `osprey math` generates it from a Lean `source`
//! file whose theorems hold for the very definitions that ship. A definition
//! counts when a program can run it [PROOF-COVERAGE-CALLED] and, in this very
//! run, each way of breaking it made a theorem about it false
//! [PROOF-COVERAGE-BROKEN]. All other code of the package counts as unproved.

use crate::answers;
use crate::assumptions;
use crate::breaks;
use crate::called::Calls;
use crate::gates::{declarations, read, Declaration};
use crate::manifest::{self, Entry};
use crate::report::{Function, Kind, Report};
use crate::rust_source;
use crate::signatures::{Counted, Flaw};
use crate::units::{relative, sorted_entries};
use osprey_code_rules::c_source;
use osprey_code_rules::lines::code_lines;
use std::path::{Path, PathBuf};

/// Where the packages live.
pub const PACKAGES: &str = "src/osprey/packages";
/// The editor extension.
const EDITOR: &str = "src/toolchain/vscode-extension";
/// Extensions of the source an Osprey package is written in.
const EXTENSIONS: [&str; 8] = ["osp", "ospml", "py", "ts", "tsx", "dart", "part", "lean"];
/// Why the proof of a definition that no program runs is refused.
const UNCALLED: &str = "nothing calls it";
/// A name of a Lean definition as the generated code spells it.
type Spelling = fn(&str) -> String;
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
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    let dir = file.split_once("/src/").map_or("", |(before, _)| before);
    let functions = if folder == Path::new(crate::cli::RUNTIME_DIR) {
        crate::units::c_library(repo, &repo.join(folder), &[])?.functions
    } else if file.starts_with(PACKAGES) {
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
                    && [name.clone(), snake_case(name), constant_case(name)].contains(&f.name)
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
        let module = stem(&source.path);
        // A source written with LLVM's operations becomes IR that the compiler
        // puts in every program, and not a Rust function.
        let (written, spelled): (Vec<(String, u64)>, Spelling) =
            if let Ok(ir) = osprey_lean::generate_llvm(&source.path, &text) {
                (rust_source::constants(&ir)?, constant_case)
            } else {
                let all = rust_source::parse(&as_rust(repo, &manifest, source, &text)?)?.functions;
                (
                    all.into_iter().map(|d| (d.name, d.lines)).collect(),
                    snake_case,
                )
            };
        let from = definitions(
            repo,
            (&source.path, &text),
            &manifest,
            (&calls, module, spelled),
        )?;
        functions.extend(as_written(&source.path, &from, written, spelled));
    }
    Ok(functions)
}

/// The Rust that a crate's build writes from the Lean file `source`: one over
/// numbers, or one over trees, lists and strings ([MATH-CODE-TREE]).
fn as_rust(repo: &Path, manifest: &[Entry], source: &Entry, text: &str) -> Result<String, String> {
    let numbers = match osprey_lean::generate_rust(&source.path, text) {
        Ok(rust) => return Ok(rust),
        Err(refusal) => refusal,
    };
    let imports = imported(repo, manifest, &without_comments(text))?;
    // Which names are public, and what a type is called, changes no function.
    let style = osprey_lean::TreeStyle {
        imports: &[&imports],
        ..osprey_lean::TreeStyle::default()
    };
    osprey_lean::generate_trees(&source.path, text, style)
        .map_err(|trees| format!("{}: {numbers}; over trees: {trees}", source.path))
}

/// The functions of the C library `dir` that its build generates from Lean,
/// measured as the C that Clang compiles. `callers` are the library's sources.
///
/// # Errors
/// When a source cannot be read or generates nothing.
pub fn c(repo: &Path, dir: &Path, callers: &[PathBuf]) -> Result<Vec<Function>, String> {
    if !repo.join(manifest::MANIFEST).is_file() {
        return Ok(Vec::new());
    }
    let manifest = manifest::load(repo)?;
    let mut called = Vec::new();
    for file in callers {
        called.extend(c_source::calls(&read(file)?));
    }
    let inside = format!("{}/", relative(repo, dir));
    let mut functions = Vec::new();
    for source in manifest
        .iter()
        .filter(|e| e.kind == manifest::SOURCE && e.path.starts_with(&inside))
    {
        let text = read(&repo.join(&source.path))?;
        let lean = osprey_lean::Lean::read(&source.path, &text).map_err(|e| e.to_string())?;
        let style = osprey_lean::CStyle {
            prefix: "",
            qualifier: "static inline",
        };
        let written: Vec<(String, u64)> =
            c_source::definitions(&lean.c(style).map_err(|e| e.to_string())?)
                .into_iter()
                .map(|d| (d.name, d.lines))
                .collect();
        let mut calls = Calls::default();
        calls.c(lean.name(), &written, &called);
        let from = definitions(
            repo,
            (&source.path, &text),
            &manifest,
            (&calls, lean.name(), snake_case),
        )?;
        functions.extend(as_written(&source.path, &from, written, snake_case));
    }
    Ok(functions)
}

/// Whether `function` was written from a Lean source that has proofs.
pub(crate) fn is_generated(function: &Function) -> bool {
    let proofs = function.proofs.iter().chain(&function.refused);
    proofs
        .chain(&function.unsigned)
        .any(|p| p.starts_with(GENERATED_FROM))
}

/// Whether a build wrote this C from a Lean source. Its functions are counted
/// from that source, built or not.
pub(crate) fn is_written_c(text: &str) -> bool {
    text.lines().next().is_some_and(|line| {
        line.starts_with("// Generated from ") && line.contains(" by osprey-lean ")
    })
}

/// Each function that was `written`, with the proof of the definition in `from`
/// that it was written from. One that the generator adds has none.
fn as_written(
    file: &str,
    from: &[Function],
    written: Vec<(String, u64)>,
    spelled: fn(&str) -> String,
) -> Vec<Function> {
    let one = |(name, lines): (String, u64)| {
        let mut origins = from.iter().filter(|f| spelled(&f.name) == name);
        let origin = match (origins.next(), origins.next()) {
            (Some(one), None) => Some(one),
            // Two Lean names that are written as one: a theorem about one of
            // them says nothing certain about the code.
            _ => None,
        };
        let mut function = origin
            .cloned()
            .unwrap_or_else(|| Function::new(String::new(), file, 0, Vec::new()));
        if origin.is_none() {
            // The generator adds it for the definitions that it helps.
            function.runs = from.iter().any(|f| f.runs);
            "the generator adds it, and no definition says what it does"
                .clone_into(&mut function.lacks);
        }
        function.name = name;
        function.lines = lines;
        function
    };
    written.into_iter().map(one).collect()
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

/// `addSigned` as the constant that holds its IR: `ADD_SIGNED`.
fn constant_case(name: &str) -> String {
    snake_case(name).to_ascii_uppercase()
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
    let runs = calls.reach(module, &defined, spelled);
    let called: Vec<String> = defined
        .iter()
        .zip(&runs)
        .filter(|(_, runs)| **runs)
        .map(|(d, _)| d.name.clone())
        .collect();
    for (function, runs) in functions.iter_mut().zip(&runs) {
        function.runs = ships && *runs;
        "no theorem is about its file".clone_into(&mut function.lacks);
    }
    if proofs.is_empty() {
        return Ok(functions);
    }
    let imported = imported(repo, manifest, &plain)?;
    let broken = breaks::of(&plain, &imported).map_err(|e| format!("{file}: {e}"))?;
    let (mut known, mut unsigned) = (Vec::new(), Vec::new());
    let (mut once, mut any) = (Vec::new(), Vec::new());
    // Which gate proves what matters for compiled code only.
    let counted = Counted::load(repo, &[])?;
    for proof in &proofs {
        let module = stem(&proof.path);
        let sound = answers::general(repo, module)?;
        let made_false = breaks::noticed(repo, module)?;
        for one in made_false {
            if !sound.contains(&one.theorem) {
                continue;
            }
            let standing = counted.standing(&proof.path, &one.theorem)?;
            any.push(one.clone());
            if standing.flaw == Some(Flaw::Unbacked)
                || assumptions::idle(repo, module, &one.theorem, &called)?.is_some()
            {
                continue;
            }
            if !standing.signed.is_empty() {
                once.push(one.clone());
            }
            if standing.counts() {
                known.push(one.clone());
            }
            if !matches!(standing.flaw, Some(Flaw::Refused | Flaw::Vacuous)) {
                unsigned.push(one);
            }
        }
    }
    for (function, runs) in functions.iter_mut().zip(runs) {
        function.proofs = proofs
            .iter()
            .map(|proof| format!("{GENERATED_FROM} {file}, {}", proof.path))
            .collect();
        function.proven_in = std::iter::once(file.to_owned())
            .chain(proofs.iter().map(|proof| proof.path.clone()))
            .collect();
        let name = function.name.clone();
        let its = breaks::names(&broken, &name);
        let mut if_signed = function.clone();
        breaks::hold(&mut if_signed, &its, &unsigned, &name);
        let caught = |by: &[breaks::Tried]| {
            let mut held = function.clone();
            breaks::hold(&mut held, &its, by, &name);
            held.verified()
        };
        let lacks = if caught(&known) {
            ""
        } else if caught(&once) {
            "one signature"
        } else if caught(&unsigned) {
            "no signature"
        } else if caught(&any) {
            "only mirrors, theorems that assume what the code isn't shown to check, or ones refused for another reason, catch its breaks"
        } else {
            "a break got through"
        };
        lacks.clone_into(&mut function.lacks);
        breaks::hold(function, &its, &known, &name);
        if !runs {
            function.refuse(UNCALLED.to_owned());
        } else if !function.verified() {
            function.unsigned = if_signed.proofs;
        }
    }
    Ok(functions)
}

/// The shipped Lean sources that `lean` imports, without their comments, each after those it imports itself.
///
/// # Errors
/// When one cannot be read.
pub(crate) fn imported(repo: &Path, manifest: &[Entry], lean: &str) -> Result<String, String> {
    let mut found = String::new();
    for name in lean.lines().filter_map(|line| line.strip_prefix("import ")) {
        let is_source = |e: &&Entry| e.kind == manifest::SOURCE && stem(&e.path) == name.trim();
        if let Some(entry) = manifest.iter().find(is_source) {
            let plain = without_comments(&read(&repo.join(&entry.path))?);
            found.push_str(&imported(repo, manifest, &plain)?);
            found.push_str(&plain);
            found.push('\n');
        }
    }
    Ok(found)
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

#[cfg(test)]
mod tests {
    use super::{as_rust, manifest, read};
    use std::path::Path;

    /// The score has to read whatever a build writes, or there is no score at all.
    #[test]
    fn the_rust_of_every_source_in_the_repository_is_read() -> Result<(), String> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .find(|dir| dir.join(manifest::MANIFEST).is_file())
            .ok_or("no repository around this crate")?;
        let all = manifest::load(repo)?;
        let mut read_as_trees = 0_usize;
        for source in all
            .iter()
            .filter(|e| e.kind == manifest::SOURCE && e.path.starts_with("src/toolchain/crates/"))
        {
            let text = read(&repo.join(&source.path))?;
            if osprey_lean::generate_llvm(&source.path, &text).is_ok() {
                continue;
            }
            let rust = as_rust(repo, &all, source, &text)?;
            let functions = crate::rust_source::parse(&rust)?.functions;
            // `ast_node.lean` holds types only.
            let defines = text.lines().any(|line| line.starts_with("def "));
            assert_eq!(
                defines,
                !functions.is_empty(),
                "the functions of {}",
                source.path
            );
            if osprey_lean::generate_rust(&source.path, &text).is_err() {
                read_as_trees = read_as_trees.saturating_add(1);
            }
        }
        assert!(read_as_trees >= 2, "type_rules and positivity are trees");
        Ok(())
    }
}
