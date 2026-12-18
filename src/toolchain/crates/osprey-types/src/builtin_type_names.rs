//! Implements [TYPE-BUILTIN-NAMES]: a program may not declare a type under a
//! built-in type's name. Inference names types by their spelling, so a record
//! called `Unit` WAS the unit type to the checker and the backend: it lowered to
//! the unit word, a list of them was built as a list of scalars, and the memory
//! manager freed records that list still held (#672).

use crate::names;
use crate::TypeError;
use osprey_ast::{Program, Stmt};

/// Every built-in type name a declaration could otherwise take.
const RESERVED: &[&str] = &[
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

/// One error per program type declared under a built-in type's name.
pub(crate) fn check(program: &Program) -> Vec<TypeError> {
    program.statements.iter().filter_map(reused).collect()
}

fn reused(statement: &Stmt) -> Option<TypeError> {
    let Stmt::Type { name, position, .. } = statement else {
        return None;
    };
    RESERVED.contains(&name.as_str()).then(|| {
        TypeError::new(format!(
            "`{name}` is a built-in type, so a type with that name would be mistaken for it. Rename this type."
        ))
        .with_pos(*position)
    })
}
