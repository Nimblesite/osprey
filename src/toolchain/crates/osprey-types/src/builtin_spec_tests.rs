//! The specs give the signature of every built-in, in a heading or on a line of
//! its own in a code block. Each is the signature that the compiler checks calls
//! against, so a specified `Result` can't ship as a number ([ERR-RESULT],
//! [FAILURE-EXPLICIT]).

use crate::builtin_docs::{builtin_doc_view, builtin_names, BuiltinDocView};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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

/// The signatures that a line gives: each code span of a heading, or the whole
/// line, with no body. The effect row says what performs, not what it answers.
fn signatures(line: &str) -> Vec<&str> {
    let texts: Vec<&str> = if line.starts_with('#') {
        line.split('`').skip(1).step_by(2).collect()
    } else {
        vec![line]
    };
    texts.into_iter().filter_map(bodiless).collect()
}

/// `text` when it is `name(params) -> answer` and no more.
fn bodiless(text: &str) -> Option<&str> {
    let text = text.strip_prefix("fn ").unwrap_or(text);
    let whole = !text.contains([';', '=', '`']) && !text.ends_with('{');
    (whole && text.contains(") -> ")).then(|| text.split(" ! ").next().unwrap_or(text))
}

/// The parts of `text` at the commas that stand in no bracket.
fn at_commas(text: &str) -> Vec<&str> {
    let mut depth = 0_i32;
    text.split(|c| {
        depth += i32::from(matches!(c, '(' | '<' | '{')) - i32::from(matches!(c, ')' | '>' | '}'));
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

/// The verdict on one signature of a built-in: its name, and what the compiler
/// says instead, "" when they agree.
type Verdict = (String, String);

/// The verdict on each signature of a built-in that `line` gives.
fn verdicts(line: &str) -> Vec<Verdict> {
    let compared = |text| {
        let (name, params, answer) = apart(text)?;
        let view = builtin_doc_view(name)?;
        let same = agrees(&view, &params, answer);
        let said = if same { String::new() } else { view.signature };
        Some((name.to_owned(), said))
    };
    signatures(line).into_iter().filter_map(compared).collect()
}

/// The built-ins of `names` that no verdict is about.
fn unspecified(names: &[String], found: &[Verdict]) -> Vec<String> {
    let specified: BTreeSet<&String> = found.iter().map(|(name, _)| name).collect();
    let missing = names.iter().filter(|name| !specified.contains(name));
    missing.cloned().collect()
}

#[test]
fn every_builtin_has_its_signature_in_the_specs() {
    let specs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../docs/specs");
    let mut found = Vec::new();
    for page in pages(&specs) {
        let text = std::fs::read_to_string(&page).expect("a page is text");
        for (at, line) in text.lines().enumerate() {
            for (name, compilers) in verdicts(line) {
                let place = format!("{}:{}", page.display(), at + 1);
                assert_eq!(compilers, "", "{place}: the compiler has another `{name}`");
                found.push((name, compilers));
            }
        }
    }
    let missing = unspecified(&builtin_names(), &found);
    assert!(
        missing.is_empty(),
        "no signature in docs/specs: {missing:?}"
    );
}

#[test]
fn a_builtin_with_no_signature_is_seen() {
    let names = ["sleep", "send"].map(str::to_owned);
    let given = verdicts("sleep(milliseconds: int) -> Unit");
    assert_eq!(unspecified(&names, &given), ["send"]);
    // Prose about a built-in gives no signature.
    let prose = verdicts("| `send(channel, value)` | `(Channel<T>, T) -> Unit` | Block. |");
    assert_eq!(unspecified(&names, &prose), names);
}

/// Lines that say what the compiler says.
const RIGHT: [&str; 6] = [
    "fn tlsClose(handle: int) -> Result<int, string>",
    "#### `listGet(list: List<T>, index: int) -> Result<T, IndexOutOfBounds>` [X]",
    "foldList(list: List<T>, initial: U, function: fn(U, T) -> U) -> U",
    "print(value: printable) -> Unit",
    "### `min(a: T, b: T) -> T` / `max(a: T, b: T) -> T`, for any `T` — [X]",
    "signalSnapshot(work: fn() -> T) -> { dependencies: List<string>, revision: int, value: T }",
];

/// Lines that differ from the compiler in one place each.
const WRONG: [&str; 8] = [
    "fn tlsClose(handle: int) -> int",
    "fn tlsClose(handle: string) -> Result<int, string>",
    "fn tlsClose() -> Result<int, string>",
    "#### `listGet(list: List<T>, index: int) -> Result<U, IndexOutOfBounds>`",
    "foldList(list: List<T>, initial: U, function: fn(T, U) -> U) -> U",
    "print(value: printable) -> int",
    "### `min(a: T, b: T) -> T` / `max(a: T, b: T) -> int`, for any `T` — [X]",
    "signalSnapshot(work: fn() -> T) -> { dependencies: List<string>, revision: int, value: int }",
];

/// Lines that give no signature of a built-in.
const OTHER: [&str; 3] = [
    "fn half(x: int) -> int = x",
    "text with print(x)",
    "unknownCall(x: int) -> int",
];

/// What the compiler says instead of each signature of `line`.
fn said(line: &str) -> Vec<String> {
    let found = verdicts(line).into_iter();
    found.map(|(_, compilers)| compilers).collect()
}

#[test]
fn a_wrong_signature_is_seen() {
    for line in RIGHT {
        let found = said(line);
        assert!(!found.is_empty(), "{line}");
        assert!(found.iter().all(String::is_empty), "{line}: {found:?}");
    }
    for line in WRONG {
        assert!(
            said(line).iter().any(|other| other.contains("->")),
            "{line}"
        );
    }
    for line in OTHER {
        assert!(said(line).is_empty(), "{line}");
    }
}
