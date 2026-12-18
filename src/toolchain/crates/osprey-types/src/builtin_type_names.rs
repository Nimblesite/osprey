//! Implements [TYPE-BUILTIN-NAMES]: a program may not declare a type under a
//! built-in type's name. Inference names types by their spelling, so a record
//! called `Unit` WAS the unit type to the checker and the backend: it lowered to
//! the unit word, a list of them was built as a list of scalars, and the memory
//! manager freed records that list still held (#672).

use crate::names;
use crate::numeric::Numeric;
use crate::TypeError;
use osprey_ast::{Program, Stmt};

/// Every built-in type name a declaration could otherwise take.
/// A numeric spelling (`int`, `float32`, ...) is reserved through
/// [`Numeric::of_name`], so a new width is covered the day it is added.
const RESERVED: &[&str] = &[
    names::STRING,
    names::BOOL,
    names::ANY,
    names::NEVER,
    names::UNIT,
    names::LIST,
    names::MAP,
    names::ITERATOR,
    names::FIBER,
    names::CHANNEL,
    names::PTR,
    names::SIGNAL_SNAPSHOT,
    names::GPU_BUFFER,
    names::CAPABILITY,
    names::DAEMON_TOKEN,
];

/// Whether `name` already names a built-in type.
fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name) || Numeric::of_name(name).is_some()
}

/// One error per file-scope program type declared under a built-in type's
/// name. A namespace's types are mangled under its name, so they never meet
/// a built-in and are not checked.
pub(crate) fn check(program: &Program) -> Vec<TypeError> {
    program.statements.iter().filter_map(reused).collect()
}

fn reused(statement: &Stmt) -> Option<TypeError> {
    let Stmt::Type { name, position, .. } = statement else {
        return None;
    };
    is_reserved(name).then(|| {
        TypeError::new(format!(
            "`{name}` is a built-in type, so a type with that name would be mistaken for it. Rename this type."
        ))
        .with_pos(*position)
    })
}
