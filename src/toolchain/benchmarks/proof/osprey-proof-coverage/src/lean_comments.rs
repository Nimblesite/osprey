//! The comment of one declaration in a Lean text, as Lean finds it. Only text that Lean is not asked about any
//! more is read here, such as a proof file in the commit of a signature.

/// What stands for the comment `n` of a declaration in the code: no Lean code holds this letter.
const MARK: char = '\u{1}';

/// The words that may stand between the comment of a theorem and `theorem`.
const MODIFIERS: [&str; 5] = ["private", "protected", "noncomputable", "nonrec", "public"];

/// The comment `/-- … -/` of the theorem with this full name. Nothing when it has none, or there is no such theorem.
pub(crate) fn above(lean: &str, theorem: &str) -> Option<String> {
    let (code, comments) = split(lean);
    let mut spaces: Vec<&str> = Vec::new();
    let mut comment: Option<usize> = None;
    let mut words = code.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if let Some(number) = word.strip_prefix(MARK) {
            comment = number.parse().ok();
            continue;
        }
        match word {
            "namespace" => spaces.push(words.next().unwrap_or_default()),
            // Nothing that is named inside gets the name of a section.
            "section" | "mutual" => spaces.push(""),
            "end" => {
                let _closed = spaces.pop();
            }
            "theorem" => {
                let name = words.next().map_or_default(name);
                if full(&spaces, name) == theorem {
                    return comments.get(comment?).cloned();
                }
            }
            _ if MODIFIERS.contains(&word) => continue,
            _ if word.starts_with("@[") => {
                let mut last = word;
                while !last.ends_with(']') {
                    last = words.next()?;
                }
                continue;
            }
            _ => {}
        }
        comment = None;
    }
    None
}

/// The name at the start of `word`, which binders or a colon may follow at once.
fn name(word: &str) -> &str {
    let end = word.find(['(', '{', '[', ':', '⦃']).unwrap_or(word.len());
    word.get(..end).unwrap_or(word).trim_end_matches('.')
}

/// The full name of what is called `name` inside `spaces`.
fn full(spaces: &[&str], name: &str) -> String {
    if let Some(whole) = name.strip_prefix("_root_.") {
        return whole.to_owned();
    }
    let parts = spaces.iter().copied().filter(|space| !space.is_empty());
    parts.chain([name]).collect::<Vec<_>>().join(".")
}

/// The code of `lean` without its comments and texts, and the comments of its declarations. Each of those leaves a
/// word of its own in the code: [`MARK`] and its number.
fn split(lean: &str) -> (String, Vec<String>) {
    let (mut code, mut comments) = (String::new(), Vec::new());
    let mut rest = lean;
    while let Some(letter) = rest.chars().next() {
        let taken = if rest.starts_with("--") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/-") {
            let end = comment_end(rest);
            code.push(' ');
            if let Some(said) = rest.get(..end).and_then(|c| c.strip_prefix("/--")) {
                code.push(MARK);
                code.push_str(&comments.len().to_string());
                code.push(' ');
                comments.push(said.strip_suffix("-/").unwrap_or(said).to_owned());
            }
            end
        } else if let Some(end) = text_end(rest, code.chars().next_back()) {
            code.push('"');
            end
        } else {
            code.push(letter);
            letter.len_utf8()
        };
        rest = rest.get(taken..).unwrap_or_default();
    }
    (code, comments)
}

/// Where the comment at the start of `text` ends. One can stand inside another.
fn comment_end(text: &str) -> usize {
    let (mut depth, mut at) = (0_usize, 0_usize);
    while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
        let step = if rest.starts_with("/-") {
            depth = depth.saturating_add(1);
            2
        } else if rest.starts_with("-/") {
            depth = depth.saturating_sub(1);
            2
        } else {
            rest.chars().next().map_or(1, char::len_utf8)
        };
        at = at.saturating_add(step);
        if depth == 0 {
            return at;
        }
    }
    text.len()
}

/// Where the text `"…"`, `r#"…"#` or the letter `'"'` at the start of `rest` ends, if there is one. `before` is the
/// letter in front of it: the `'` of `h'` and the `r` of `for` start nothing.
fn text_end(rest: &str, before: Option<char>) -> Option<usize> {
    let inside_a_word = before.is_some_and(|c| c.is_alphanumeric() || "_'!?".contains(c));
    if let Some(raw) = rest.strip_prefix('r').filter(|_| !inside_a_word) {
        let hashes = raw.len().saturating_sub(raw.trim_start_matches('#').len());
        let opened = raw.get(hashes..)?.strip_prefix('"');
        if let Some(body) = opened {
            let close = format!("\"{}", "#".repeat(hashes));
            let end = body.find(&close).map(|at| at.saturating_add(close.len()));
            let start = rest.len().saturating_sub(body.len());
            return Some(start.saturating_add(end.unwrap_or(body.len())));
        }
    }
    if let Some(body) = rest.strip_prefix('"') {
        return Some(closed(body, '"').map_or(rest.len(), |end| end.saturating_add(1)));
    }
    let body = rest.strip_prefix('\'').filter(|_| !inside_a_word)?;
    let one = body.starts_with('\\') || body.chars().nth(1) == Some('\'');
    one.then(|| closed(body, '\'').map(|end| end.saturating_add(1)))?
}

/// The place after the first `end` in `body` that no backslash stands before.
fn closed(body: &str, end: char) -> Option<usize> {
    let mut escaped = false;
    for (at, letter) in body.char_indices() {
        if letter == end && !escaped {
            return Some(at.saturating_add(letter.len_utf8()));
        }
        escaped = letter == '\\' && !escaped;
    }
    None
}
