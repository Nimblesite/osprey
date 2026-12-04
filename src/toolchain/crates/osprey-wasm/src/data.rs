//! The program's globals as one block of bytes. Its address is chosen when
//! the module starts, so every address stored inside it is written then.

use crate::ir::{Global, Ty, Typed, Val};
use crate::layout::Layout;
use std::collections::HashMap;

/// An address to store into the block once it is placed.
pub(crate) struct Fixup {
    /// Where in the block the address goes.
    pub(crate) at: u32,
    /// The address, as a constant the function emitter can push.
    pub(crate) value: Val,
}

#[derive(Default)]
pub(crate) struct ProgramData {
    pub(crate) bytes: Vec<u8>,
    pub(crate) fixups: Vec<Fixup>,
    pub(crate) offsets: HashMap<String, u32>,
}

fn pad(bytes: &mut Vec<u8>, align: u64) -> Result<(), String> {
    let align = usize::try_from(align.max(1))
        .map_err(|e| format!("the alignment {align} does not fit: {e}"))?;
    bytes.resize(bytes.len().div_ceil(align) * align, 0);
    Ok(())
}

impl ProgramData {
    /// Lay out every global the program defines.
    pub(crate) fn build(globals: &[Global], layout: &Layout<'_>) -> Result<Self, String> {
        let mut data = Self::default();
        for global in globals {
            let Some(init) = &global.init else { continue };
            pad(
                &mut data.bytes,
                layout.align(&global.ty).max(u64::from(global.align)),
            )?;
            let at = u32::try_from(data.bytes.len()).map_err(|e| e.to_string())?;
            let _ = data.offsets.insert(global.name.clone(), at);
            data.write(init, &global.ty, layout)
                .map_err(|e| format!("global `@{}`: {e}", global.name))?;
        }
        pad(&mut data.bytes, 16)?;
        Ok(data)
    }

    fn write(&mut self, val: &Val, ty: &Ty, layout: &Layout<'_>) -> Result<(), String> {
        let size = usize::try_from(layout.size(ty)).map_err(|e| e.to_string())?;
        let start = self.bytes.len();
        match (val, layout.resolve(ty)) {
            (Val::Zero, _) => {}
            (Val::Bytes(bytes), _) => self.bytes.extend_from_slice(bytes),
            (Val::Int(number), _) => {
                self.bytes
                    .extend_from_slice(number.to_le_bytes().get(..size).ok_or_else(|| {
                        format!("the integer {number} has {size} bytes, more than 16")
                    })?);
            }
            (Val::Float(number), Ty::F32) => {
                self.bytes
                    .extend_from_slice(&crate::body::narrow(*number).to_le_bytes());
            }
            (Val::Float(number), _) => self.bytes.extend_from_slice(&number.to_le_bytes()),
            (Val::Agg(items), Ty::Struct(_) | Ty::Array(..)) => {
                self.aggregate(items, layout)?;
            }
            (Val::Global(_) | Val::Gep(_) | Val::Cast(_), _) => {
                let at = u32::try_from(start).map_err(|e| e.to_string())?;
                self.fixups.push(Fixup {
                    at,
                    value: val.clone(),
                });
            }
            (other, shape) => return Err(format!("cannot place {other:?} in a {shape:?}")),
        }
        self.bytes.resize(start + size, 0);
        Ok(())
    }

    fn aggregate(&mut self, items: &[Typed], layout: &Layout<'_>) -> Result<(), String> {
        for item in items {
            pad(&mut self.bytes, layout.align(&item.ty))?;
            self.write(&item.val, &item.ty, layout)?;
        }
        Ok(())
    }
}
