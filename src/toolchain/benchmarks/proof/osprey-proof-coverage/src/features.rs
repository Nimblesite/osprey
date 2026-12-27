//! [PROOF-COVERAGE-FEATURES] Every language feature whose IR the emitted IR
//! score covers. The list is read from the compiler's own definitions, so a new
//! feature is unproven until somebody proves it: the constructs of the AST
//! schema, each operator for each type it takes, and every built-in function.
//!
//! `scripts/proof/ir-features.txt` ties a feature to a function whose emitted
//! IR is that feature and nothing else. The tie counts only when a gate settles
//! that function for every input. A feature with no line stays unproven.

use crate::gates::{read, Gate};
use crate::report::{Function, Kind, Report};
use std::path::Path;

/// The AST's one definition.
pub const SCHEMA: &str = "src/toolchain/schemas/ast.td";
/// Which function's proof stands for which feature.
pub const TIES: &str = "scripts/proof/ir-features.txt";
/// The unit every feature is reported in.
pub const UNIT: &str = "language features";

/// Where each operator and each built-in function is listed.
const OPERATORS_FROM: &str = "operators";
const BUILTINS_FROM: &str = "built-ins";
/// The groups the features are divided into, with where each one is listed.
pub const GROUPS: [(&str, &str); 3] = [
    ("constructs", SCHEMA),
    ("operators", OPERATORS_FROM),
    ("builtins", BUILTINS_FROM),
];

/// The unions of the schema whose variants a program can use.
const UNIONS: [&str; 5] = [
    "Expr",
    "Stmt",
    "Pattern",
    "InterpolatedPart",
    "SelectOperation",
];
/// The variants that emit no code of their own, and the two that [`OPERATORS`]
/// lists type by type.
const LEFT_OUT: [&str; 9] = [
    "Stmt.Import",
    "Stmt.Namespace",
    "Stmt.Type",
    "Stmt.Signature",
    "Stmt.Expr",
    "InterpolatedPart.Text",
    "InterpolatedPart.Expr",
    "Expr.Binary",
    "Expr.Unary",
];
/// Each operator with every type it takes.
const OPERATORS: [(&[&str], &[&str]); 6] = [
    (&["-", "*", "/", "%"], &["int", "float"]),
    (&["+"], &["int", "float", "string", "list"]),
    (&["==", "!="], &["int", "float", "string", "bool"]),
    (&["<", "<=", ">", ">="], &["int", "float", "string"]),
    (&["&&", "||", "!"], &["bool"]),
    (&["unary -"], &["int", "float"]),
];

/// One line of [`TIES`].
struct Tie {
    feature: String,
    function: String,
    gate: String,
}

/// Every feature, with the gates that settle it for every input.
///
/// # Errors
/// When the schema or the ties cannot be read, a line is malformed or names a
/// feature or a gate that does not exist, or the tied function is not settled.
pub fn report(repo: &Path, builtins: &[String], gates: &[Gate]) -> Result<Report, String> {
    let mut functions = all(&read(&repo.join(SCHEMA))?, builtins)?;
    for tie in ties(&read(&repo.join(TIES))?)? {
        let at = format!("{TIES}: {}", tie.feature);
        let feature = functions
            .iter_mut()
            .find(|f| f.name == tie.feature)
            .ok_or_else(|| format!("{at} is not a language feature"))?;
        let gate = gates
            .iter()
            .find(|g| g.name == tie.gate)
            .ok_or_else(|| format!("{at}: there is no gate {}", tie.gate))?;
        if !settles(gate, &tie.function) {
            return Err(format!(
                "{at}: no theorem of {} settles {} for every input",
                tie.gate, tie.function
            ));
        }
        feature.proofs.push(tie.gate);
    }
    Ok(Report::new(UNIT.to_owned(), Kind::Feature, functions))
}

/// Whether `gate` settles `name(types)` for every value of those LLVM types.
fn settles(gate: &Gate, signature: &str) -> bool {
    let Some((name, types)) = signature
        .strip_suffix(')')
        .and_then(|open| open.split_once('('))
    else {
        return false;
    };
    let types: Vec<String> = types
        .split(',')
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect();
    gate.settles(&[signature.to_owned(), name.to_owned()], &types)
}

fn all(schema: &str, builtins: &[String]) -> Result<Vec<Function>, String> {
    let mut found = Vec::new();
    for union in UNIONS {
        let variants = variants(schema, union);
        if variants.is_empty() {
            return Err(format!("{SCHEMA} has no union {union}"));
        }
        found.extend(
            variants
                .into_iter()
                .map(|variant| (format!("{union}.{variant}"), SCHEMA)),
        );
    }
    if let Some(gone) = LEFT_OUT
        .iter()
        .find(|name| !found.iter().any(|(f, _)| f == *name))
    {
        return Err(format!(
            "{SCHEMA} has no {gone}, which the score leaves out"
        ));
    }
    found.retain(|(name, _)| !LEFT_OUT.contains(&name.as_str()));
    found.extend(OPERATORS.iter().flat_map(|(operators, types)| {
        operators.iter().flat_map(|op| {
            types
                .iter()
                .map(move |ty| (format!("{op} {ty}"), OPERATORS_FROM))
        })
    }));
    found.extend(
        builtins
            .iter()
            .map(|b| (format!("builtin {b}"), BUILTINS_FROM)),
    );
    Ok(found
        .into_iter()
        .map(|(name, from)| Function::new(name, from, 1, Vec::new()))
        .collect())
}

/// The names of `union`'s variants: the lines one level inside its braces that
/// start with a capital.
fn variants(schema: &str, union: &str) -> Vec<String> {
    let mut depth = 0_i32;
    let mut found = Vec::new();
    let head = format!("union {union} {{");
    let body = schema.lines().skip_while(|l| l.trim_end() != head).skip(1);
    for line in body.map(|l| l.split('#').next().unwrap_or_default().trim()) {
        if depth == 0 && line == "}" {
            break;
        }
        if depth == 0 && line.starts_with(|c: char| c.is_ascii_uppercase()) {
            let name = line.split(|c: char| !c.is_ascii_alphanumeric()).next();
            found.extend(name.map(str::to_owned));
        }
        for c in line.chars() {
            depth = match c {
                '{' => depth.saturating_add(1),
                '}' => depth.saturating_sub(1),
                _ => depth,
            };
        }
    }
    found
}

/// The lines `feature | function(types) | gate`; `#` starts a comment.
fn ties(text: &str) -> Result<Vec<Tie>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| {
            // The operator `||` holds the separator, so the fields count from the end.
            let mut fields = line.rsplitn(3, " | ").map(|f| f.trim().to_owned());
            match (fields.next(), fields.next(), fields.next()) {
                (Some(gate), Some(function), Some(feature)) => Ok(Tie {
                    feature,
                    function,
                    gate,
                }),
                _ => Err(format!("{TIES}: not `feature | function | gate`: {line}")),
            }
        })
        .collect()
}
