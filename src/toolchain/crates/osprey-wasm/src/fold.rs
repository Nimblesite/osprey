//! Constant folding [WASM-TARGET-DIRECT-PASSES]: a comparison, a bit operation
//! or a `select` of constants becomes its value, a branch on a constant
//! becomes a jump, and the blocks that leaves unreachable are dropped.

use crate::ir::{Function, Instr, Ty, Val};
use std::collections::{HashMap, HashSet};

/// Folding one value can expose another; this bounds the passes.
const ROUNDS: usize = 8;

pub(crate) fn fold(function: &mut Function) {
    for _ in 0..ROUNDS {
        let mut known = constants(function);
        known.extend(fields(function));
        substitute(function, &known);
        if !settle_branches(function) && known.is_empty() {
            break;
        }
        prune(function);
    }
    drop_read_aggregates(function);
}

/// What each `insertvalue` put where: the aggregate it changed, the field and the value.
type Inserted = HashMap<String, (Val, u32, Val)>;

/// Remove every `extractvalue` of a field some `insertvalue` wrote and return those values.
fn fields(function: &mut Function) -> HashMap<String, Val> {
    let mut inserted = Inserted::new();
    for instr in function.blocks.iter().flat_map(|block| &block.instrs) {
        if let Instr::Insert {
            dst,
            aggregate,
            index,
            value,
        } = instr
        {
            let made = (aggregate.clone(), *index, value.val.clone());
            drop(inserted.insert(dst.clone(), made));
        }
    }
    let mut known = HashMap::new();
    for block in &mut function.blocks {
        block
            .instrs
            .retain(|instr| match written(instr, &inserted) {
                Some((dst, val)) => known.insert(dst.to_string(), val).is_some(),
                None => true,
            });
    }
    known
}

fn written<'a>(instr: &'a Instr, inserted: &Inserted) -> Option<(&'a str, Val)> {
    let Instr::Extract {
        dst,
        aggregate,
        index,
    } = instr
    else {
        return None;
    };
    let mut from = aggregate;
    while let Val::Local(name) = from {
        let (rest, field, value) = inserted.get(name)?;
        if field == index {
            return Some((dst, value.clone()));
        }
        from = rest;
    }
    None
}

/// Drop each `insertvalue` whose aggregate nothing reads, the last of a chain first.
fn drop_read_aggregates(function: &mut Function) {
    loop {
        let mut read = HashSet::new();
        let mut unread = false;
        for block in &mut function.blocks {
            for instr in &mut block.instrs {
                instr.operands(&mut |val| {
                    if let Val::Local(name) = val {
                        let _ = read.insert(name.clone());
                    }
                });
            }
        }
        for block in &mut function.blocks {
            block.instrs.retain(|instr| {
                let dead = matches!(instr, Instr::Insert { dst, .. } if !read.contains(dst));
                unread |= dead;
                !dead
            });
        }
        if !unread {
            return;
        }
    }
}

/// `number` as a signed value of `ty`'s width.
fn signed(number: i128, ty: &Ty) -> i128 {
    let Ty::Int(bits @ 1..=64) = ty else {
        return number;
    };
    let shift = 128 - bits;
    (number << shift) >> shift
}

fn unsigned(number: i128, ty: &Ty) -> i128 {
    let Ty::Int(bits @ 1..=64) = ty else {
        return number;
    };
    number & ((1_i128 << bits) - 1)
}

fn compare(pred: &str, ty: &Ty, a: i128, b: i128) -> Option<bool> {
    let (sa, sb, ua, ub) = (
        signed(a, ty),
        signed(b, ty),
        unsigned(a, ty),
        unsigned(b, ty),
    );
    Some(match pred {
        "eq" => ua == ub,
        "ne" => ua != ub,
        "slt" => sa < sb,
        "sle" => sa <= sb,
        "sgt" => sa > sb,
        "sge" => sa >= sb,
        "ult" => ua < ub,
        "ule" => ua <= ub,
        "ugt" => ua > ub,
        "uge" => ua >= ub,
        _ => return None,
    })
}

