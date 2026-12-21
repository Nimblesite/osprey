//! One wasm function per IR function [WASM-TARGET-DIRECT-EMIT].
//!
//! Every SSA value is a wasm local. A slot that is only loaded and stored
//! whole is a local too; the other `alloca` slots and the variadic argument
//! areas live in one frame on the runtime's shadow stack.

use crate::context::{Address, Context};
use crate::flow::Flow;
use crate::ir::{Function, GepExpr, Instr, Ty, Typed, Val};
use crate::shape::Scope;
use std::collections::HashMap;
use wasm_encoder::{Instruction, MemArg, ValType};

pub(crate) type Emit<T = ()> = Result<T, String>;
pub(crate) type Ins = Instruction<'static>;

pub(crate) struct Body<'a, 'c> {
    pub(crate) cx: &'a mut Context<'c>,
    pub(crate) function: &'a Function,
    locals: HashMap<String, (u32, ValType)>,
    /// Types of the locals after the parameters.
    extra: Vec<ValType>,
    pub(crate) code: Vec<Ins>,
    pub(crate) blocks: HashMap<&'a str, usize>,
    allocas: HashMap<&'a str, u32>,
    /// Slots that are locals, by the name of their `alloca`.
    slots: HashMap<&'a str, u32>,
    pub(crate) flow: Option<Flow>,
    /// The enclosing `block`, `loop` and `if` constructs, innermost last.
    pub(crate) scope: Vec<Scope>,
    /// Frame offset of the variadic argument area.
    pub(crate) varargs_at: u32,
    frame: u32,
    fp: u32,
}

pub(crate) fn mem(offset: u64) -> MemArg {
    MemArg {
        offset,
        align: 0,
        memory_index: 0,
    }
}

fn round_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align.max(1)) * align.max(1)
}

impl<'a, 'c> Body<'a, 'c> {
    pub(crate) fn new(cx: &'a mut Context<'c>, function: &'a Function) -> Emit<Self> {
        let mut body = Self {
            cx,
            function,
            locals: HashMap::new(),
            extra: Vec::new(),
            code: Vec::new(),
            blocks: HashMap::new(),
            allocas: HashMap::new(),
            slots: HashMap::new(),
            flow: None,
            scope: Vec::new(),
            varargs_at: 0,
            frame: 0,
            fp: 0,
        };
        body.declare_parameters()?;
        body.fp = body.fresh(ValType::I32);
        body.declare_values()?;
        Ok(body)
    }

    fn declare_parameters(&mut self) -> Emit {
        for (index, (ty, name)) in self.function.params.iter().enumerate() {
            let val = self.val_type(ty)?;
            let index = u32::try_from(index).map_err(|e| e.to_string())?;
            let _ = self.locals.insert(name.clone(), (index, val));
        }
        Ok(())
    }

    pub(crate) fn val_type(&self, ty: &Ty) -> Emit<ValType> {
        self.cx.layout.val_type(ty).ok_or_else(|| {
            format!(
                "`{}`: a value of type {ty:?} has no wasm form",
                self.function.name
            )
        })
    }

    pub(crate) fn fresh(&mut self, ty: ValType) -> u32 {
        let params = u32::try_from(self.function.params.len()).unwrap_or(u32::MAX);
        self.extra.push(ty);
        params + u32::try_from(self.extra.len() - 1).unwrap_or(u32::MAX)
    }

    pub(crate) fn define(&mut self, name: &str, ty: ValType) -> u32 {
        if let Some((index, _)) = self.locals.get(name) {
            return *index;
        }
        let index = self.fresh(ty);
        let _ = self.locals.insert(name.to_string(), (index, ty));
        index
    }

    /// Give every SSA value a local and every `alloca` a frame offset.
    fn declare_values(&mut self) -> Emit {
        let mut varargs = 0;
        for (number, block) in self.function.blocks.iter().enumerate() {
            let _ = self.blocks.insert(block.label.as_str(), number);
            for instr in &block.instrs {
                self.declare(instr)?;
                varargs = varargs.max(self.varargs_size(instr)?);
            }
        }
        self.varargs_at = round_up(self.frame, 8);
        self.frame = round_up(self.varargs_at + varargs, 16);
        Ok(())
    }

