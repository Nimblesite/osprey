//! Passes over the lowered program before it is written
//! [WASM-TARGET-DIRECT-PASSES]: small functions are inlined, functions nothing
//! reaches are dropped, and slots that never escape become locals.

use crate::ir::{Block, Function, Instr, Module, Ty, Val};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The largest function, in instructions, that is copied into its callers.
const INLINE_LIMIT: usize = 16;
/// How many times calls exposed by inlining are inlined in turn.
const INLINE_ROUNDS: usize = 2;
const MAIN: &str = "main";

pub(crate) fn optimize(module: &mut Module, exports: &[crate::Export<'_>]) {
    let mut serial = 0;
    for _ in 0..INLINE_ROUNDS {
        let small = small_functions(module);
        for function in &mut module.functions {
            inline(function, &small, &mut serial);
        }
    }
    module.functions.iter_mut().for_each(crate::fold::fold);
    drop_unreached(module, exports);
    module
        .functions
        .iter_mut()
        .for_each(crate::tail::loop_tail_calls);
    module.functions.iter_mut().for_each(promote);
}

/// Every global name `val` mentions.
pub(crate) fn names(val: &Val, out: &mut BTreeSet<String>) {
    match val {
        Val::Global(name) => drop(out.insert(name.clone())),
        Val::Cast(inner) => names(inner, out),
        Val::Gep(expr) => names(&expr.ptr, out),
        Val::Agg(items) => items.iter().for_each(|item| names(&item.val, out)),
        _ => {}
    }
}

fn mentions(function: &mut Function) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for instr in function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instrs)
    {
        instr.operands(&mut |val| names(val, &mut out));
    }
    out
}

fn small_functions(module: &mut Module) -> HashMap<String, Function> {
    let mut small = HashMap::new();
    for function in &mut module.functions {
        let size: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
        let plain = !function.outlined
            && function.name != MAIN
            && (function.inlined || size <= INLINE_LIMIT);
        if plain && !mentions(function).contains(&function.name) {
            drop(small.insert(function.name.clone(), function.clone()));
        }
    }
    small
}

/// The callee of a call that can be replaced by the callee's body.
fn inlinable<'a>(
    instr: &Instr,
    small: &'a HashMap<String, Function>,
    caller: &str,
) -> Option<&'a Function> {
    let Instr::Call { call, .. } = instr else {
        return None;
    };
    let Val::Global(name) = &call.callee else {
        return None;
    };
    let found = small.get(name).filter(|found| found.name != caller)?;
    (call.fixed.is_none() && call.args.len() == found.params.len()).then_some(found)
}

fn inline(function: &mut Function, small: &HashMap<String, Function>, serial: &mut usize) {
    let mut out = Vec::new();
    let mut ends = HashMap::new();
    for block in std::mem::take(&mut function.blocks) {
        let label = block.label.clone();
        let mut open = Block {
            label: label.clone(),
            instrs: Vec::new(),
        };
        for instr in block.instrs {
            match inlinable(&instr, small, &function.name) {
                Some(callee) => {
                    *serial += 1;
                    open = splice(&mut out, open, instr, callee, *serial);
                }
                None => open.instrs.push(instr),
            }
        }
        if open.label != label {
            drop(ends.insert(label, open.label.clone()));
        }
        out.push(open);
    }
    function.blocks = out;
    retarget_phis(function, &ends);
}

/// A block that was split now ends under another label: its successors'
/// phis name that one.
fn retarget_phis(function: &mut Function, ends: &HashMap<String, String>) {
    for instr in function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instrs)
    {
        if let Instr::Phi { incoming, .. } = instr {
            for (_, from) in incoming {
                if let Some(end) = ends.get(from) {
                    from.clone_from(end);
                }
            }
        }
    }
}

