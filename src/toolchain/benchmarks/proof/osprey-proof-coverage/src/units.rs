//! [PROOF-COVERAGE-UNITS] Measure one unit: a Rust crate, a C library or an
//! emitted IR module, joining its function definitions with the proof gates.

use crate::gates::{read, Gate, Target};
use crate::report::{Function, Kind, Report};
use crate::{generated, ir, rust_source};
use osprey_code_rules::c_source;
use std::fs;
use std::path::{Path, PathBuf};

/// Extensions of the C-family source a C library is measured from.
const C_EXTENSIONS: [&str; 4] = ["c", "h", "m", "metal"];

/// What a report calls the lines of a Rust file outside every function.
pub const OUTSIDE: &str = "(outside functions)";

/// A Rust crate: every function reachable through its module tree from
/// `src/lib.rs`, `src/main.rs`, `src/bin/*.rs` and `build.rs`, and every
/// function its build generates from Lean. No proof gate translates Rust, so
/// only a function generated from a proven definition is verified.
///
/// # Errors
/// When the manifest or a module file cannot be read or parsed.
pub fn rust_crate(repo: &Path, dir: &Path) -> Result<Report, String> {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let mut walked = Walked::default();
    for root in crate_roots(dir) {
        walk_module(repo, &root, "", &mut walked)?;
    }
    walked
        .functions
        .extend(generated::rust(repo, dir, &walked.files)?);
    Ok(Report::new(name.into_owned(), Kind::Rust, walked.functions))
}

fn crate_roots(dir: &Path) -> Vec<PathBuf> {
    let src = dir.join("src");
    let mut roots: Vec<PathBuf> = [
        src.join("lib.rs"),
        src.join("main.rs"),
        dir.join("build.rs"),
    ]
    .into_iter()
    .collect();
    let bins = sorted_entries(&src.join("bin"));
    roots.extend(
        bins.iter()
            .filter(|p| p.extension().is_some_and(|e| e == "rs"))
            .cloned(),
    );
    roots.extend(bins.iter().map(|p| p.join("main.rs")));
    roots.retain(|p| p.is_file());
    roots
}

