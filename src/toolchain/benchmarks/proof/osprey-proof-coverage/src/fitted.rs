//! [PROOF-GUARD-SIGNED] Applies a signer's break to the definition that it changes.
//!
//! A patch quotes the lines around its change, and they may belong to another
//! definition or to a comment. Only the lines of the changed definition count
//! here, wherever it stands in the file now, so moving or rewriting what stands
//! beside it leaves the break good. Changing a line that it quotes does not.

/// One change of a patch: the lines that it expects and the lines that it leaves.
#[derive(Debug, Default)]
struct Change {
    before: Vec<String>,
    after: Vec<String>,
}

/// `source` with the break `patch` in it. `function` says which definition is
/// meant when the lines that change stand in several.
///
/// # Errors
/// When the patch is none, or no one place in the source has its lines.
pub fn apply(source: &str, patch: &str, function: &str) -> Result<String, String> {
    let changes = changes(patch)?;
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    for change in &changes {
        let at = place(&lines, change, function)?;
        let end = at.saturating_add(change.before.len());
        let _old = lines.splice(at..end, change.after.iter().cloned());
    }
    Ok(lines
        .iter()
        .flat_map(|line| [line.as_str(), "\n"])
        .collect())
}

fn changes(patch: &str) -> Result<Vec<Change>, String> {
    let mut hunks: Vec<Vec<&str>> = Vec::new();
    for line in patch.lines() {
        if line.starts_with("@@ ") {
            hunks.push(Vec::new());
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.push(line);
        }
    }
    if hunks.is_empty() {
        return Err("its break is no patch".to_owned());
    }
    hunks.iter().map(|hunk| change(hunk)).collect()
}

/// The changed lines of a hunk, and around them only what the same definition holds.
fn change(hunk: &[&str]) -> Result<Change, String> {
    let changed = |line: &&str| line.starts_with('-') || line.starts_with('+');
    let first = hunk.iter().position(changed);
    let last = hunk.iter().rposition(changed);
    let (Some(first), Some(last)) = (first, last) else {
        return Err("its break changes nothing".to_owned());
    };
    let (above, rest) = hunk.split_at(first);
    let (core, below) = rest.split_at(last.saturating_sub(first).saturating_add(1));
    let body = |line: &&&str| line.starts_with("  ") && !line.trim().is_empty();
    // The heading of a definition is the one line of it that is not indented.
    let headed = core
        .iter()
        .any(|line| line.get(1..).is_some_and(is_heading));
    let mut start = above.len();
    while !headed && start > 0 {
        start = start.saturating_sub(1);
        let Some(line) = above.get(start) else { break };
        if line.get(1..).is_some_and(is_heading) {
            break;
        }
        if !body(&line) {
            start = start.saturating_add(1);
            break;
        }
    }
    let kept = above.iter().skip(start).chain(core);
    let mut found = Change::default();
    for line in kept.chain(below.iter().take_while(body)) {
        let text = line.get(1..).unwrap_or_default().to_owned();
        match line.as_bytes().first() {
            Some(b'-') => found.before.push(text),
            Some(b'+') => found.after.push(text),
            Some(b'\\') => {}
            _ => {
                found.before.push(text.clone());
                found.after.push(text);
            }
        }
    }
    if found.before.is_empty() {
        return Err("its break names no line of the code".to_owned());
    }
    Ok(found)
}

fn is_heading(line: &str) -> bool {
    line.starts_with(|c: char| c.is_ascii_alphabetic() || c == '@')
}

/// Where the lines that `change` expects start: in one place of the file, or else in one place of `function`.
fn place(lines: &[String], change: &Change, function: &str) -> Result<usize, String> {
    let found: Vec<usize> = lines
        .windows(change.before.len())
        .enumerate()
        .filter_map(|(at, window)| (window == change.before.as_slice()).then_some(at))
        .collect();
    let own = |at: &&usize| heading(lines, **at).is_some_and(|name| name == last_name(function));
    let mine: Vec<&usize> = found.iter().filter(own).collect();
    match (found.as_slice(), mine.as_slice()) {
        ([], _) => Err("its break does not apply to the code as it is".to_owned()),
        ([at], _) => Ok(*at),
        (_, [at]) => Ok(**at),
        _ => Err("its break fits several places".to_owned()),
    }
}

/// The name of the definition that line `at` stands in.
fn heading(lines: &[String], at: usize) -> Option<&str> {
    let above = lines.iter().take(at.saturating_add(1)).rev();
    let line = above.map(String::as_str).find(|line| is_heading(line))?;
    let mut words = line.split_whitespace();
    let _keyword = words.find(|word| *word == "def")?;
    words.next()
}

fn last_name(function: &str) -> &str {
    function.rsplit('.').next().unwrap_or(function)
}