fn bitwise(op: &str, ty: &Ty, left: &Val, right: &Val) -> Option<Val> {
    let ones = unsigned(-1, ty);
    match (op, left, right) {
        ("and", Val::Int(a), Val::Int(b)) => Some(Val::Int(a & b)),
        ("or", Val::Int(a), Val::Int(b)) => Some(Val::Int(a | b)),
        ("xor", Val::Int(a), Val::Int(b)) => Some(Val::Int(a ^ b)),
        ("and", Val::Int(a), _) | ("and", _, Val::Int(a)) if unsigned(*a, ty) == 0 => {
            Some(Val::Int(0))
        }
        ("and", Val::Int(a), other) | ("and", other, Val::Int(a)) if unsigned(*a, ty) == ones => {
            Some(other.clone())
        }
        ("or", Val::Int(a), other) | ("or", other, Val::Int(a)) if unsigned(*a, ty) == 0 => {
            Some(other.clone())
        }
        _ => None,
    }
}

/// The one value every incoming edge of a phi carries, itself aside.
fn merged(dst: &str, incoming: &[(Val, String)]) -> Option<Val> {
    let mut values = incoming
        .iter()
        .map(|(val, _)| val)
        .filter(|val| **val != Val::Local(dst.to_string()));
    let first = values.next()?;
    values.all(|val| val == first).then(|| first.clone())
}

/// The value an instruction is known to produce.
fn value_of(instr: &Instr) -> Option<(&str, Val)> {
    match instr {
        Instr::Compare {
            dst,
            float: false,
            pred,
            ty,
            left: Val::Int(a),
            right: Val::Int(b),
        } => Some((dst, Val::Int(i128::from(compare(pred, ty, *a, *b)?)))),
        Instr::Binary {
            dst,
            op,
            ty,
            left,
            right,
        } => Some((dst, bitwise(op, ty, left, right)?)),
        Instr::Select {
            dst,
            cond: Val::Int(cond),
            then,
            otherwise,
            ..
        } => Some((dst, if *cond & 1 == 1 { then } else { otherwise }.clone())),
        Instr::Phi { dst, incoming, .. } => Some((dst, merged(dst, incoming)?)),
        _ => None,
    }
}

/// Remove every instruction with a known value and return those values.
fn constants(function: &mut Function) -> HashMap<String, Val> {
    let mut known = HashMap::new();
    for block in &mut function.blocks {
        block.instrs.retain(|instr| match value_of(instr) {
            Some((dst, val)) => known.insert(dst.to_string(), val).is_some(),
            None => true,
        });
    }
    known
}

fn substitute(function: &mut Function, known: &HashMap<String, Val>) {
    for instr in function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instrs)
    {
        instr.operands(&mut |val| {
            for _ in 0..=known.len() {
                let Val::Local(name) = &*val else { return };
                let Some(found) = known.get(name) else { return };
                *val = found.clone();
            }
        });
    }
}

/// Turn each branch on a constant into a jump. Returns whether any changed.
fn settle_branches(function: &mut Function) -> bool {
    let mut changed = false;
    for instr in function
        .blocks
        .iter_mut()
        .filter_map(|block| block.instrs.last_mut())
    {
        let to = match instr {
            Instr::Branch {
                cond: Val::Int(cond),
                then,
                otherwise,
            } => if *cond & 1 == 1 { then } else { otherwise }.clone(),
            Instr::Switch {
                value,
                default,
                cases,
            } => {
                let Val::Int(number) = value.val else {
                    continue;
                };
                let hit = cases
                    .iter()
                    .find(|(case, _)| unsigned(*case, &value.ty) == unsigned(number, &value.ty));
                hit.map_or(&*default, |(_, to)| to).clone()
            }
            _ => continue,
        };
        *instr = Instr::Jump(to);
        changed = true;
    }
    changed
}

/// Drop the blocks nothing reaches and the phi values of edges that are gone.
fn prune(function: &mut Function) {
    let Some(entry) = function.blocks.first().map(|block| block.label.clone()) else {
        return;
    };
    let mut edges: HashSet<(String, String)> = HashSet::new();
    let mut reached = HashSet::from([entry.clone()]);
    let mut pending = vec![entry];
    while let Some(label) = pending.pop() {
        let Some(block) = function.blocks.iter().find(|block| block.label == label) else {
            continue;
        };
        for to in block.successors() {
            let _ = edges.insert((label.clone(), to.to_string()));
            if reached.insert(to.to_string()) {
                pending.push(to.to_string());
            }
        }
    }
    function
        .blocks
        .retain(|block| reached.contains(&block.label));
    for block in &mut function.blocks {
        let label = block.label.clone();
        for instr in &mut block.instrs {
            if let Instr::Phi { incoming, .. } = instr {
                incoming.retain(|(_, from)| edges.contains(&(from.clone(), label.clone())));
            }
        }
    }
}