/// Adds the functions of `file`, whose module path is `path` (`a::b::`), and
/// of every module file it declares; a file already walked is not counted again.
fn walk_module(repo: &Path, file: &Path, path: &str, walked: &mut Walked) -> Result<(), String> {
    let file = &fs::canonicalize(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if walked.files.iter().any(|f| f == file) {
        return Ok(());
    }
    walked.files.push(file.clone());
    let parsed =
        rust_source::parse(&read(file)?).map_err(|e| format!("{}: {e}", file.display()))?;
    let shown = relative(repo, file);
    let named = parsed
        .functions
        .into_iter()
        .map(|d| unverified(format!("{path}{}", d.name), &shown, d.lines));
    walked.functions.extend(named);
    if parsed.outside > 0 {
        walked
            .functions
            .push(unverified(OUTSIDE.to_owned(), &shown, parsed.outside));
    }
    for module in parsed.modules {
        let inner = module.nesting.join("::");
        let child = module_file(file, &module)
            .ok_or_else(|| format!("{shown}: no file for mod {inner}"))?;
        walk_module(repo, &child, &format!("{path}{inner}::"), walked)?;
    }
    Ok(())
}

/// The files walked so far and the functions found in them.
#[derive(Default)]
struct Walked {
    files: Vec<PathBuf>,
    functions: Vec<Function>,
}

/// Where `module`, declared in `parent`, keeps its source.
fn module_file(parent: &Path, module: &rust_source::ModuleFile) -> Option<PathBuf> {
    let dir = parent.parent()?;
    let owns_dir = parent
        .file_stem()
        .is_some_and(|s| ["lib", "main", "mod", "build"].iter().any(|r| s == *r));
    let (last, outer) = module.nesting.split_last()?;
    if let (Some(path), true) = (&module.path, outer.is_empty()) {
        return Some(dir.join(path)).filter(|p| p.is_file());
    }
    let mut base = if owns_dir || parent.parent().is_some_and(|d| d.ends_with("src/bin")) {
        dir.to_path_buf()
    } else {
        dir.join(parent.file_stem()?)
    };
    for m in outer {
        base.push(m);
    }
    if let Some(path) = &module.path {
        return Some(base.join(path)).filter(|p| p.is_file());
    }
    [
        base.join(format!("{last}.rs")),
        base.join(last).join("mod.rs"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

fn unverified(name: String, file: &str, lines: u64) -> Function {
    Function::new(name, file, lines, Vec::new())
}

/// A C library: every function in its directory's C-family sources, test
/// sources (any file whose name holds `test`) excluded. A function is verified
/// when a gate extracts it from the C file that defines it, or from a C file
/// that includes (directly or through other headers) the header defining it,
/// and settles it for every input [PROOF-COVERAGE-ANY-INPUT]. A gate that only
/// proves inputs somebody picked is listed as `picked`.
///
/// # Errors
/// When the directory or a source cannot be read.
pub fn c_library(repo: &Path, dir: &Path, gates: &[Gate]) -> Result<Report, String> {
    if !dir.is_dir() {
        return Err(format!("{}: not a directory", dir.display()));
    }
    let reach = gate_reach(repo, gates)?;
    let (mut functions, mut callers) = (Vec::new(), Vec::new());
    for file in sorted_files(dir).into_iter().filter(|f| is_c_source(f)) {
        let (shown, text) = (relative(repo, &file), read(&file)?);
        if generated::is_written_c(&text) {
            continue;
        }
        for definition in c_source::definitions(&text) {
            functions.push(c_function(&shown, definition, &reach));
        }
        callers.push(file);
    }
    functions.extend(generated::c(repo, dir, &callers)?);
    Ok(Report::new(relative(repo, dir), Kind::C, functions))
}

/// A runtime gate with every file its compiled C file reads.
struct Reach<'a> {
    gate: &'a Gate,
    functions: &'a [String],
    files: Vec<String>,
}

fn gate_reach<'a>(repo: &Path, gates: &'a [Gate]) -> Result<Vec<Reach<'a>>, String> {
    let mut reach = Vec::new();
    for gate in gates.iter().filter(|g| !g.for_windows()) {
        if let Target::Runtime {
            file, functions, ..
        } = &gate.target
        {
            let mut files = vec![file.clone()];
            includes(repo, file, &mut files)?;
            reach.push(Reach {
                gate,
                functions,
                files,
            });
        }
    }
    Ok(reach)
}

/// Adds every quoted `#include` that `file` reads, transitively, that exists
/// beside it.
pub(crate) fn includes(repo: &Path, file: &str, seen: &mut Vec<String>) -> Result<(), String> {
    let path = repo.join(file);
    let dir = Path::new(file)
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    for line in read(&path)?.lines() {
        let header = line
            .trim_start()
            .strip_prefix("#include \"")
            .and_then(|rest| rest.split('"').next());
        let Some(header) = header else { continue };
        let shown = relative(Path::new(""), &dir.join(header));
        if repo.join(&shown).is_file() && !seen.contains(&shown) {
            seen.push(shown.clone());
            includes(repo, &shown, seen)?;
        }
    }
    Ok(())
}

/// Every C library in `dir`, by the name of its one source that is no header,
/// with every file it reads.
///
/// # Errors
/// When a source cannot be read.
pub(crate) fn c_libraries(dir: &Path) -> Result<Vec<(String, Vec<String>)>, String> {
    let is_header = |f: &Path| f.extension().is_some_and(|e| e == "h");
    sorted_files(dir)
        .into_iter()
        .filter(|f| is_c_source(f) && !is_header(f))
        .map(|file| {
            let mut files = vec![file.to_string_lossy().into_owned()];
            includes(Path::new(""), &file.to_string_lossy(), &mut files)?;
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            Ok((name.into_owned(), files))
        })
        .collect()
}

fn is_c_source(file: &Path) -> bool {
    let named_test = file
        .file_name()
        .is_some_and(|n| n.to_string_lossy().contains("test"));
    let c_family = file
        .extension()
        .is_some_and(|e| C_EXTENSIONS.iter().any(|x| e == *x));
    c_family && !named_test
}

fn c_function(file: &str, definition: c_source::Definition, reach: &[Reach<'_>]) -> Function {
    let lean = [definition.name.clone()];
    let (settling, picking): (Vec<&Gate>, Vec<&Gate>) = reach
        .iter()
        .filter(|r| r.functions.contains(&definition.name) && r.files.iter().any(|f| f == file))
        .map(|r| r.gate)
        .filter(|g| g.names(&lean))
        .partition(|g| g.settles(&lean, &definition.params));
    let proven_in = settling.iter().flat_map(|g| g.modules.clone()).collect();
    let names = |gates: Vec<&Gate>| gates.into_iter().map(|g| g.name.clone()).collect();
    Function {
        picked: names(picking),
        proven_in,
        ..Function::new(definition.name, file, definition.lines, names(settling))
    }
}

/// An Osprey program's emitted IR under one memory backend, from the rows
/// `ir_lean --coverage` printed for it. A function is verified when `ir_lean`
/// translated it, a gate over that program and backend selects it by prefix,
/// and one of that gate's theorems names it as `ir_lean` does.
///
/// # Errors
/// When the rows are not `ir_lean` coverage rows.
pub fn ir_module(
    rows: &str,
    program: &str,
    memory: &str,
    gates: &[Gate],
) -> Result<Report, String> {
    let functions = ir::definitions(rows)?
        .into_iter()
        .map(|d| {
            let proofs = gates
                .iter()
                .filter(|g| {
                    d.translated && g.selects(program, memory, &d.name) && g.names(&d.lean_names)
                })
                .map(|g| g.name.clone())
                .collect();
            Function::new(d.name, program, d.lines, proofs)
        })
        .collect();
    Ok(Report::new(
        format!("{program} (--memory={memory})"),
        Kind::Ir,
        functions,
    ))
}

/// One program the gates prove under one backend, with every prefix any of
/// those gates selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateProgram {
    /// The `.osp` program, relative to the repository root.
    pub program: String,
    /// The `--memory` backend.
    pub memory: String,
    /// The `ir_lean` prefixes of every gate over this pair.
    pub prefixes: Vec<String>,
    /// Whether any gate over this pair passes `--allow-declared` to `ir_lean`.
    pub allow_declared: bool,
}

/// Each `(program, memory)` pair the gates prove, once, with its prefixes.
#[must_use]
pub fn gate_programs(gates: &[Gate]) -> Vec<GateProgram> {
    let mut pairs: Vec<GateProgram> = Vec::new();
    for gate in gates {
        let Target::Program {
            program,
            memory,
            prefixes,
            allow_declared,
            ..
        } = &gate.target
        else {
            continue;
        };
        match pairs
            .iter_mut()
            .find(|p| &p.program == program && &p.memory == memory)
        {
            Some(pair) => {
                pair.prefixes.extend(prefixes.iter().cloned());
                pair.allow_declared |= *allow_declared;
            }
            None => pairs.push(GateProgram {
                program: program.clone(),
                memory: memory.clone(),
                prefixes: prefixes.clone(),
                allow_declared: *allow_declared,
            }),
        }
    }
    pairs.sort_by(|a, b| (&a.program, &a.memory).cmp(&(&b.program, &b.memory)));
    pairs
}

/// `path` relative to `repo`, with `/` separators.
#[must_use]
pub fn relative(repo: &Path, path: &Path) -> String {
    let shown = path.strip_prefix(repo).unwrap_or(path);
    shown
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The files directly in `dir`, sorted; none when it cannot be listed.
fn sorted_files(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .filter(|p| p.is_file())
        .collect()
}

/// Everything directly in `dir`, sorted; nothing when it cannot be listed.
pub(crate) fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}
