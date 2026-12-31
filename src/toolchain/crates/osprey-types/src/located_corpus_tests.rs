//! `[TYPE-ERROR-LOCATED]` over the language corpus — no mutated program
//! yields a type error without a position (#455).
//!
//! Every Default and ML program of `src/osprey/tests` is broken in small ways
//! (a misspelt field, a string where a number stood, an extra argument), and
//! each mutant that still parses is type-checked. The checker may report
//! whatever it finds; it may not report it without a line.

use crate::check::check_program;
use osprey_syntax::{parse_program_with_flavor, Flavor};
use std::path::{Path, PathBuf};

/// How many sites of one program each mutation is tried at.
const SITES: usize = 2;

/// Threads the corpus is split across.
const WORKERS: usize = 8;

/// A mutation: the byte it looks for, and the text it writes at that byte
/// when the bytes around it qualify.
type Mutation = fn(&[u8], usize) -> Option<(usize, &'static str)>;

/// `.field` becomes `.zzfield`: a field no record declares.
fn misspelt_field(source: &[u8], at: usize) -> Option<(usize, &'static str)> {
    let field = source.get(at.checked_add(1)?)?.is_ascii_lowercase();
    let receiver = source.get(at.checked_sub(1)?)?.is_ascii_alphanumeric();
    (source.get(at) == Some(&b'.') && field && receiver).then_some((1, ".zz"))
}

/// `name(` becomes `name(true, `: one argument too many, of the wrong type.
fn extra_argument(source: &[u8], at: usize) -> Option<(usize, &'static str)> {
    let callee = source.get(at.checked_sub(1)?)?.is_ascii_lowercase();
    let argument = source.get(at.checked_add(1)?)?.is_ascii_alphanumeric();
    (source.get(at) == Some(&b'(') && callee && argument).then_some((1, "(true, "))
}

/// `"text")` becomes `7)`: a number where a string was passed.
fn number_for_string(source: &[u8], at: usize) -> Option<(usize, &'static str)> {
    let rest = source.get(at.checked_add(1)?..)?;
    let close = rest.iter().position(|byte| *byte == b'"')?;
    let plain = rest.get(..close)?.iter().all(u8::is_ascii_lowercase);
    let passed = rest.get(close.checked_add(1)?) == Some(&b')');
    (source.get(at) == Some(&b'"') && plain && passed).then_some((close.checked_add(2)?, "7"))
}

/// `source` with `mutation` applied at its `site`-th qualifying byte.
fn mutant(source: &str, mutation: Mutation, site: usize) -> Option<String> {
    let bytes = source.as_bytes();
    let (at, (width, text)) = (0..bytes.len())
        .filter_map(|at| mutation(bytes, at).map(|edit| (at, edit)))
        .nth(site)?;
    let tail = source.get(at.checked_add(width)?..)?;
    Some(format!("{}{text}{tail}", source.get(..at)?))
}

/// Every Default and ML test program under `dir`, recursively.
pub(crate) fn programs(dir: &Path) -> Vec<(Flavor, PathBuf)> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .flat_map(|entry| match entry.path() {
            path if path.is_dir() => programs(&path),
            path => match path.extension().and_then(|e| e.to_str()) {
                Some("osp") => vec![(Flavor::Default, path)],
                Some("ospml") => vec![(Flavor::Ml, path)],
                _ => Vec::new(),
            },
        })
        .collect()
}

/// The unlocated errors of one mutant of `path`, with what produced them.
fn unlocated(flavor: Flavor, path: &Path, source: &str) -> Option<String> {
    let parsed = parse_program_with_flavor(source, flavor);
    let errors = if parsed.errors.is_empty() {
        check_program(&parsed.program)
    } else {
        Vec::new()
    };
    let lost: Vec<_> = errors.iter().filter(|e| e.position.is_none()).collect();
    (!lost.is_empty()).then(|| format!("{}: {lost:?}\n{source}", path.display()))
}

/// How many mutants of `programs` were checked, and each unlocated error.
fn survey(programs: &[(Flavor, PathBuf)]) -> (usize, Vec<String>) {
    let mutations: [Mutation; 3] = [misspelt_field, extra_argument, number_for_string];
    let mut checked = 0_usize;
    let mut faults = Vec::new();
    for (flavor, path) in programs {
        let source = std::fs::read_to_string(path).unwrap_or_default();
        for mutation in mutations {
            for broken in (0..SITES).filter_map(|site| mutant(&source, mutation, site)) {
                checked = checked.saturating_add(1);
                faults.extend(unlocated(*flavor, path, &broken));
            }
        }
    }
    (checked, faults)
}

/// No mutant of any corpus program reports a type error without a position,
/// and the corpus and its mutants are large enough for that to mean something.
#[test]
fn no_mutated_corpus_program_reports_an_unlocated_error() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../osprey/tests");
    let corpus = programs(Path::new(root));
    assert!(corpus.len() > 300, "found {} programs", corpus.len());
    let surveys: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = corpus
            .chunks(corpus.len().div_ceil(WORKERS))
            .map(|chunk| scope.spawn(move || survey(chunk)))
            .collect();
        workers.into_iter().filter_map(|w| w.join().ok()).collect()
    });
    assert_eq!(surveys.len(), WORKERS, "a worker panicked");
    let checked: usize = surveys.iter().map(|(count, _)| count).sum();
    let faults: Vec<&String> = surveys.iter().flat_map(|(_, faults)| faults).collect();
    assert!(checked > 1000, "only {checked} mutants were checked");
    assert!(faults.is_empty(), "{} unlocated: {faults:#?}", faults.len());
}
