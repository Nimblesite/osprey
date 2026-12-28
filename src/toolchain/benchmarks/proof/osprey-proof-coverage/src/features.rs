//! [PROOF-COVERAGE-FEATURES] Every language feature whose IR the emitted IR
//! score covers. The list is read from the compiler's own definitions, so a new
//! feature is unproven until somebody proves it: the constructs of the AST
//! schema, each operator for each type it takes, and every built-in function.
//!
//! The compiler emits other IR for each form of a feature: with and without
//! `try`, with an operand it can see, and each of these for wasm32. `scripts/proof/ir-features.txt`
//! ties each form to a function that is that form and nothing else, and a tie
//! counts only when a gate settles the function for every input and this run
//! broke the function and saw the theorem become false [PROOF-COVERAGE-BROKEN]. A feature is
//! proven when all of its forms are, and never by one of them.

use crate::compiled;
use crate::gates::{read, Gate, Target};
use crate::report::{Function, Kind, Report};
use crate::signatures::Counted;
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
const OPERATORS: [(&[&str], &[&str]); 9] = [
    (&["-", "*", "/", "%"], &["int", "float"]),
    (&["+"], &["int", "float", "string", "list"]),
    (&["==", "!="], &["int", "float", "string", "bool"]),
    (&["<", "<=", ">", ">="], &["int", "float", "string"]),
    (&["&&", "||", "!"], &["bool"]),
    (&["unary -"], &["int", "float"]),
    (&["+", "-", "*", "/", "%"], &SIZED),
    (&["==", "!=", "<", "<=", ">", ">="], &SIZED),
    (&["unary -"], &SIZED),
];
/// The integers and floats of a size of their own.
const SIZED: [&str; 8] = [
    "int8", "int16", "int32", "uint8", "uint16", "uint32", "float16", "float32",
];

/// The operators that can fail for an integer, so `try` changes what is emitted.
const FALLIBLE: [&str; 6] = ["+", "-", "*", "/", "%", "unary -"];
/// What stands before each form for wasm32, which a gate over wasm32's IR has to prove.
const WASM: &str = "wasm32 ";
/// The form with an operand that the compiler sees. A `bool` has two such operands, and each one on either side is a form
/// of its own.
const CONSTANT: &str = "constant";
const FLAGS: [&str; 2] = ["true", "false"];
const LEFT: &str = " on the left";
const RIGHT: &str = " on the right";
/// With both operands in sight the compiler emits something else again: each pair of a `bool` is a form.
const BOTH: &str = "two constants";
const AND: &str = " and ";

/// Every form of `feature` that is emitted differently, for this machine and
/// for wasm32. Nothing for a feature whose forms nobody has written down, which
/// then cannot count.
fn forms(feature: &Function) -> Vec<String> {
    let native: Vec<String> = if fallible(&feature.name) {
        let plain = std::iter::once("variables").chain(constants(&feature.name).iter().copied());
        let plain: Vec<String> = plain.map(str::to_owned).collect();
        let tries = plain.iter().map(|form| format!("try {form}")).collect();
        [plain, tries].concat()
    } else if feature.file != OPERATORS_FROM {
        Vec::new()
    } else if feature.name.ends_with(" bool") {
        let one_side = feature.name == "! bool";
        let each = FLAGS.iter().flat_map(|flag| {
            if one_side {
                return vec![format!("{CONSTANT} {flag}")];
            }
            let pairs = FLAGS.map(|other| format!("{flag}{AND}{other}"));
            [
                vec![format!("{flag}{LEFT}"), format!("{flag}{RIGHT}")],
                pairs.to_vec(),
            ]
            .concat()
        });
        std::iter::once("variables".to_owned())
            .chain(each)
            .collect()
    } else {
        let plain = std::iter::once("variables").chain(constants(&feature.name).iter().copied());
        plain.map(str::to_owned).collect()
    };
    let wasm = native.iter().map(|form| format!("{WASM}{form}")).collect();
    [native, wasm].concat()
}