    fn varargs_size(&self, instr: &Instr) -> Result<u32, String> {
        let Instr::Call { call, .. } = instr else {
            return Ok(0);
        };
        let fixed = self.fixed_count(call).unwrap_or(call.args.len());
        // Every variadic argument is promoted to at most eight bytes.
        u32::try_from(call.args.len().saturating_sub(fixed) * 8).map_err(|e| {
            format!(
                "{} variadic arguments overflow the frame: {e}",
                call.args.len()
            )
        })
    }

    /// The number of fixed parameters when the callee is variadic.
    pub(crate) fn fixed_count(&self, call: &crate::ir::Call) -> Option<usize> {
        call.fixed.or_else(|| match &call.callee {
            Val::Global(name) => self
                .cx
                .functions
                .get(name)
                .filter(|sym| sym.variadic)
                .map(|sym| sym.fixed.min(call.args.len())),
            _ => None,
        })
    }

    fn declare(&mut self, instr: &'a Instr) -> Emit {
        let (dst, ty) = match instr {
            Instr::Alloca {
                dst,
                ty,
                local: true,
            } => {
                let val = self.val_type(ty)?;
                let slot = self.fresh(val);
                let _ = self.slots.insert(dst.as_str(), slot);
                return Ok(());
            }
            Instr::Alloca { dst, ty, .. } => {
                let align = u32::try_from(self.cx.layout.align(ty)).map_err(|e| e.to_string())?;
                let size = u32::try_from(self.cx.layout.size(ty)).map_err(|e| e.to_string())?;
                self.frame = round_up(self.frame, align);
                let _ = self.allocas.insert(dst.as_str(), self.frame);
                self.frame += size.max(1);
                (dst, Ty::Ptr)
            }
            Instr::Load { dst, ty, .. }
            | Instr::Binary { dst, ty, .. }
            | Instr::Select { dst, ty, .. }
            | Instr::Phi { dst, ty, .. } => (dst, ty.clone()),
            Instr::Gep { dst, .. } => (dst, Ty::Ptr),
            Instr::Cast { dst, to, .. } => (dst, to.clone()),
            Instr::Compare { dst, .. } => (dst, Ty::Int(1)),
            Instr::Negate { dst, value } => (dst, value.ty.clone()),
            Instr::Call {
                dst: Some(dst),
                call,
            } => return self.declare_result(dst, &call.ret),
            Instr::Extract {
                dst,
                aggregate: Val::Local(source),
                index,
            } => {
                let field = field_name(source, usize::try_from(*index).map_err(|e| e.to_string())?);
                let (_, val) = self.local(&field)?;
                let _ = self.define(dst, val);
                return Ok(());
            }
            _ => return Ok(()),
        };
        let val = self.val_type(&ty)?;
        let _ = self.define(dst, val);
        Ok(())
    }

    /// A call result: one local, or one per field of a returned pair.
    fn declare_result(&mut self, dst: &str, ret: &Ty) -> Emit {
        match self.cx.layout.resolve(ret).clone() {
            Ty::Void => Ok(()),
            Ty::Struct(fields) => {
                for (index, field) in fields.iter().enumerate() {
                    let val = self.val_type(field)?;
                    let _ = self.define(&field_name(dst, index), val);
                }
                Ok(())
            }
            other => {
                let val = self.val_type(&other)?;
                let _ = self.define(dst, val);
                Ok(())
            }
        }
    }

    pub(crate) fn ins(&mut self, instruction: Ins) {
        self.code.push(instruction);
    }

    pub(crate) fn local(&self, name: &str) -> Emit<(u32, ValType)> {
        self.locals.get(name).copied().ok_or_else(|| {
            format!(
                "`{}` uses the undefined value `%{name}`",
                self.function.name
            )
        })
    }

    pub(crate) fn set(&mut self, name: &str) -> Emit {
        let (index, _) = self.local(name)?;
        self.ins(Ins::LocalSet(index));
        Ok(())
    }

