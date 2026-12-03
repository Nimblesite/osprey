//! [PROOF-COVERAGE-IR] Function definitions in textual LLVM IR: each `define`,
//! its instruction count, and the names `ir_lean` gives it in Lean (the
//! symbol, and `base(types)` when no other function shares that signature).

/// One IR function definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The symbol, without `@` or quotes.
    pub name: String,
    /// `ir_lean`'s signature name: the symbol before `$mono`, then the
    /// parameter types (`ptr`, `iN`, or `other`).
    pub signature: String,
    /// Instructions in its body: no labels, comments or braces.
    pub lines: u64,
}

/// Every function `ir` defines, in order.
#[must_use]
pub fn definitions(ir: &str) -> Vec<Definition> {
    let mut found = Vec::new();
    let mut open: Option<(String, String, u64)> = None;
    for line in ir.lines() {
        let trimmed = line.trim();
        if let Some((name, signature, lines)) = open.take() {
            if trimmed == "}" {
                found.push(Definition {
                    name,
                    signature,
                    lines,
                });
            } else {
                open = Some((
                    name,
                    signature,
                    lines.saturating_add(u64::from(is_instruction(trimmed))),
                ));
            }
        } else if trimmed.starts_with("define ") && trimmed.ends_with('{') {
            open = header(trimmed).map(|(name, signature)| (name, signature, 0));
        }
    }
    found
}

/// The Lean names `ir_lean` gives each of `functions`: always `«symbol»`, and
/// `«signature»` when that signature is unique and differs from the symbol.
#[must_use]
pub fn lean_names(functions: &[Definition], function: &Definition) -> Vec<String> {
    let shared = functions
        .iter()
        .filter(|other| other.signature == function.signature)
        .count();
    let mut names = vec![function.name.clone()];
    if shared == 1 && function.signature != function.name {
        names.push(function.signature.clone());
    }
    names
}

fn is_instruction(line: &str) -> bool {
    let code = line.split(';').next().unwrap_or_default().trim();
    !code.is_empty() && !code.ends_with(':')
}

/// The symbol and signature name of a `define` line.
fn header(line: &str) -> Option<(String, String)> {
    let after_at = line.get(line.find('@')?.saturating_add(1)..)?;
    let (name, rest) = symbol(after_at)?;
    let params = rest.strip_prefix('(')?;
    let base = name.split("$mono").next().unwrap_or(&name);
    let types: Vec<String> = parameter_list(params).iter().map(|p| spelled(p)).collect();
    let signature = format!("{base}({})", types.join(","));
    Some((name, signature))
}

/// A symbol, quoted or bare, and the text after it.
fn symbol(text: &str) -> Option<(String, &str)> {
    if let Some(quoted) = text.strip_prefix('"') {
        let end = quoted.find('"')?;
        return Some((
            quoted.get(..end)?.to_owned(),
            quoted.get(end.saturating_add(1)..)?,
        ));
    }
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || "$._-".contains(c)))?;
    Some((text.get(..end)?.to_owned(), text.get(end..)?))
}

/// The top-level comma-separated parameters before the closing `)`.
fn parameter_list(params: &str) -> Vec<String> {
    let mut list = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    for c in params.chars() {
        match c {
            ')' if depth == 0 => break,
            ',' if depth == 0 => list.push(std::mem::take(&mut current)),
            '(' | '{' | '[' | '<' => {
                depth = depth.saturating_add(1);
                current.push(c);
            }
            ')' | '}' | ']' | '>' => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        list.push(current);
    }
    list
}

/// A parameter's type as `ir_lean` spells it in a signature name.
fn spelled(parameter: &str) -> String {
    let ty = parameter.split_whitespace().next().unwrap_or_default();
    let integer = ty
        .strip_prefix('i')
        .is_some_and(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()));
    if ty == "ptr" || ty.ends_with('*') {
        "ptr".to_owned()
    } else if integer {
        ty.to_owned()
    } else {
        "other".to_owned()
    }
}