/// How many of its operands the compiler can see in a feature of numbers or texts.
fn constants(name: &str) -> &'static [&'static str] {
    if name.starts_with("unary ") {
        &[CONSTANT]
    } else {
        &[CONSTANT, BOTH]
    }
}

fn fallible(name: &str) -> bool {
    name == "builtin intDiv"
        || name
            .rsplit_once(' ')
            .is_some_and(|(operator, ty)| FALLIBLE.contains(&operator) && ty.contains("int"))
}

/// Why the proof of a form does not count.
const UNSIGNED: &str = "its theorem is explanatory: two agents have not signed it";

/// Whether anybody has signed a theorem of `gate`.
fn vouched(counted: &Counted<'_>, gate: &Gate) -> bool {
    counted.signed().any(|name| {
        name.split_once('#')
            .is_some_and(|(file, _)| gate.modules.iter().any(|m| m == file))
    })
}

/// One line of [`TIES`].
struct Tie {
    feature: String,
    form: String,
    function: String,
    gate: String,
}

/// Every feature, with the gates that settle all of its forms for every input.
///
/// # Errors
/// When the schema or the ties cannot be read, a line is malformed or names a
/// feature, a form or a gate that does not exist, the tied function is not that
/// form, or it is not settled.
pub fn report(repo: &Path, builtins: &[String], gates: &[Gate]) -> Result<Report, String> {
    let mut functions = all(&read(&repo.join(SCHEMA))?, builtins)?;
    let counted = Counted::load(repo, gates)?;
    for tie in ties(&read(&repo.join(TIES))?)? {
        let at = format!("{TIES}: {}", tie.feature);
        let feature = functions
            .iter_mut()
            .find(|f| f.name == tie.feature)
            .ok_or_else(|| format!("{at} is not a language feature"))?;
        if !forms(feature).contains(&tie.form) || feature.forms.contains(&tie.form) {
            return Err(format!("{at} has no form {} left to prove", tie.form));
        }
        let gate = gates
            .iter()
            .find(|g| g.name == tie.gate)
            .ok_or_else(|| format!("{at}: there is no gate {}", tie.gate))?;
        if !settles(gate, &tie.function) {
            // Nobody vouches for any theorem of the gate, so all of them are explanatory and the form is unproven.
            if tie.function.ends_with(')') && !vouched(&counted, gate) {
                feature.refused.push(tie.gate);
                feature.because.push(UNSIGNED.to_owned());
                continue;
            }
            return Err(format!(
                "{at}: no theorem of {} settles {} for every input",
                tie.gate, tie.function
            ));
        }
        if !is_form(repo, gate, &tie)? {
            return Err(format!("{at}: {} is not `{}`", tie.function, tie.form));
        }
        let mut tied = Function::new(tie.function, &feature.file, 1, vec![tie.gate]);
        let function = tied.name.clone();
        compiled::hold(repo, gates, &mut tied, &function)?;
        if tied.verified() {
            feature.forms.push(tie.form);
        }
        feature.proven_in.extend(gate.modules.clone());
        feature.proofs.extend(tied.proofs);
        feature.refused.extend(tied.refused);
        feature.because.extend(tied.because);
        feature.says.extend(tied.says);
    }
    for feature in &mut functions {
        let wanted = forms(feature);
        if wanted.is_empty() || wanted.iter().any(|w| !feature.forms.contains(w)) {
            feature.proofs.clear();
        }
        feature.proofs.dedup();
    }
    Ok(Report::new(UNIT.to_owned(), Kind::Feature, functions))
}

/// The gates that the proof of some feature is tied to.
///
/// # Errors
/// When the ties cannot be read.
pub fn tied_gates(repo: &Path) -> Result<Vec<String>, String> {
    let ties = ties(&read(&repo.join(TIES))?)?;
    Ok(ties.into_iter().map(|tie| tie.gate).collect())
}