/// Replace the call `instr` at the end of `open` with the callee's blocks.
/// Returns the block the caller continues in.
fn splice(
    out: &mut Vec<Block>,
    mut open: Block,
    instr: Instr,
    callee: &Function,
    serial: usize,
) -> Block {
    let Instr::Call { dst, call } = instr else {
        return open;
    };
    let prefix = format!("in{serial}.");
    let rest = format!("{prefix}rest");
    let args: HashMap<&str, &Val> = callee
        .params
        .iter()
        .zip(&call.args)
        .map(|((_, name), arg)| (name.as_str(), &arg.val))
        .collect();
    let entry = callee
        .blocks
        .first()
        .map_or("", |block| block.label.as_str());
    open.instrs.push(Instr::Jump(format!("{prefix}{entry}")));
    out.push(open);
    let mut results = Vec::new();
    for block in &callee.blocks {
        out.push(copy(block, &prefix, &args, &rest, &mut results));
    }
    let mut after = Block {
        label: rest,
        instrs: Vec::new(),
    };
    if let (Some(dst), false) = (dst, call.ret == Ty::Void) {
        after.instrs.push(Instr::Phi {
            dst,
            ty: call.ret,
            incoming: results,
        });
    }
    after
}

/// One callee block with its names prefixed, its parameters replaced by the
/// arguments, and its returns turned into jumps to `rest`.
fn copy(
    block: &Block,
    prefix: &str,
    args: &HashMap<&str, &Val>,
    rest: &str,
    results: &mut Vec<(Val, String)>,
) -> Block {
    let label = format!("{prefix}{}", block.label);
    let mut instrs = block.instrs.clone();
    for instr in &mut instrs {
        instr.operands(&mut |val| {
            if let Val::Local(name) = val {
                *val = args.get(name.as_str()).map_or_else(
                    || Val::Local(format!("{prefix}{name}")),
                    |arg| (*arg).clone(),
                );
            }
        });
        instr.labels(&mut |to| *to = format!("{prefix}{to}"));
        if let Some(dst) = instr.dst() {
            *dst = format!("{prefix}{dst}");
        }
        if let Instr::Ret(value) = instr {
            results.extend(value.take().map(|value| (value.val, label.clone())));
            *instr = Instr::Jump(rest.to_string());
        }
    }
    Block { label, instrs }
}

/// Drop every function unreachable from the entry point, globals and exports.
fn drop_unreached(module: &mut Module, exports: &[crate::Export<'_>]) {
    let mut reached = BTreeSet::new();
    for global in &module.globals {
        global
            .init
            .iter()
            .for_each(|init| names(init, &mut reached));
    }
    let mut pending = vec![MAIN.to_string()];
    pending.extend(exports.iter().map(|export| export.symbol.to_owned()));
    pending.extend(reached.iter().cloned());
    let mut kept = HashSet::new();
    while let Some(name) = pending.pop() {
        if !kept.insert(name.clone()) {
            continue;
        }
        if let Some(function) = module
            .functions
            .iter_mut()
            .find(|function| function.name == name)
        {
            pending.extend(mentions(function));
        }
    }
    module
        .functions
        .retain(|function| kept.contains(&function.name));
}

fn scalar(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(1..=64) | Ty::F32 | Ty::F64 | Ty::Ptr)
}

/// Mark each scalar slot whose address is only loaded from and stored to
/// with the slot's own type.
fn promote(function: &mut Function) {
    let mut slots: HashMap<String, Ty> = HashMap::new();
    let mut escaped = HashSet::new();
    for instr in function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instrs)
    {
        let mut escape = |val: &mut Val| {
            if let Val::Local(name) = val {
                let _ = escaped.insert(name.clone());
            }
        };
        match instr {
            Instr::Alloca { dst, ty, .. } if scalar(ty) => {
                drop(slots.insert(dst.clone(), ty.clone()));
            }
            Instr::Load {
                ty,
                ptr: Val::Local(slot),
                ..
            } if slots.get(slot) == Some(ty) => {}
            Instr::Store {
                value,
                ptr: Val::Local(slot),
            } if slots.get(slot) == Some(&value.ty) => {
                escape(&mut value.val);
            }
            other => other.operands(&mut escape),
        }
    }
    for instr in function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instrs)
    {
        if let Instr::Alloca { dst, local, .. } = instr {
            *local = slots.contains_key(dst) && !escaped.contains(dst);
        }
    }
}
