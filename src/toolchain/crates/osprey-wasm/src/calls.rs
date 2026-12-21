//! Calls: direct, through a function pointer, variadic, and the intrinsics
//! the compiler's IR names, which are written inline.

use crate::body::{mem, Body, Emit, Ins};
use crate::ir::{Call, Ty, Typed, Val};
use wasm_encoder::ValType;

impl Body<'_, '_> {
    pub(crate) fn call(&mut self, dst: Option<&str>, call: &Call) -> Emit {
        if let Val::Global(name) = &call.callee
            && let Some(intrinsic) = name.strip_prefix("llvm.")
        {
            return self.intrinsic(intrinsic, dst, call);
        }
        let fixed = self.fixed_count(call);
        self.arguments(call, fixed)?;
        match &call.callee {
            Val::Global(name) => {
                let index = self.cx.function(name)?.index;
                self.ins(Ins::Call(index));
            }
            callee => {
                self.address(callee)?;
                let type_index = self.signature(call, fixed)?;
                self.ins(Ins::CallIndirect {
                    type_index,
                    table_index: 0,
                });
            }
        }
        self.result(dst, &call.ret)
    }

    /// Push the fixed arguments, then the address of the variadic ones.
    fn arguments(&mut self, call: &Call, fixed: Option<usize>) -> Emit {
        let count = fixed.unwrap_or(call.args.len());
        if fixed.is_some() {
            self.spill(call.args.get(count..).unwrap_or(&[]))?;
        }
        for arg in call.args.iter().take(count) {
            self.push(&arg.val, &arg.ty)?;
        }
        if fixed.is_some() {
            self.frame_address(self.varargs_at);
        }
        Ok(())
    }

    /// Store variadic arguments as the C ABI lays them out: each promoted to
    /// at least four bytes and aligned to its own size.
    fn spill(&mut self, extra: &[Typed]) -> Emit {
        let mut offset = 0;
        for arg in extra {
            let wasm = self.val_type(&arg.ty)?;
            let size = if matches!(wasm, ValType::I32) { 4 } else { 8 };
            offset = u32::div_ceil(offset, size) * size;
            self.frame_address(self.varargs_at + offset);
            self.push(&arg.val, &arg.ty)?;
            if wasm == ValType::F32 {
                self.ins(Ins::F64PromoteF32);
            }
            self.ins(match wasm {
                ValType::I32 => Ins::I32Store(mem(0)),
                ValType::I64 => Ins::I64Store(mem(0)),
                _ => Ins::F64Store(mem(0)),
            });
            offset += size;
        }
        Ok(())
    }

    fn signature(&mut self, call: &Call, fixed: Option<usize>) -> Emit<u32> {
        let count = fixed.unwrap_or(call.args.len());
        let mut params = Vec::new();
        for arg in call.args.iter().take(count) {
            params.push(self.val_type(&arg.ty)?);
        }
        if fixed.is_some() {
            params.push(ValType::I32);
        }
        let results = match self.cx.layout.resolve(&call.ret) {
            Ty::Void => Vec::new(),
            ret => vec![self.val_type(ret)?],
        };
        Ok(self.cx.types.index(params, results))
    }

    fn result(&mut self, dst: Option<&str>, ret: &Ty) -> Emit {
        match (dst, self.cx.layout.resolve(ret)) {
            (_, Ty::Void) => Ok(()),
            (Some(dst), _) => self.set(dst),
            (None, _) => {
                self.ins(Ins::Drop);
                Ok(())
            }
        }
    }