    /// Push the frame address `offset`.
    pub(crate) fn frame_address(&mut self, offset: u32) {
        self.ins(Ins::LocalGet(self.fp));
        self.ins(Ins::I32Const(offset.cast_signed()));
        self.ins(Ins::I32Add);
    }

    /// Push a first-class value of type `ty`.
    pub(crate) fn push(&mut self, val: &Val, ty: &Ty) -> Emit {
        let wasm = self.val_type(ty)?;
        match val {
            Val::Local(name) => {
                let (index, _) = self.local(name)?;
                self.ins(Ins::LocalGet(index));
            }
            Val::Int(number) => self.ins(integer(*number, self.cx.layout.resolve(ty), wasm)),
            Val::Float(number) => self.ins(float(*number, wasm)),
            Val::Zero => self.ins(zero(wasm)),
            Val::Global(_) | Val::Gep(_) | Val::Cast(_) => {
                self.address(val)?;
                if wasm == ValType::I64 {
                    self.ins(Ins::I64ExtendI32U);
                }
            }
            Val::Agg(_) | Val::Bytes(_) => {
                return Err(format!(
                    "`{}`: an aggregate constant is not a value",
                    self.function.name
                ))
            }
        }
        Ok(())
    }

    /// Push an address as an `i32`.
    pub(crate) fn address(&mut self, val: &Val) -> Emit {
        match val {
            Val::Local(name) => {
                let (index, _) = self.local(name)?;
                self.ins(Ins::LocalGet(index));
            }
            Val::Global(name) => self.global(name)?,
            Val::Cast(inner) => self.address(inner)?,
            Val::Gep(expr) => self.gep(expr)?,
            Val::Zero => self.ins(Ins::I32Const(0)),
            Val::Int(number) => self
                .ins(Ins::I32Const(i32::try_from(*number).map_err(|e| {
                    format!("address {number} does not fit wasm32: {e}")
                })?)),
            other => return Err(format!("`{other:?}` is not an address")),
        }
        Ok(())
    }

    fn global(&mut self, name: &str) -> Emit {
        match self.cx.data.get(name).copied() {
            Some(Address::Program(offset)) => {
                self.ins(Ins::GlobalGet(self.cx.data_base));
                self.ins(Ins::I32Const(offset.cast_signed()));
                self.ins(Ins::I32Add);
            }
            Some(Address::Runtime(address)) => self.ins(Ins::I32Const(address.cast_signed())),
            None => {
                let function = self.cx.function(name)?.index;
                let slot = self.cx.slots.slot(name, function);
                self.ins(Ins::I32Const(slot.cast_signed()));
            }
        }
        Ok(())
    }

    /// Push the address a `getelementptr` computes.
    pub(crate) fn gep(&mut self, expr: &GepExpr) -> Emit {
        self.address(&expr.ptr)?;
        let mut ty = expr.base.clone();
        let mut constant: i64 = 0;
        for (position, index) in expr.indices.iter().enumerate() {
            let resolved = self.cx.layout.resolve(&ty).clone();
            let scale = match (&resolved, position) {
                (_, 0) => self.cx.layout.size(&ty),
                (Ty::Struct(fields), _) => {
                    let field = constant_index(index)?;
                    let offset = self.cx.layout.field_offset(fields, field);
                    constant += i64::try_from(offset).map_err(|e| e.to_string())?;
                    ty = fields
                        .get(field)
                        .cloned()
                        .ok_or("a field index is out of range")?;
                    continue;
                }
                (Ty::Array(_, element), _) => {
                    ty = (**element).clone();
                    self.cx.layout.size(&ty)
                }
                (other, _) => return Err(format!("cannot index into {other:?}")),
            };
            let scale = i64::try_from(scale).map_err(|e| e.to_string())?;
            match index.val {
                Val::Int(number) => {
                    let index = i64::try_from(number)
                        .map_err(|e| format!("element index {number} does not fit wasm32: {e}"))?;
                    constant = index
                        .checked_mul(scale)
                        .and_then(|offset| constant.checked_add(offset))
                        .ok_or_else(|| format!("element offset {index} x {scale} overflows"))?;
                }
                _ => self.scaled(index, scale)?,
            }
        }
        if constant != 0 {
            self.ins(Ins::I32Const(
                i32::try_from(constant).map_err(|e| e.to_string())?,
            ));
            self.ins(Ins::I32Add);
        }
        Ok(())
    }

