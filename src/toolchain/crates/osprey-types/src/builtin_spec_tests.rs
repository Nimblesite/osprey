//! The specs give a signature for a built-in in a heading or on a line of its
//! own in a code block. Each is the signature that the compiler checks calls
//! against, so a specified `Result` can't ship as a number ([ERR-RESULT],
//! [FAILURE-EXPLICIT]).

use crate::builtin_docs::{builtin_doc_view, BuiltinDocView};
use std::path::{Path, PathBuf};

/// Fewer signatures than this means that the reader below has gone blind.
const FEWEST_COMPARED: usize = 150;

/// Every page of the specs.
fn pages(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).expect("the specs are in the repository");
    let paths = entries.map(|entry| entry.expect("a readable entry").path());
    paths
        .flat_map(|path| {
            if path.is_dir() {
                pages(&path)
            } else {
                vec![path]
            }
        })
        .filter(|path| path.extension().is_some_and(|kind| kind == "md"))
        .collect()
}

/// The signature that a line gives: a heading's first code span, or the whole
/// line, with no body. The effect row says what performs, not what it answers.
fn signature(line: &str) -> Option<&str> {
    let heading = || line.starts_with('#').then(|| line.split('`').nth(1));
    let text = heading().flatten().unwrap_or(line);
    let text = text.strip_prefix("fn ").unwrap_or(text);
    let bodiless = text.contains(") -> ") && !text.contains([';', '=', '{', '`']);
    bodiless.then(|| text.split(" ! ").next().unwrap_or(text))
}

/// The parts of `text` at the commas that stand in no bracket.
fn at_commas(text: &str) -> Vec<&str> {
    let mut depth = 0_i32;
    text.split(|c| {
        depth += i32::from(matches!(c, '(' | '<')) - i32::from(matches!(c, ')' | '>'));
        c == ',' && depth == 0
    })
    .collect()
}

/// `name(params) -> answer`, taken apart. Function types keep their arrows.
fn apart(signature: &str) -> Option<(&str, Vec<&str>, &str)> {
    let arrowless = signature.replace("->", "- ");
    let (name, _) = signature.split_once('(')?;
    let mut depth = 0_i32;
    let end = arrowless.char_indices().find(|&(_, c)| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ')' && depth == 0
    })?;
    let params = signature.get(name.len() + 1..end.0)?;
    let answer = signature.get(end.0 + 1..)?.trim().strip_prefix("->")?;
    let params = if params.is_empty() {
        vec![]
    } else {
        at_commas(params)
    };
    // `expect<T>(…)`: the name goes without its type parameters.
    let name = name.split('<').next().unwrap_or(name);
    Some((name, params, answer.trim()))
}

/// `text` in runs of letters and digits, and the single characters between them.
fn words(text: &str) -> Vec<&str> {
    let glued = |a: char, b: char| a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric();
    let mut cuts: Vec<usize> = text
        .char_indices()
        .zip(text.chars().skip(1))
        .filter(|&((_, a), b)| !glued(a, b))
        .map(|((at, a), _)| at + a.len_utf8())
        .collect();
    cuts.push(text.len());
    let starts = std::iter::once(0).chain(cuts.clone());
    starts
        .zip(cuts)
        .filter_map(|(from, to)| text.get(from..to))
        .collect()
}

/// Whether `word` names a type variable: one letter, or `t` and a number.
fn is_variable(word: &str) -> bool {
    let numbered = word.strip_prefix('t');
    let letter = word.len() == 1 && word.chars().all(char::is_alphanumeric);
    letter || numbered.is_some_and(|n| n.parse::<u32>().is_ok())
}

