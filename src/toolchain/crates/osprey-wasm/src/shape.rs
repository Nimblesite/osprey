//! Structured control flow for one function [WASM-TARGET-DIRECT-FLOW]: a
//! merge block follows the `block` that encloses its dominator, a loop header
//! opens a `loop`, and every other block is written where it is branched to.

use crate::body::{Body, Emit, Ins};
use crate::ir::{Instr, Ty, Typed, Val};
use wasm_encoder::{BlockType, ValType};

/// One enclosing construct and the block a `br` to it reaches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Loop(usize),
    Before(usize),
    If,
}

impl Body<'_, '_> {
    fn flow(&self) -> Emit<&crate::flow::Flow> {
        self.flow
            .as_ref()
            .ok_or_else(|| "the control flow was not analysed".to_string())
    }

    /// Write `block` and everything it dominates.
    pub(crate) fn tree(&mut self, block: usize) -> Emit {
        let merges = self.flow()?.merges(block).to_vec();
        let looped = self.flow()?.is_loop(block);
        if looped {
            self.open(Ins::Loop(BlockType::Empty), Scope::Loop(block));
        }
        for merge in &merges {
            self.open(Ins::Block(BlockType::Empty), Scope::Before(*merge));
        }
        self.node(block)?;
        for merge in merges.iter().rev() {
            self.close();
            self.tree(*merge)?;
        }
        if looped {
            self.close();
        }
        Ok(())
    }

    fn open(&mut self, instruction: Ins, scope: Scope) {
        self.ins(instruction);
        self.scope.push(scope);
    }

    fn close(&mut self) {
        self.ins(Ins::End);
        let _ = self.scope.pop();
    }

    /// The block's own instructions, then its terminator.
    fn node(&mut self, block: usize) -> Emit {
        let function = self.function;
        let instrs = &function.blocks.get(block).ok_or("no such block")?.instrs;
        for instr in instrs {
            match instr {
                Instr::Ret(value) => self.ret(value.as_ref())?,
                Instr::Jump(to) => self.branch(block, to)?,
                Instr::Branch {
                    cond,
                    then,
                    otherwise,
                } => self.fork(block, cond, then, otherwise)?,
                Instr::Switch {
                    value,
                    default,
                    cases,
                } => self.switch(block, value, default, cases)?,
                other => self.instruction(other)?,
            }
        }
        Ok(())
    }

    fn ret(&mut self, value: Option<&Typed>) -> Emit {
        if let Some(value) = value {
            self.push(&value.val, &value.ty)?;
        }
        self.epilogue();
        self.ins(Ins::Return);
        Ok(())
    }

    fn target(&self, label: &str) -> Emit<usize> {
        self.blocks
            .get(label)
            .copied()
            .ok_or_else(|| format!("no block `{label}`"))
    }

    /// The `br` depth of `to` when the edge is a jump, `None` when `to` is
    /// written in place.
    fn jump(&self, from: usize, to: usize) -> Emit<Option<u32>> {
        let flow = self.flow()?;
        if !flow.is_back(from, to) && !flow.is_merge(to) {
            return Ok(None);
        }
        let depth = self
            .scope
            .iter()
            .rev()
            .position(|scope| matches!(scope, Scope::Loop(at) | Scope::Before(at) if *at == to))
            .ok_or_else(|| format!("block {to} is not in scope from block {from}"))?;
        Ok(Some(u32::try_from(depth).map_err(|e| e.to_string())?))
    }

    /// Take the edge `from` → `label`: assign the phi values, then jump to
    /// the block or write it here.
    fn branch(&mut self, from: usize, label: &str) -> Emit {
        let to = self.target(label)?;
        self.moves(from, to)?;
        match self.jump(from, to)? {
            Some(depth) => self.ins(Ins::Br(depth)),
            None => self.tree(to)?,
        }
        Ok(())
    }

    fn has_phi(&self, block: usize) -> bool {
        let first = self
            .function
            .blocks
            .get(block)
            .and_then(|block| block.instrs.first());
        matches!(first, Some(Instr::Phi { .. }))
    }

    fn fork(&mut self, from: usize, cond: &Val, then: &str, otherwise: &str) -> Emit {
        self.push(cond, &Ty::Int(1))?;
        let to = self.target(then)?;
        if let (Some(depth), false) = (self.jump(from, to)?, self.has_phi(to)) {
            self.ins(Ins::BrIf(depth));
            return self.branch(from, otherwise);
        }
        self.open(Ins::If(BlockType::Empty), Scope::If);
        self.branch(from, then)?;
        self.ins(Ins::Else);
        self.branch(from, otherwise)?;
        self.close();
        Ok(())
    }

    fn switch(
        &mut self,
        from: usize,
        value: &Typed,
        default: &str,
        cases: &[(i128, String)],
    ) -> Emit {
        let wide = self.val_type(&value.ty)? == ValType::I64;
        for (case, to) in cases {
            self.push(&value.val, &value.ty)?;
            self.push(&Val::Int(*case), &value.ty)?;
            self.ins(if wide { Ins::I64Eq } else { Ins::I32Eq });
            self.open(Ins::If(BlockType::Empty), Scope::If);
            self.branch(from, to)?;
            self.close();
        }
        self.branch(from, default)
    }

    /// Assign the phi values of `to` for the edge from `from`, all read
    /// before any is written.
    fn moves(&mut self, from: usize, to: usize) -> Emit {
        let function = self.function;
        let label = &function.blocks.get(from).ok_or("no such block")?.label;
        let mut assigned = Vec::new();
        for instr in &function.blocks.get(to).ok_or("no such block")?.instrs {
            let Instr::Phi { dst, ty, incoming } = instr else {
                break;
            };
            let (value, _) = incoming
                .iter()
                .find(|(_, source)| source == label)
                .ok_or_else(|| format!("phi `%{dst}` has no value from `{label}`"))?;
            if *value != Val::Local(dst.clone()) {
                self.push(value, ty)?;
                assigned.push(dst.as_str());
            }
        }
        assigned.into_iter().rev().try_for_each(|dst| self.set(dst))
    }
}
