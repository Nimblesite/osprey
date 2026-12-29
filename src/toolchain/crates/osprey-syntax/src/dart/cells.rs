//! [FLAVOR-DART-CELLS] A concrete class in a cross-file vtable family whose
//! methods assign its own instance fields keeps those fields in a mutable
//! store ([FLAVOR-DART-CLASSES]) of their own, the class `C_Cells`. The
//! family record of `C` holds the store's handle in `__dart#cells`, and the
//! constructor allocates it from the fields' initial values. Inside `C`'s
//! methods a read or write of such a field goes through `C_Cells`'s
//! accessors on that handle, so every copy of the record (each vtable
//! closure captures one) sees the same field. Fields the methods never
//! assign stay in the record. A generic class, and a field the vtable base
//! declares, are left as they were.
use super::ast::{DartClass, DartCtor, DartField, DartParam, DartType, ParamFormal};
use super::hierarchy::ProjectIndex;
use super::mutable_store::MutableOwner;
use osprey_ast::{Expr, FieldAssignment};
use std::collections::{BTreeMap, BTreeSet};

/// The record field holding a class's cell store handle.
pub(super) const CELLS_FIELD: &str = "__dart#cells";

/// The store class holding `class`'s assigned fields.
pub(super) fn cells_class_name(class: &str) -> String {
    format!("{class}_Cells")
}

/// Each vtable subclass's own fields that its methods assign.
pub(super) fn collect_cells(index: &ProjectIndex) -> BTreeMap<String, BTreeSet<String>> {
    index
        .classes
        .iter()
        .filter(|(name, (_, class))| {
            !class.is_abstract
                && !class.is_sealed
                && class.type_params.is_empty()
                && index.vtable_root_of(name).is_some()
        })
        .filter_map(|(name, (_, class))| {
            let base_fields = base_field_names(index, name);
            let assigned: BTreeSet<String> = class
                .fields
                .iter()
                .filter(|f| !f.is_static && !base_fields.contains(&f.name))
                .filter(|f| super::mutable_store::methods_assign(class, &f.name))
                .map(|f| f.name.clone())
                .collect();
            (!assigned.is_empty()).then(|| (name.clone(), assigned))
        })
        .collect()
}

fn base_field_names(index: &ProjectIndex, class: &str) -> BTreeSet<String> {
    index
        .vtable_root_of(class)
        .and_then(|root| index.vtable_bases.get(&root))
        .map_or_else(BTreeSet::new, |base| {
            base.fields.iter().map(|f| f.name.clone()).collect()
        })
}

/// A class's cell store: its name, the fields it holds, and the record
/// fields that stay in the family record (with the handle in their place).
pub(super) struct Cells {
    pub(super) class: DartClass,
    pub(super) record_fields: Vec<DartField>,
}

impl Cells {
    /// The cell store of `class`, whose family record would hold `fields`.
    pub(super) fn of(
        index: &ProjectIndex,
        class: &DartClass,
        fields: &[DartField],
    ) -> Option<Self> {
        let held = index.cells.get(&class.name)?;
        let name = cells_class_name(&class.name);
        let (stored, mut kept): (Vec<_>, Vec<_>) =
            fields.iter().cloned().partition(|f| held.contains(&f.name));
        kept.push(DartField {
            is_static: false,
            is_final: true,
            is_late: false,
            name: CELLS_FIELD.to_owned(),
            ty: Some(DartType::Named {
                name: name.clone(),
                args: Vec::new(),
                pos: class.pos,
            }),
            init: None,
            pos: class.pos,
        });
        let params = stored.iter().map(field_param).collect();
        let store = DartClass {
            name,
            fields: stored,
            constructors: vec![DartCtor {
                named: None,
                is_factory: false,
                params,
                body: None,
                initializers: Vec::new(),
                redirect: None,
                pos: class.pos,
            }],
            methods: Vec::new(),
            is_sealed: false,
            is_abstract: false,
            type_params: Vec::new(),
            superclass: None,
            mixins: Vec::new(),
            interfaces: Vec::new(),
            is_mixin: false,
            constraints: Vec::new(),
            pos: class.pos,
            start: class.start,
        };
        Some(Self {
            class: store,
            record_fields: kept,
        })
    }

    /// Who answers reads and writes of the stored fields in `C`'s methods.
    pub(super) fn owner(&self) -> MutableOwner {
        let held = self.class.fields.iter().map(|f| f.name.clone()).collect();
        MutableOwner {
            class: self.class.name.clone(),
            cells: Some((CELLS_FIELD.to_owned(), held)),
        }
    }

    /// The record's handle field, allocated from the constructor's
    /// parameters of the same names.
    pub(super) fn handle_assignment(&self) -> FieldAssignment {
        let arguments = self
            .class
            .fields
            .iter()
            .map(|f| Expr::Identifier(f.name.clone()))
            .collect();
        FieldAssignment {
            name: CELLS_FIELD.to_owned(),
            value: Expr::Call {
                function: Box::new(Expr::Identifier(super::mutable_store::alloc_fn_name(
                    &self.class.name,
                ))),
                arguments,
                named_arguments: Vec::new(),
            },
        }
    }
}

fn field_param(field: &DartField) -> DartParam {
    DartParam {
        name: field.name.clone(),
        ty: field.ty.clone(),
        is_named: false,
        is_optional: false,
        formal: ParamFormal::This,
        default: None,
    }
}