    /// Add `index * scale` to the address on the stack.
    fn scaled(&mut self, index: &Typed, scale: i64) -> Emit {
        self.push(&index.val, &index.ty)?;
        if self.val_type(&index.ty)? == ValType::I64 {
            self.ins(Ins::I32WrapI64);
        }
        self.ins(Ins::I32Const(
            i32::try_from(scale).map_err(|e| e.to_string())?,
        ));
        self.ins(Ins::I32Mul);
        self.ins(Ins::I32Add);
        Ok(())
    }

    /// The whole function: locals and code.
    pub(crate) fn finish(mut self) -> Emit<wasm_encoder::Function> {
        self.prologue();
        self.flow = Some(Flow::new(self.function)?);
        self.tree(0)
            .map_err(|e| format!("in `{}`: {e}", self.function.name))?;
        self.ins(Ins::Unreachable);
        self.ins(Ins::End);
        crate::locals::compact(self.function.params.len(), &mut self.extra, &mut self.code)?;
        let mut function = wasm_encoder::Function::new_with_locals_types(self.extra);
        for instruction in &self.code {
            let _ = function.instruction(instruction);
        }
        Ok(function)
    }

    fn prologue(&mut self) {
        if self.frame == 0 {
            return;
        }
        self.ins(Ins::GlobalGet(self.cx.stack_pointer));
        self.ins(Ins::I32Const(self.frame.cast_signed()));
        self.ins(Ins::I32Sub);
        self.ins(Ins::LocalTee(self.fp));
        self.ins(Ins::GlobalSet(self.cx.stack_pointer));
    }

    /// Give the frame back before the function returns.
    pub(crate) fn epilogue(&mut self) {
        if self.frame == 0 {
            return;
        }
        self.ins(Ins::LocalGet(self.fp));
        self.ins(Ins::I32Const(self.frame.cast_signed()));
        self.ins(Ins::I32Add);
        self.ins(Ins::GlobalSet(self.cx.stack_pointer));
    }

    /// A slot the optimizer turned into a local, when `ptr` names one.
    fn slot(&self, ptr: &Val) -> Option<u32> {
        let Val::Local(name) = ptr else { return None };
        self.slots.get(name.as_str()).copied()
    }

    pub(crate) fn instruction(&mut self, instr: &'a Instr) -> Emit {
        match instr {
            Instr::Alloca { local: true, .. } | Instr::Phi { .. } => Ok(()),
            Instr::Alloca { dst, .. } => {
                let offset = *self
                    .allocas
                    .get(dst.as_str())
                    .ok_or_else(|| format!("the stack slot `%{dst}` has no frame offset"))?;
                self.frame_address(offset);
                self.set(dst)
            }
            Instr::Load { dst, ty, ptr } => {
                if let Some(slot) = self.slot(ptr) {
                    self.ins(Ins::LocalGet(slot));
                } else {
                    self.address(ptr)?;
                    let load = self.load(ty)?;
                    self.ins(load);
                }
                self.set(dst)
            }
            Instr::Store { value, ptr } => self.store_value(value, ptr),
            Instr::Gep { dst, expr } => {
                self.gep(expr)?;
                self.set(dst)
            }
            Instr::Extract {
                dst,
                aggregate,
                index,
            } => self.extract(dst, aggregate, *index),
            Instr::Unreachable => {
                self.ins(Ins::Unreachable);
                Ok(())
            }
            Instr::Call { dst, call } => self.call(dst.as_deref(), call),
            other => self.compute(other),
        }
    }

    fn store_value(&mut self, value: &Typed, ptr: &Val) -> Emit {
        if let Some(slot) = self.slot(ptr) {
            self.push(&value.val, &value.ty)?;
            self.ins(Ins::LocalSet(slot));
            return Ok(());
        }
        self.address(ptr)?;
        self.push(&value.val, &value.ty)?;
        let store = self.store(&value.ty)?;
        self.ins(store);
        Ok(())
    }