/// `types` with no spaces, function types written one way, and each type
/// variable named by where it first stands: `T` in a spec is `t0` here.
fn shape(types: &[&str]) -> String {
    let joined = types.join(";").replace("fn(", "(").replace(' ', "");
    let mut seen: Vec<&str> = Vec::new();
    let mut named = |word| {
        if !is_variable(word) {
            return word.to_owned();
        }
        if !seen.contains(&word) {
            seen.push(word);
        }
        let at = seen.iter().position(|known| *known == word);
        format!("'{}", at.unwrap_or_default())
    };
    words(&joined).into_iter().map(&mut named).collect()
}

/// The type of a `name: type` parameter.
fn typed(param: &str) -> &str {
    param.split_once(':').map_or(param, |(_, ty)| ty).trim()
}

/// Whether the spec's `params` and `answer` are the compiler's. A parameter that
/// takes one type of several is `printable` or `T` in the spec, and compared by its place only.
fn agrees(view: &BuiltinDocView, params: &[&str], answer: &str) -> bool {
    let ours: Vec<&str> = view.params.iter().map(|param| param.ty.as_str()).collect();
    let theirs: Vec<&str> = params.iter().map(|param| typed(param)).collect();
    let one_of = ours.iter().any(|ty| ty.contains(" | "));
    let whole = |types: &[&str], answer: &str| shape(&[types, &[answer]].concat());
    ours.len() == theirs.len()
        && shape(&[answer]) == shape(&[&view.return_type])
        && (one_of || whole(&theirs, answer) == whole(&ours, &view.return_type))
}

/// What the comparison answers for a spec line about a built-in: `None` for any
/// other line, else what the compiler says instead, "" when they agree.
fn verdict(line: &str) -> Option<String> {
    let (name, params, answer) = signature(line).and_then(apart)?;
    let view = builtin_doc_view(name)?;
    let same = agrees(&view, &params, answer);
    Some(if same { String::new() } else { view.signature })
}

/// The verdict on each line of `page` that is about a built-in, and where it is.
fn verdicts(page: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(page).expect("a page is text");
    let lines = text.lines().enumerate();
    lines
        .filter_map(|(at, line)| {
            let place = format!("{}:{}: {line}", page.display(), at + 1);
            Some((place, verdict(line)?))
        })
        .collect()
}

#[test]
fn every_signature_in_the_specs_is_the_compilers() {
    let specs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../docs/specs");
    let compared: Vec<_> = pages(&specs)
        .iter()
        .flat_map(|page| verdicts(page))
        .collect();
    for (place, compilers) in &compared {
        assert_eq!(compilers, "", "{place}: the compiler says otherwise");
    }
    assert!(compared.len() >= FEWEST_COMPARED, "{} read", compared.len());
}

/// Lines that say what the compiler says.
const RIGHT: [&str; 4] = [
    "fn tlsClose(handle: int) -> Result<int, string>",
    "#### `listGet(list: List<T>, index: int) -> Result<T, IndexOutOfBounds>` [X]",
    "foldList(list: List<T>, initial: U, function: fn(U, T) -> U) -> U",
    "print(value: printable) -> Unit",
];

/// Lines that differ from the compiler in one place each.
const WRONG: [&str; 6] = [
    "fn tlsClose(handle: int) -> int",
    "fn tlsClose(handle: string) -> Result<int, string>",
    "fn tlsClose() -> Result<int, string>",
    "#### `listGet(list: List<T>, index: int) -> Result<U, IndexOutOfBounds>`",
    "foldList(list: List<T>, initial: U, function: fn(T, U) -> U) -> U",
    "print(value: printable) -> int",
];

/// Lines that give no signature of a built-in.
const OTHER: [&str; 3] = [
    "fn half(x: int) -> int = x",
    "text with print(x)",
    "unknownCall(x: int) -> int",
];

#[test]
fn a_wrong_signature_is_seen() {
    for line in RIGHT {
        assert_eq!(verdict(line).as_deref(), Some(""), "{line}");
    }
    for line in WRONG {
        assert!(
            verdict(line).is_some_and(|said| said.contains("->")),
            "{line}"
        );
    }
    for line in OTHER {
        assert_eq!(verdict(line), None, "{line}");
    }
}