    fn intrinsic(&mut self, name: &str, dst: Option<&str>, call: &Call) -> Emit {
        let base = name.split('.').next().unwrap_or(name);
        match base {
            "sadd" | "ssub" | "smul" | "uadd" | "usub" | "umul" => self.checked(name, dst, call),
            "smin" | "smax" | "umin" | "umax" => self.min_max(base, dst, call),
            "memcpy" | "memmove" | "memset" => self.memory(base, call),
            "trap" => {
                self.ins(Ins::Unreachable);
                Ok(())
            }
            "lifetime" | "dbg" | "assume" | "donothing" => Ok(()),
            "expect" => {
                let first = call.args.first().ok_or("llvm.expect needs a value")?;
                self.push(&first.val, &first.ty)?;
                self.result(dst, &call.ret)
            }
            _ => self.math(base, name, dst, call),
        }
    }

    /// `llvm.memcpy`, `llvm.memmove` and `llvm.memset` are the bulk-memory
    /// instructions [WASM-TARGET-DIRECT-FEATURES].
    fn memory(&mut self, base: &str, call: &Call) -> Emit {
        for arg in call.args.iter().take(3) {
            self.push(&arg.val, &arg.ty)?;
            if self.val_type(&arg.ty)? == ValType::I64 {
                self.ins(Ins::I32WrapI64);
            }
        }
        self.ins(if base == "memset" {
            Ins::MemoryFill(0)
        } else {
            Ins::MemoryCopy {
                src_mem: 0,
                dst_mem: 0,
            }
        });
        Ok(())
    }

    /// `llvm.{s,u}{min,max}`: both operands, then a `select` on their comparison.
    fn min_max(&mut self, base: &str, dst: Option<&str>, call: &Call) -> Emit {
        let [left, right] = call.args.as_slice() else {
            return Err(format!("llvm.{base} takes two values"));
        };
        let pred = match base {
            "smin" => "slt",
            "smax" => "sgt",
            "umin" => "ult",
            _ => "ugt",
        };
        self.push(&left.val, &left.ty)?;
        self.push(&right.val, &right.ty)?;
        self.int_compare(pred, &left.ty, &left.val, &right.val)?;
        self.ins(Ins::Select);
        self.result(dst, &call.ret)
    }

    /// A float intrinsic: a wasm instruction where one exists, else libm.
    fn math(&mut self, base: &str, name: &str, dst: Option<&str>, call: &Call) -> Emit {
        let wide = !name.ends_with("f32");
        for arg in &call.args {
            self.push(&arg.val, &arg.ty)?;
        }
        let instruction = match (base, wide) {
            ("sqrt", true) => Ins::F64Sqrt,
            ("fabs", true) => Ins::F64Abs,
            ("floor", true) => Ins::F64Floor,
            ("ceil", true) => Ins::F64Ceil,
            ("trunc", true) => Ins::F64Trunc,
            ("rint" | "nearbyint" | "roundeven", true) => Ins::F64Nearest,
            ("copysign", true) => Ins::F64Copysign,
            // wasm's min and max propagate NaN and order -0 below +0, as `llvm.minimum` does.
            ("minnum" | "minimum", true) => Ins::F64Min,
            ("maxnum" | "maximum", true) => Ins::F64Max,
            ("sqrt", false) => Ins::F32Sqrt,
            ("fabs", false) => Ins::F32Abs,
            ("floor", false) => Ins::F32Floor,
            ("ceil", false) => Ins::F32Ceil,
            ("trunc", false) => Ins::F32Trunc,
            ("rint" | "nearbyint" | "roundeven", false) => Ins::F32Nearest,
            ("copysign", false) => Ins::F32Copysign,
            ("minnum" | "minimum", false) => Ins::F32Min,
            ("maxnum" | "maximum", false) => Ins::F32Max,
            (
                "pow" | "exp" | "exp2" | "log" | "log2" | "log10" | "sin" | "cos" | "tan" | "round",
                _,
            ) => {
                let libm = if wide {
                    base.to_string()
                } else {
                    format!("{base}f")
                };
                Ins::Call(self.cx.function(&libm)?.index)
            }
            _ => return Err(format!("the intrinsic `llvm.{name}` has no wasm form yet")),
        };
        self.ins(instruction);
        self.result(dst, &call.ret)
    }
}