    /// `extractvalue` reads the local a pair-returning call defined, and
    /// renames it: the field is bound under the new name.
    fn extract(&mut self, dst: &str, aggregate: &Val, index: u32) -> Emit {
        let Val::Local(source) = aggregate else {
            return Err("extractvalue reads only a call's result".to_string());
        };
        let field = field_name(source, usize::try_from(index).map_err(|e| e.to_string())?);
        let (from, _) = self.local(&field)?;
        self.ins(Ins::LocalGet(from));
        self.set(dst)
    }

    pub(crate) fn load(&self, ty: &Ty) -> Emit<Ins> {
        self.mem_op(ty, true)
    }

    pub(crate) fn store(&self, ty: &Ty) -> Emit<Ins> {
        self.mem_op(ty, false)
    }

    fn mem_op(&self, ty: &Ty, is_load: bool) -> Emit<Ins> {
        let (load, store) = match self.cx.layout.resolve(ty) {
            Ty::Int(bits) if *bits <= 8 => (Ins::I32Load8U(mem(0)), Ins::I32Store8(mem(0))),
            Ty::Int(16) | Ty::Half => (Ins::I32Load16U(mem(0)), Ins::I32Store16(mem(0))),
            Ty::Int(32) | Ty::Ptr => (Ins::I32Load(mem(0)), Ins::I32Store(mem(0))),
            Ty::Int(64) => (Ins::I64Load(mem(0)), Ins::I64Store(mem(0))),
            Ty::F32 => (Ins::F32Load(mem(0)), Ins::F32Store(mem(0))),
            Ty::F64 => (Ins::F64Load(mem(0)), Ins::F64Store(mem(0))),
            other => {
                let verb = if is_load { "load" } else { "store" };
                return Err(format!("cannot {verb} a {other:?}"));
            }
        };
        Ok(if is_load { load } else { store })
    }
}

/// The local that holds field `index` of the pair `%name`.
pub(crate) fn field_name(name: &str, index: usize) -> String {
    format!("{name}#{index}")
}

fn constant_index(index: &Typed) -> Emit<usize> {
    match index.val {
        Val::Int(number) => usize::try_from(number).map_err(|e| e.to_string()),
        _ => Err("a struct field index must be a constant".to_string()),
    }
}

/// An integer constant, kept zero-extended to its width.
fn integer(number: i128, ty: &Ty, wasm: ValType) -> Ins {
    let bytes = number.to_le_bytes();
    let low64 = i64::from_le_bytes(bytes_of(&bytes));
    let low32 = i32::from_le_bytes(bytes_of(&bytes));
    match (wasm, ty) {
        (ValType::I64, _) => Ins::I64Const(low64),
        // A whole-number constant used as a float is exact in every program the compiler prints.
        (ValType::F64 | ValType::F32, _) => float(f64::from(low32), wasm),
        (_, Ty::Int(bits)) if *bits < 32 => Ins::I32Const(low32 & ((1_i32 << bits) - 1)),
        _ => Ins::I32Const(low32),
    }
}

/// The low `N` bytes of a little-endian value.
pub(crate) fn bytes_of<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    for (slot, byte) in out.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    out
}

/// An `f64` the compiler printed for an `f32` constant, narrowed exactly as
/// LLVM narrows it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "float narrowing is the intended rounding"
)]
pub(crate) fn narrow(number: f64) -> f32 {
    number as f32
}

fn float(number: f64, wasm: ValType) -> Ins {
    if wasm == ValType::F32 {
        Ins::F32Const(narrow(number).into())
    } else {
        Ins::F64Const(number.into())
    }
}

pub(crate) fn zero(wasm: ValType) -> Ins {
    match wasm {
        ValType::I64 => Ins::I64Const(0),
        ValType::F32 => Ins::F32Const(0.0_f32.into()),
        ValType::F64 => Ins::F64Const(0.0_f64.into()),
        _ => Ins::I32Const(0),
    }
}
