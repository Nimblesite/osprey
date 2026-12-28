//! Emitter layouts.
use super::{Codegen, LType, ObjField, Value};

impl Codegen {
    /// Register an anonymous object literal's ordered field layout and return the
    /// synthetic owner name to tag its handle with.
    pub(crate) fn register_obj_layout(&mut self, fields: Vec<ObjField>) -> String {
        // Structurally equal branches must retain one owner through a phi.
        // Implements [TYPE-RECORD], [STAGE-SIGNALS-REBUILD].
        if let Some((name, _)) = self
            .obj_layouts
            .iter()
            .find(|(name, existing)| name.starts_with("__obj_") && **existing == fields)
        {
            return name.clone();
        }
        let name = format!("__obj_{}", self.obj_count);
        self.obj_count += 1;
        self.insert_layout(name, fields)
    }

    /// Register an ordered field layout under a caller-chosen owner name and
    /// return it. A generic record instantiation names its layout after the
    /// concrete field types it was built with, so every construction of the
    /// same instantiation shares one owner ([`crate::aggregate`]). Lists of ints
    /// and strings are one pointer to that name, so a slot keeps only what the
    /// name says of it: a reader took the text of one `Box` for the list in
    /// another ([TYPE-GENERICS-DECL]).
    pub(crate) fn register_layout(&mut self, name: String, fields: Vec<ObjField>) -> String {
        let shared = |(field, value): ObjField| {
            let record = crate::types::record_owner(&self.prog, value.osp_ty.as_deref());
            let owner = record.filter(|record| Some(*record) == value.osp_ty.as_deref());
            let mut slot = Value::new("", value.ty).with_owner(owner.map(str::to_owned));
            slot.result_inner = value.result_inner;
            slot.payload_owner.clone_from(&value.payload_owner);
            (field, slot)
        };
        let fields = fields.into_iter().map(shared).collect();
        self.insert_layout(name, fields)
    }

    fn insert_layout(&mut self, name: String, fields: Vec<ObjField>) -> String {
        drop(self.obj_layouts.insert(name.clone(), fields));
        name
    }

    /// The registered slots of a synthetic owner — an object literal or a
    /// generic-record instantiation — `None` for a declared constructor.
    pub(crate) fn obj_layout(&self, owner: &str) -> Option<&[ObjField]> {
        self.obj_layouts.get(owner).map(Vec::as_slice)
    }

    /// The struct spelling and ordered fields of an owner — a real constructor or
    /// a synthetic object literal — for unified field access.
    pub(crate) fn record_layout(&self, owner: &str) -> Option<(String, Vec<(String, LType)>)> {
        if let Some(fields) = self.obj_layouts.get(owner) {
            let mut parts = vec!["i64".to_string()];
            parts.extend(
                fields
                    .iter()
                    .map(|(_, value)| value.ty.as_str().to_string()),
            );
            let slots = fields
                .iter()
                .map(|(f, value)| (f.clone(), value.ty))
                .collect();
            return Some((format!("{{ {} }}", parts.join(", ")), slots));
        }
        let view = self.ctor_layout(owner)?;
        Some((self.ctor_struct_ty(owner)?, view.fields))
    }
}
