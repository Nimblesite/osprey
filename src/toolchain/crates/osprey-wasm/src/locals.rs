//! [WASM-TARGET-DIRECT-EMIT] Bound worker stack use by recycling temporaries.
//! Only recycle locals first written and last accessed within one straight-line
//! region. No branch can enter between those accesses, even on a loop back edge.
use crate::body::{Emit, Ins};
use std::collections::HashMap;
use wasm_encoder::ValType;

struct Local {
    ty: ValType,
    last: usize,
    slot: Option<u32>,
}

fn access<'a, 'b>(
    ins: &'a mut Ins,
    params: u32,
    locals: &'b mut [Local],
) -> Emit<Option<(&'a mut u32, &'b mut Local)>> {
    let (Ins::LocalSet(n) | Ins::LocalTee(n) | Ins::LocalGet(n)) = ins else {
        return Ok(None);
    };
    let Some(index) = n.checked_sub(params) else {
        return Ok(None);
    };
    let index = usize::try_from(index).or(Err("Wasm local index exceeds host limits"))?;
    let local = locals
        .get_mut(index)
        .ok_or_else(|| format!("undeclared Wasm local {n}"))?;
    Ok(Some((n, local)))
}

// A read before the first write needs the Wasm zero initializer. It and values
// crossing a possible branch destination keep a dedicated slot for the whole call.
fn last_uses(params: u32, locals: &mut [Local], code: &mut [Ins]) -> Emit {
    let mut start = 1;
    for (pc, ins) in (1..).zip(code) {
        if matches!(ins, Ins::Loop(_) | Ins::End | Ins::Else) {
            start = pc;
        }
        let read = matches!(ins, Ins::LocalGet(_));
        if let Some((_, local)) = access(ins, params, locals)? {
            local.last = match local.last {
                0 if !read => pc,
                prev if prev >= start && prev != usize::MAX => pc,
                _ => usize::MAX,
            };
        }
    }
    Ok(())
}

impl Local {
    fn assign(&mut self, params: u32, types: &mut Vec<ValType>, free: &mut Vec<u32>) -> Emit<u32> {
        if let Some(slot) = self.slot {
            return Ok(slot);
        }
        let slot = if self.last != usize::MAX
            && let Some(slot) = free.pop()
        {
            slot
        } else {
            let index = u32::try_from(types.len()).or(Err("too many Wasm locals"))?;
            types.push(self.ty);
            params.checked_add(index).ok_or("too many Wasm locals")?
        };
        self.slot = Some(slot);
        Ok(slot)
    }
}

pub(crate) fn compact(params: usize, types: &mut Vec<ValType>, code: &mut [Ins]) -> Emit {
    let params = u32::try_from(params).or(Err("too many Wasm parameters"))?;
    let mut locals: Vec<_> = types
        .drain(..)
        .map(|ty| Local {
            ty,
            last: 0,
            slot: None,
        })
        .collect();
    last_uses(params, &mut locals, code)?;
    let mut free: HashMap<ValType, Vec<u32>> = HashMap::new();
    for (pc, ins) in (1..).zip(code) {
        if let Some((n, local)) = access(ins, params, &mut locals)? {
            let available = free.entry(local.ty).or_default();
            *n = local.assign(params, types, available)?;
            if pc == local.last {
                available.push(*n);
            }
        }
    }
    Ok(())
}

/// [WASM-TARGET-DIRECT-EMIT] A Flutter build creates thousands of short-lived
/// SSA values. A read before a write and a loop-carried value need private slots.
#[test]
fn worker_frames_recycle_temporaries_but_keep_loop_state_and_zeroes() -> Result<(), String> {
    use wasm_encoder::{BlockType, Instruction::*, ValType::I32};
    let mut types = vec![I32; 3002];
    let mut code = vec![LocalGet(0), LocalSet(1), Loop(BlockType::Empty)];
    for n in 2..=3001 {
        code.extend([I32Const(42), LocalSet(n), LocalGet(n), Drop]);
    }
    code.extend([LocalGet(3002), Drop, LocalGet(1), BrIf(0), End, End]);
    compact(1, &mut types, &mut code)?;
    assert_eq!(types, [I32; 3]);
    assert!(matches!(
        code.as_slice(),
        [
            LocalGet(0),
            LocalSet(1),
            Loop(_),
            ..,
            LocalSet(2),
            LocalGet(2),
            Drop,
            LocalGet(3),
            Drop,
            LocalGet(1),
            BrIf(0),
            End,
            End
        ]
    ));
    assert!(compact(0, &mut types, &mut [LocalSet(3)]).is_err());
    Ok(())
}

#[test]
fn rejects_overflowing_parameter_count_before_remapping() {
    if let Some(count) = usize::try_from(u32::MAX)
        .ok()
        .and_then(|n| n.checked_add(1))
    {
        assert_eq!(
            compact(count, &mut vec![], &mut []),
            Err("too many Wasm parameters".to_owned())
        );
    }
}
