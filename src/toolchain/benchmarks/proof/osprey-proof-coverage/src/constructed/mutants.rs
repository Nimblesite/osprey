//! [PROOF-CONSTRUCTED-BREAKS] Every small mistake somebody could make in a Lean
//! definition: another operator, two arguments swapped, a limit moved by one, a
//! condition dropped, one answer for everything. The gate makes them itself on
//! every run, so nobody can leave one out.

use std::ops::Range;

/// One broken copy of a Lean source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutant {
    /// The definition it breaks, without its namespace.
    pub definition: String,
    /// What was done to it, for a person to read.
    pub what: String,
    /// The whole source, broken.
    pub text: String,
}

/// What stands for an operator when somebody gets it wrong.
const OPERATORS: [(&str, &str); 15] = [
    ("+", "-"),
    ("-", "+"),
    ("*", "+"),
    ("/", "*"),
    ("%", "/"),
    ("<", "<="),
    ("<=", "<"),
    (">", ">="),
    (">=", ">"),
    ("==", "!="),
    ("!=", "=="),
    ("&&", "||"),
    ("||", "&&"),
    ("min", "max"),
    ("max", "min"),
];

/// An answer that no rule is about.
const ORDINARY: &str = "23456";

/// One definition of a source, as places in its text.
struct Definition<'a> {
    name: &'a str,
    /// Each parameter with its type.
    parameters: Vec<(&'a str, &'a str)>,
    answer: &'a str,
    body: Range<usize>,
}

/// Every break of every definition in `lean`, whose comments are gone.
///
/// # Errors
/// When a definition is written in a way that this reader does not know: it
/// would go unquestioned.
pub fn of(lean: &str) -> Result<Vec<Mutant>, String> {
    let mut found = Vec::new();
    for definition in definitions(lean)? {
        for (at, new, what) in edits(lean, &definition) {
            let before = lean.get(..at.start).unwrap_or_default();
            let after = lean.get(at.end..).unwrap_or_default();
            found.push(Mutant {
                definition: definition.name.to_owned(),
                what,
                text: [before, &new, after].concat(),
            });
        }
    }
    Ok(found)
}

/// The names of the definitions in `lean`, whose comments are gone.
///
/// # Errors
/// As [`of`].
pub fn names(lean: &str) -> Result<Vec<String>, String> {
    let all = definitions(lean)?;
    Ok(all.into_iter().map(|d| d.name.to_owned()).collect())
}

fn definitions(lean: &str) -> Result<Vec<Definition<'_>>, String> {
    let mut found = Vec::new();
    let mut at: usize = 0;
    let mut open: Option<usize> = None;
    for line in lean.split_inclusive('\n') {
        if !line.starts_with(char::is_whitespace)
            && let Some(start) = open.take()
        {
            found.push(definition(lean, start..at)?);
        }
        if line.starts_with("def ") {
            open = Some(at);
        }
        at = at.saturating_add(line.len());
    }
    if let Some(start) = open {
        found.push(definition(lean, start..at)?);
    }
    Ok(found)
}

fn definition(lean: &str, whole: Range<usize>) -> Result<Definition<'_>, String> {
    let text = lean.get(whole.clone()).unwrap_or_default();
    let unknown = || {
        let first = text.lines().next().unwrap_or_default();
        format!("this reader cannot break `{first}`, so it would count unquestioned")
    };
    let (header, body) = text.split_once(":=").ok_or_else(unknown)?;
    let (left, answer) = header.rsplit_once(':').ok_or_else(unknown)?;
    let (name, groups) = left
        .strip_prefix("def ")
        .and_then(|rest| rest.split_once(' '))
        .ok_or_else(unknown)?;
    let parameters = groups
        .split('(')
        .skip(1)
        .filter_map(|group| group.split(')').next()?.split_once(':'))
        .flat_map(|(names, ty)| names.split_whitespace().map(move |name| (name, ty.trim())))
        .collect();
    Ok(Definition {
        name,
        parameters,
        answer: answer.trim(),
        body: whole.end.saturating_sub(body.len())..whole.end,
    })
}

