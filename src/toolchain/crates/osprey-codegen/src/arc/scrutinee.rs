//! A `match` over a handler-written `mut` cell (OF-05, [MEM-OWNERSHIP-STATIC]).

use super::ownership::Need;
use crate::builder::Codegen;
use crate::llty::Value;
use osprey_ast::Expr;

/// The scrutinee read from a cell is borrowed, and any call in an arm can reach
/// the handler that replaces the cell and frees the value the arm's bindings
/// and list views still point into. The match therefore takes its own owner
/// for its whole extent; ownership mode refuses that second owner by name.
pub(crate) fn hold_cell_scrutinee(cg: &mut Codegen, scrutinee: &Expr, disc: &Value) {
    let Expr::Identifier(name) = scrutinee else {
        return;
    };
    if !cg.cell_slots.contains_key(name) || !super::managed(cg, disc) {
        return;
    }
    super::second_owner_of(cg, disc, Some(name), Need::Shared);
    super::retain_val(cg, disc);
    super::own(cg, disc);
}

/// A cell read passed as an argument is borrowed by the callee, which can reach
/// the handler that frees it. ARC keeps the argument alive; ownership needs a
/// second owner there, so it refuses the call by name.
pub(crate) fn share_cell_argument(cg: &mut Codegen, argument: &Expr, value: &Value) {
    if let Expr::Identifier(name) = argument
        && cg.cell_slots.contains_key(name)
        && super::managed(cg, value)
    {
        super::second_owner_of(cg, value, Some(name), Need::Shared);
    }
}
