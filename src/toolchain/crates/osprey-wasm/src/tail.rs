//! A function that ends by calling itself becomes a loop
//! [WASM-TARGET-DIRECT-PASSES]: the call's arguments are assigned to the
//! parameters and control returns to the top, so recursion that the source
//! writes as a loop uses no stack.

use crate::ir::{Block, Function, Instr, Val};

const ENTRY: &str = "tail.entry";
const INCOMING: &str = ".in";

/// The block positions whose last instruction before the jump is a call to
/// the function itself, with the result only returned.
fn sites(function: &Function) -> Vec<usize> {
    let tail = |block: &Block| match block.instrs.as_slice() {
        [.., Instr::Call { dst, call }, Instr::Jump(next)] => {
            call.callee == Val::Global(function.name.clone())
                && call.fixed.is_none()
                && call.args.len() == function.params.len()
                && returns(function, dst.as_deref(), &block.label, next)
        }
        _ => false,
    };
    function
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| tail(block))
        .map(|(at, _)| at)
        .collect()
}

/// Following jumps and single phis from `label`, the value reaches a `ret`
/// with nothing else run on the way.
fn returns(function: &Function, value: Option<&str>, from: &str, label: &str) -> bool {
    let (mut value, mut from, mut label) = (value, from, label);
    for _ in 0..function.blocks.len() {
        let Some(block) = function.blocks.iter().find(|block| block.label == label) else {
            return false;
        };
        let mut rest = block.instrs.as_slice();
        if let [Instr::Phi { dst, incoming, .. }, after @ ..] = rest {
            let carried = |(val, source): &(Val, String)| source == from && as_local(val) == value;
            if value.is_none() || !incoming.iter().any(carried) {
                return false;
            }
            (value, rest) = (Some(dst.as_str()), after);
        }
        match rest {
            [Instr::Jump(to)] => (from, label) = (label, to),
            [Instr::Ret(None)] => return value.is_none(),
            [Instr::Ret(Some(result))] => return value.is_some() && as_local(&result.val) == value,
            _ => return false,
        }
    }
    false
}

fn as_local(val: &Val) -> Option<&str> {
    match val {
        Val::Local(name) => Some(name),
        _ => None,
    }
}

pub(crate) fn loop_tail_calls(function: &mut Function) {
    let sites = sites(function);
    let Some(head) = function.blocks.first().map(|block| block.label.clone()) else {
        return;
    };
    if sites.is_empty() {
        return;
    }
    let mut phis: Vec<Instr> = Vec::new();
    for (ty, name) in &mut function.params {
        let incoming = format!("{name}{INCOMING}");
        let first = (Val::Local(incoming.clone()), ENTRY.to_string());
        phis.push(Instr::Phi {
            dst: std::mem::replace(name, incoming),
            ty: ty.clone(),
            incoming: vec![first],
        });
    }
    for at in sites {
        let Some(block) = function.blocks.get_mut(at) else {
            continue;
        };
        drop(block.instrs.pop());
        let Some(Instr::Call { call, .. }) = block.instrs.pop() else {
            continue;
        };
        block.instrs.push(Instr::Jump(head.clone()));
        for (phi, arg) in phis.iter_mut().zip(call.args) {
            if let Instr::Phi { incoming, .. } = phi {
                incoming.push((arg.val, block.label.clone()));
            }
        }
    }
    if let Some(first) = function.blocks.first_mut() {
        drop(first.instrs.splice(0..0, phis));
    }
    function.blocks.insert(
        0,
        Block {
            label: ENTRY.to_string(),
            instrs: vec![Instr::Jump(head)],
        },
    );
}
