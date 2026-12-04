//! Sizes, alignments and field offsets on wasm32, where a pointer is four
//! bytes [WASM-TARGET-WIDTH].

use crate::ir::Ty;
use std::collections::HashMap;
use wasm_encoder::ValType;

/// The named types of a module.
pub(crate) struct Layout<'a> {
    named: HashMap<&'a str, &'a Ty>,
}

fn round_up(value: u64, align: u64) -> u64 {
    value.div_ceil(align.max(1)) * align.max(1)
}

impl<'a> Layout<'a> {
    pub(crate) fn new(types: &'a [(String, Ty)]) -> Self {
        Self {
            named: types.iter().map(|(name, ty)| (name.as_str(), ty)).collect(),
        }
    }

    /// The type a name stands for, or the type itself.
    pub(crate) fn resolve<'b>(&'b self, ty: &'b Ty) -> &'b Ty {
        match ty {
            Ty::Named(name) => self.named.get(name.as_str()).copied().unwrap_or(ty),
            _ => ty,
        }
    }

    pub(crate) fn align(&self, ty: &Ty) -> u64 {
        match self.resolve(ty) {
            Ty::Void | Ty::Named(_) => 1,
            Ty::Int(bits) => u64::from(bits.div_ceil(8)).next_power_of_two().min(8),
            Ty::Half => 2,
            Ty::F32 | Ty::Ptr => 4,
            Ty::F64 => 8,
            Ty::Array(_, element) => self.align(element),
            Ty::Struct(fields) => fields.iter().map(|f| self.align(f)).max().unwrap_or(1),
        }
    }

    pub(crate) fn size(&self, ty: &Ty) -> u64 {
        match self.resolve(ty) {
            Ty::Void | Ty::Named(_) => 0,
            Ty::Int(bits) => u64::from(bits.div_ceil(8)).next_power_of_two(),
            Ty::Half => 2,
            Ty::F32 | Ty::Ptr => 4,
            Ty::F64 => 8,
            Ty::Array(count, element) => count * self.size(element),
            Ty::Struct(fields) => {
                let end = self.field_offset(fields, fields.len());
                round_up(end, self.align(ty))
            }
        }
    }

    /// The offset of field `index`, or the unpadded end when `index` is the field count.
    pub(crate) fn field_offset(&self, fields: &[Ty], index: usize) -> u64 {
        let mut offset = 0;
        for (at, field) in fields.iter().enumerate() {
            offset = round_up(offset, self.align(field));
            if at == index {
                return offset;
            }
            offset += self.size(field);
        }
        offset
    }

    /// The wasm value type that carries a first-class value, or `None` for
    /// `void` and aggregates.
    pub(crate) fn val_type(&self, ty: &Ty) -> Option<ValType> {
        match self.resolve(ty) {
            Ty::Int(bits) if *bits <= 32 => Some(ValType::I32),
            Ty::Int(64) => Some(ValType::I64),
            Ty::Ptr | Ty::Half => Some(ValType::I32),
            Ty::F32 => Some(ValType::F32),
            Ty::F64 => Some(ValType::F64),
            _ => None,
        }
    }
}
