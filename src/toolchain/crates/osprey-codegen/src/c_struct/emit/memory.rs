//! [FFI-CHECKED-MEMORY] Only the runtime touches the C address. We pack or
//! unbox a private slot using the same C layout as a by-value extern call.
use super::{
    pack_record_into_slot, rebox_one_field, CFieldLayout, Codegen, CodegenError, LType, Result,
    Value,
};
use osprey_types::numeric::ffi::memory::{declaration, Access};

pub(super) fn emit(cg: &mut Codegen, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let Some((params, ret)) = cg.prog.functions.get(name) else {
        return Ok(None);
    };
    let Some((access, kind)) = declaration(name, params, ret, &|n| cg.prog.ffi_descriptor(n))
        .map_err(CodegenError::invalid)?
    else {
        return Ok(None);
    };
    let (field, size, _, ty) =
        super::super::lower_field(&cg.prog, &kind, cg.c_abi.pointer_bytes())?;
    let slot = cg.hoist_slot(&ty);
    cg.emit(format!("store {ty} zeroinitializer, {ty}* {slot}"));
    let raw = cg.emit_reg(format!("bitcast {ty}* {slot} to i8*"));
    let stride = size.to_string();
    let buffer = Buffer {
        field,
        slot,
        raw,
        stride,
    };
    buffer.transfer(cg, access, args).map(Some)
}

struct Buffer {
    field: CFieldLayout,
    slot: String,
    raw: String,
    stride: String,
}

impl Buffer {
    fn store(&self, cg: &mut Codegen, value: &Value) -> Result<()> {
        let dst = &self.slot;
        match &self.field {
            CFieldLayout::Record(layout) => pack_record_into_slot(cg, layout, &value.operand, dst)?,
            CFieldLayout::Bool => {
                let byte = cg.emit_reg(format!("zext i1 {} to i8", value.operand));
                cg.emit(format!("store i8 {byte}, i8* {dst}"));
            }
            _ => cg.emit(format!(
                "store {}, {}* {dst}",
                value.typed(),
                value.llvm_ty()
            )),
        }
        Ok(())
    }

    fn transfer(&self, cg: &mut Codegen, access: Access, args: &[Value]) -> Result<Value> {
        let (size, data) = (self.stride.as_str(), self.raw.as_str());
        match (access, args) {
            (Access::New, [count, value]) => {
                self.store(cg, value)?;
                let ptr = cg.call(
                    "i8*",
                    "osp_ffi_allocate",
                    "i64, i64, i8*",
                    &[&count.operand, size, data],
                );
                Ok(Value::new(ptr, LType::Ptr))
            }
            (Access::Write, [ptr, index, value]) => {
                self.store(cg, value)?;
                let ok = cg.call(
                    "i64",
                    "osp_ffi_write",
                    "i8*, i64, i64, i8*",
                    &[&ptr.operand, &index.operand, size, data],
                );
                Ok(Value::new(
                    cg.emit_reg(format!("icmp ne i64 {ok}, 0")),
                    LType::I1,
                ))
            }
            _ => self.read(cg, access, args),
        }
    }

    fn read(&self, cg: &mut Codegen, access: Access, args: &[Value]) -> Result<Value> {
        let (size, data) = (self.stride.as_str(), self.raw.as_str());
        let ok = match (access, args) {
            (Access::Read, [p, i]) => cg.call(
                "i64",
                "osp_ffi_read",
                "i8*, i64, i64, i8*",
                &[&p.operand, &i.operand, size, data],
            ),
            (Access::Borrow, [p, n, i]) => cg.call(
                "i64",
                "osp_ffi_borrow",
                "i8*, i64, i64, i64, i8*",
                &[&p.operand, &n.operand, &i.operand, size, data],
            ),
            _ => {
                return Err(CodegenError::invalid(
                    "Wrong arity for checked C memory access.",
                ))
            }
        };
        let failed = cg.emit_reg(format!("icmp eq i64 {ok}, 0"));
        let (value, _) = rebox_one_field(cg, &self.field, &self.slot)?;
        let inner = value.ty;
        crate::result::make_result_if_err(
            cg,
            value,
            inner,
            &failed,
            Some("Cannot read this C element. Check the pointer, type, count and index."),
        )
    }
}
