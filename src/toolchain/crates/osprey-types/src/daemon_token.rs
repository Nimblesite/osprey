//! [ERR-MODEL-GAPS-DAEMON] Only `main(daemon: DaemonToken)` receives the
//! token an untimed `spawnDaemon(token)` worker needs, so no program can forge
//! one: `main` takes nothing else, and no `extern` or `type` may produce one.

use crate::names::DAEMON_TOKEN;
use crate::TypeError;
use osprey_ast::{Program, Stmt, TypeExpr};

const MAIN_SIGNATURE: &str = "`main` takes no parameters, or exactly one `daemon: DaemonToken`. Remove the other parameters.";
const FORGED_BY_EXTERN: &str = "An `extern` cannot take or return a `DaemonToken`: only `main(daemon: DaemonToken)` receives one. Pass the token down from `main` instead.";
const FORGED_BY_TYPE: &str =
    "`DaemonToken` is a built-in type only `main` receives. Rename this type.";

/// Every way a program could forge or mis-declare the daemon token.
pub(crate) fn check(program: &Program) -> Vec<TypeError> {
    program.statements.iter().filter_map(misuse).collect()
}

fn misuse(statement: &Stmt) -> Option<TypeError> {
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
            let forged = parameters.iter().any(|parameter| mentions(&parameter.ty))
                || return_type.as_ref().is_some_and(mentions);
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

/// Whether the token appears anywhere inside `ty`.
fn mentions(ty: &TypeExpr) -> bool {
    ty.name == DAEMON_TOKEN
        || ty.generic_params.iter().any(mentions)
        || ty.array_element.as_deref().is_some_and(mentions)
        || ty.parameter_types.iter().any(mentions)
        || ty.return_type.as_deref().is_some_and(mentions)
}
