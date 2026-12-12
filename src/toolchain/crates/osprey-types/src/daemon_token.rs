//! [ERR-MODEL-GAPS-DAEMON] Only `main(daemon: DaemonToken)` receives the
//! token an untimed `spawnDaemon(token)` worker needs, so no program can forge
//! one: `main` takes nothing else, and no `extern` or `type` may produce one.

use crate::names::DAEMON_TOKEN;
use crate::TypeError;
use osprey_ast::{Program, Stmt, TypeExpr};
use std::collections::BTreeSet;

const MAIN_SIGNATURE: &str = "`main` takes no parameters, or exactly one `daemon: DaemonToken`. Remove the other parameters.";
const FORGED_BY_EXTERN: &str = "An `extern` cannot take or return a `DaemonToken`: only `main(daemon: DaemonToken)` receives one. Pass the token down from `main` instead.";
const FORGED_BY_TYPE: &str =
    "`DaemonToken` is a built-in type only `main` receives. Rename this type.";

/// Every way a program could forge or mis-declare the daemon token.
pub(crate) fn check(program: &Program) -> Vec<TypeError> {
    let carriers = carriers(&program.statements);
    program
        .statements
        .iter()
        .filter_map(|statement| misuse(statement, &carriers))
        .collect()
}

/// The token and every user type that holds one, through aliases, record and
/// union fields, to a fixpoint: an extern returning any of them forges a token.
fn carriers(statements: &[Stmt]) -> BTreeSet<String> {
    let mut found = BTreeSet::from([DAEMON_TOKEN.to_owned()]);
    while let Some(name) = statements
        .iter()
        .find_map(|statement| new_carrier(statement, &found))
    {
        let _ = found.insert(name);
    }
    found
}

fn new_carrier(statement: &Stmt, found: &BTreeSet<String>) -> Option<String> {
    let Stmt::Type {
        name,
        variants,
        alias,
        ..
    } = statement
    else {
        return None;
    };
    let holds = alias.as_ref().is_some_and(|ty| mentions(ty, found))
        || variants
            .iter()
            .flat_map(|variant| &variant.fields)
            .any(|field| written_mentions(&field.ty, found));
    (holds && !found.contains(name)).then(|| name.clone())
}

/// Whether a field type as written names a carrier.
fn written_mentions(written: &str, found: &BTreeSet<String>) -> bool {
    written
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| found.contains(word))
}

fn misuse(statement: &Stmt, carriers: &BTreeSet<String>) -> Option<TypeError> {
    match statement {
        Stmt::Function {
            name,
            parameters,
            position,
            ..
        } if name == "main" => {
            let admitted = match parameters.as_slice() {
                [] => true,
                [only] => only.ty.as_ref().is_some_and(is_token),
                _ => false,
            };
            (!admitted).then(|| TypeError::new(MAIN_SIGNATURE).with_pos(*position))
        }
        Stmt::Extern {
            parameters,
            return_type,
            position,
            ..
        } => {
            let forged = parameters
                .iter()
                .any(|parameter| mentions(&parameter.ty, carriers))
                || return_type
                    .as_ref()
                    .is_some_and(|ty| mentions(ty, carriers));
            forged.then(|| TypeError::new(FORGED_BY_EXTERN).with_pos(*position))
        }
        Stmt::Type { name, position, .. } if name == DAEMON_TOKEN => {
            Some(TypeError::new(FORGED_BY_TYPE).with_pos(*position))
        }
        _ => None,
    }
}

fn is_token(ty: &TypeExpr) -> bool {
    ty.name == DAEMON_TOKEN && ty.generic_params.is_empty() && !ty.is_array && !ty.is_function
}

/// Whether a carrier appears anywhere inside `ty`.
fn mentions(ty: &TypeExpr, carriers: &BTreeSet<String>) -> bool {
    let inner = |inner: &TypeExpr| mentions(inner, carriers);
    carriers.contains(&ty.name)
        || ty.generic_params.iter().any(inner)
        || ty.array_element.as_deref().is_some_and(inner)
        || ty.parameter_types.iter().any(inner)
        || ty.return_type.as_deref().is_some_and(inner)
}
