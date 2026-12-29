//! [CI-CODE-RULES] The command `code-rules`: reads the base tree and this one, and says what is new or worse.

use crate::compare::{self, Moved};
use crate::crates::Crates;
use crate::{judge, language, read, tests_kept, Finding, Language, Source, Tree};
use std::collections::BTreeMap;
use std::path::Path;

/// How the command is called.
pub const USAGE: &str = "code-rules <base tree> <its files> <tree> <its files> <moved files, as git diff --name-status>";

/// Trees that no rule reads: programs that must not compile, what a benchmark measures, and generated parsers.
fn is_left_out(file: &str) -> bool {
    file.starts_with("src/osprey/examples/failscompilation")
        || file.starts_with("src/toolchain/benchmarks/cases/")
        || (file.starts_with("src/toolchain/tree-sitter-osprey")
            && (file.ends_with("/src/parser.c") || file.contains("/src/tree_sitter/")))
}

/// A deep syntax tree needs a deep stack.
const STACK: usize = 256 << 20;

type Files = Vec<(String, Language, Source)>;

/// Compares the two trees. The answer is the report and whether nothing is new or worse.
///
/// # Errors
/// When a tree or a list can't be read.
pub fn run(args: &[String]) -> Result<(String, bool), String> {
    let [base, base_files, tree, files, moved] = args else {
        return Err(USAGE.to_owned());
    };
    let (files, base_files) = (listed(files)?, listed(base_files)?);
    let (now, crates) = sources(Path::new(tree), &files)?;
    all_there(Path::new(base), &base_files)?;
    let (before, old_crates) = sources(Path::new(base), &base_files)?;
    let read = read_all(&now, &BTreeMap::new())?;
    let mut before = judge(&read_all(&before, &known(now, &read))?, &old_crates);
    let mut now = judge(&read, &crates);
    before.files.extend(base_files);
    now.files.extend(files);
    Ok(report(&before, &now, &moves(moved)?))
}

fn text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn listed(list: &str) -> Result<Vec<String>, String> {
    Ok(text(Path::new(list))?.lines().map(str::to_owned).collect())
}

/// `R097<tab>old<tab>new`, by the new name.
fn moves(list: &str) -> Result<Moved, String> {
    let rows = listed(list)?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let mut parts = row.split('\t').skip(1);
            let old = parts.next()?.to_owned();
            Some((parts.next()?.to_owned(), old))
        })
        .collect())
}

/// Whether the base is laid out whole. A file that is missing there would say that its tests never were.
fn all_there(root: &Path, files: &[String]) -> Result<(), String> {
    let is_gone = |file: &&String| root.join(file).symlink_metadata().is_err();
    files.iter().find(is_gone).map_or(Ok(()), |file| {
        let root = root.display();
        Err(format!("{root}: {file} is missing. Lay the base out again"))
    })
}

/// Every file of the tree that some rule reads, with its text, and its Rust packages.
fn sources(root: &Path, files: &[String]) -> Result<(Vec<(String, String)>, Crates), String> {
    let mut found = Vec::new();
    for file in files.iter().filter(|file| !is_left_out(file)) {
        let path = root.join(file);
        if path.is_file()
            && let Ok(text) = std::fs::read_to_string(&path)
            && language(file, &text).is_some()
        {
            found.push((file.clone(), text));
        }
    }
    if found.is_empty() {
        Err(format!("{}: no source to check", root.display()))
    } else {
        Ok((found, crates(root, files)?))
    }
}

fn crates(root: &Path, files: &[String]) -> Result<Crates, String> {
    let manifests = files
        .iter()
        .filter(|file| file.rsplit('/').next() == Some("Cargo.toml"));
    let read: Result<Vec<_>, String> = manifests
        .map(|file| Ok((file.clone(), text(&root.join(file))?)))
        .collect();
    Ok(Crates::read(&read?))
}

type Known = BTreeMap<(String, String), Source>;

/// What was read, by the name and the text of its file.
fn known(files: Vec<(String, String)>, read: &Files) -> Known {
    let mut texts: BTreeMap<String, String> = files.into_iter().collect();
    read.iter()
        .filter_map(|(path, _, source)| Some((texts.remove_entry(path)?, source.clone())))
        .collect()
}

/// Parses the files on every processor, in no order. A file that `known` has with the same text is not parsed again.
fn read_all(files: &[(String, String)], known: &Known) -> Result<Files, String> {
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    std::thread::scope(|scope| {
        let start = |at| {
            let mine = files.iter().skip(at).step_by(workers);
            let work = move || mine.filter_map(|file| one(file, known)).collect::<Files>();
            let thread = std::thread::Builder::new().stack_size(STACK);
            thread.spawn_scoped(scope, work)
        };
        let started: Result<Vec<_>, _> = (0..workers).map(start).collect();
        let started = started.map_err(|e| e.to_string())?.into_iter();
        let ended = started.map(std::thread::ScopedJoinHandle::join);
        let all: Result<Vec<_>, _> = ended.collect();
        all.map_err(|why| format!("a parser stopped: {why:?}"))
    })
    .map(|all| all.concat())
}

fn one(file: &(String, String), known: &Known) -> Option<(String, Language, Source)> {
    let (path, text) = file;
    let source = known.get(file).cloned().unwrap_or_else(|| read(path, text));
    Some((path.clone(), language(path, text)?, source))
}

fn report(before: &Tree, now: &Tree, moved: &Moved) -> (String, bool) {
    let grown = compare::grown(before, now, moved).into_iter().map(failed);
    let lost = tests_kept::lost(before, now, moved);
    let mut lines: Vec<String> = grown.chain(lost).collect();
    let broken = lines.len();
    let read = tests_kept::changed(before, now, moved);
    let to_read = format!("tests for a reader: {}", read.len());
    lines.extend(read);
    lines.extend([
        to_read,
        format!("tests: {:?}", now.counts),
        format!("what the code still owes: {:?}", compare::totals(now)),
        format!("code rules: {broken} broken, {broken} failed\n"),
    ]);
    (lines.join("\n"), broken == 0)
}

fn failed(one: &Finding) -> String {
    let (file, name, size, says) = (&one.file, &one.name, one.size, one.rule.says());
    format!("FAIL {file}: {name} ({size}): {says} [CI-CODE-RULES]")
}