type Edit = (Range<usize>, String, String);

fn edits(lean: &str, of: &Definition<'_>) -> Vec<Edit> {
    let words = words(lean, of.body.clone());
    let mut found = Vec::new();
    let mut before = "(";
    for (index, (at, word)) in words.iter().enumerate() {
        let sign = *word == "-"
            && (matches!(before, "if" | "then" | "else")
                || !before.ends_with(|c: char| c == ')' || c.is_alphanumeric()));
        before = word;
        if sign {
            found.push((
                at.clone(),
                " ".to_owned(),
                "a minus sign is gone".to_owned(),
            ));
            continue;
        }
        found.extend(slips(of, word).map(|(new, what)| (at.clone(), new, what)));
        if *word == "if" {
            found.extend(dropped(lean, words.get(index..).unwrap_or_default()));
        }
    }
    let answers: &[&str] = match of.answer {
        "Bool" => &["true", "false"],
        _ => &["0", "1", ORDINARY],
    };
    found.extend(answers.iter().map(|answer| {
        let body = format!(" {answer}\n");
        (
            of.body.clone(),
            body,
            format!("it always answers `{answer}`"),
        )
    }));
    found
}

/// The other words that somebody could have written for `word`.
fn slips(of: &Definition<'_>, word: &str) -> impl Iterator<Item = (String, String)> {
    let operator = OPERATORS.iter().find(|(old, _)| *old == word);
    let mut new: Vec<String> = operator
        .map(|(_, new)| (*new).to_owned())
        .into_iter()
        .collect();
    if let Ok(limit) = word.parse::<u128>() {
        new.push(limit.saturating_add(1).to_string());
        new.extend(limit.checked_sub(1).map(|n| n.to_string()));
    }
    if let Some((_, ty)) = of.parameters.iter().find(|(name, _)| *name == word) {
        let others = of.parameters.iter().filter(|(n, t)| t == ty && *n != word);
        new.extend(others.map(|(name, _)| (*name).to_owned()));
    }
    let old = word.to_owned();
    new.into_iter().map(move |new| {
        let what = format!("`{old}` became `{new}`");
        (new, what)
    })
}

/// The condition between `if`, the first of `words`, and its `then`, gone.
fn dropped(lean: &str, words: &[(Range<usize>, &str)]) -> Vec<Edit> {
    let Some(((start, _), (end, _))) = words.get(1).zip(words.iter().find(|(_, w)| *w == "then"))
    else {
        return Vec::new();
    };
    let at = start.start..end.start;
    let test = lean.get(at.clone()).unwrap_or_default().trim();
    ["true", "false"]
        .map(|always| {
            let what = format!("the condition `{test}` became `{always}`");
            (at.clone(), format!("{always} "), what)
        })
        .into()
}

/// The names, numbers and operators of a part of `lean`, with their places.
fn words(lean: &str, part: Range<usize>) -> Vec<(Range<usize>, &str)> {
    let kind = |c: char| match c {
        c if c.is_alphanumeric() || matches!(c, '_' | '.' | '\'') => 0,
        c if c.is_whitespace() => 1,
        '(' | ')' => 2,
        _ => 3,
    };
    let mut found = Vec::new();
    let mut at = part.start;
    let mut rest = lean.get(part).unwrap_or_default();
    while let Some(first) = rest.chars().next() {
        let same = |c: char| kind(c) == kind(first) && !matches!(first, '(' | ')');
        let end = rest
            .find(|c| !same(c))
            .unwrap_or(rest.len())
            .max(first.len_utf8());
        let (word, after) = rest.split_at(end);
        let next = at.saturating_add(end);
        if kind(first) != 1 {
            found.push((at..next, word));
        }
        (at, rest) = (next, after);
    }
    found
}