/// Whether the function that `tie` names is written in the form it stands for.
///
/// # Errors
/// When it is another feature, or more than this one.
fn is_form(repo: &Path, gate: &Gate, tie: &Tie) -> Result<bool, String> {
    let Target::Program { program, wasm, .. } = &gate.target else {
        return Ok(false);
    };
    let name = tie.function.split('(').next().unwrap_or_default();
    let source = read(&repo.join(program))?;
    let body = source
        .lines()
        .filter_map(|l| l.strip_prefix(&format!("fn {name}("))?.split_once('='))
        .map(|(_, body)| body)
        .next()
        .ok_or_else(|| format!("{program} does not define {name} on one line"))?;
    let words = || body.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '"'));
    if !uses_only(body, &tie.feature) {
        return Err(format!("{program}: {name} is not `{}` alone", tie.feature));
    }
    let native = tie.form.strip_prefix(WASM);
    let form = native.unwrap_or(&tie.form);
    let written =
        |w: &&str| w.starts_with(|c: char| c.is_ascii_digit() || c == '"') || FLAGS.contains(w);
    let seen: Vec<&str> = words().filter(written).collect();
    let (tries, form) = form
        .strip_prefix("try ")
        .map_or((false, form), |f| (true, f));
    let alone = |flag: &str| seen == [flag];
    let named = if let Some(flag) = form.strip_suffix(LEFT) {
        alone(flag) && body.trim().starts_with(flag)
    } else if let Some(flag) = form.strip_suffix(RIGHT) {
        alone(flag) && body.trim().ends_with(flag)
    } else if let Some((left, right)) = form.split_once(AND) {
        seen == [left, right] && body.trim().starts_with(left) && body.trim().ends_with(right)
    } else if let Some(flag) = form.strip_prefix("constant ") {
        alone(flag)
    } else {
        let held = [CONSTANT, BOTH].iter().position(|one| *one == form);
        seen.len() == held.map_or(0, |at| at.saturating_add(1))
    };
    if *wasm != native.is_some() || tries != words().any(|w| w == "try") || !named {
        return Ok(false);
    }
    if [CONSTANT, BOTH].contains(&form) {
        let held = if form == BOTH {
            "one pair of constants"
        } else {
            "one constant"
        };
        return Err(format!(
            "{program}: {name} holds {held}, {}, and `{form}` is every one",
            seen.join(AND)
        ));
    }
    Ok(true)
}

/// Whether `body` uses the operator or the built-in function `feature` once, and
/// no other operator or function.
fn uses_only(body: &str, feature: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut opened: Vec<&str> = body.split('(').collect();
    let _last = opened.pop();
    let called = opened.iter().filter_map(|before| {
        before
            .rsplit(|c| !word(c))
            .next()
            .filter(|name| !name.is_empty())
    });
    let operators = body.split(|c| !"+-*/%=!<>&|^".contains(c));
    let operators = operators.filter(|w| !w.is_empty());
    let used: Vec<&str> = called.chain(operators).collect();
    let name = ["builtin ", "unary "]
        .iter()
        .find_map(|kind| feature.strip_prefix(kind))
        .unwrap_or(feature);
    used == [name.split(' ').next().unwrap_or(name)]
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

/// The lines `feature | form | function(types) | gate`; `#` starts a comment.
fn ties(text: &str) -> Result<Vec<Tie>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| {
            // The operator `||` holds the separator, so the fields count from the end.
            let mut fields = line.rsplitn(4, " | ").map(|f| f.trim().to_owned());
            match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(gate), Some(function), Some(form), Some(feature)) => Ok(Tie {
                    feature,
                    form,
                    function,
                    gate,
                }),
                _ => Err(format!(
                    "{TIES}: not `feature | form | function | gate`: {line}"
                )),
            }
        })
        .collect()
}
