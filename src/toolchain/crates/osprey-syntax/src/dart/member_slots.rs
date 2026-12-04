//! Subclass fields read through a vtable family ([FLAVOR-DART-MEMBER-SLOTS]).
//!
//! Every member of a vtable family lowers to the family's one record, which
//! holds the root's fields and one closure per method. A field a subclass
//! declares lives only in that subclass's own `C_Fields` record, which its
//! method closures capture. So the family record also carries one nullable
//! slot `__dart#C#f` for each such field `f` of each non-generic member `C`.
//! A constructor fills the slots of every class it is a subtype of and
//! leaves the rest null. `x.f` on a receiver statically typed as a `C` reads
//! the slot, which the static type guarantees is filled.

use super::ast::{DartExpr, DartField, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, TypeField};
use std::collections::{BTreeMap, BTreeSet};

/// The binder a filled slot's value is matched into.
const SLOT_VALUE: &str = "__dart#slotValue";

/// One subclass field the family record carries.
#[derive(Debug, Clone)]
pub(super) struct MemberSlot {
    /// The class declaring the field.
    pub(super) owner: String,
    pub(super) field: DartField,
}

impl MemberSlot {
    pub(super) fn name(&self) -> String {
        slot_name(&self.owner, &self.field.name)
    }

    /// Whether the field is itself nullable: its slot then holds the field's
    /// own value, and null in the members that do not have the field.
    fn holds_nullable(&self) -> bool {
        matches!(self.field.ty, Some(DartType::Nullable(_)))
    }

    /// The slot's record field: the field's type, made nullable.
    pub(super) fn type_field(&self) -> TypeField {
        let ty = self.field.ty.clone().unwrap_or_else(|| named("Object"));
        let ty = if self.holds_nullable() {
            ty
        } else {
            DartType::Nullable(Box::new(ty))
        };
        TypeField {
            name: self.name(),
            ty: super::lower::dart_type_string(&ty),
            constraint: None,
            effects: None,
        }
    }
}

fn slot_name(owner: &str, field: &str) -> String {
    format!("__dart#{owner}#{field}")
}

fn named(name: &str) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: Vec::new(),
        pos: osprey_ast::Position::default(),
    }
}

impl ProjectIndex {
    /// The slots of each vtable family, by root. A field some member's
    /// methods assign lives in a cell store, not the record, so it gets no
    /// slot; neither does a field of a generic member, whose type the
    /// family record cannot name.
    pub(super) fn collect_member_slots(&mut self) {
        let assigned: BTreeSet<&String> = self.cells.values().flatten().collect();
        let mut slots: BTreeMap<String, Vec<MemberSlot>> = BTreeMap::new();
        for (name, (_, class)) in &self.classes {
            let Some(root) = self.vtable_root_of(name) else {
                continue;
            };
            let Some(base) = self.vtable_bases.get(&root) else {
                continue;
            };
            if !class.type_params.is_empty() {
                continue;
            }
            let own = class.fields.iter().filter(|field| {
                !field.is_static
                    && field.ty.is_some()
                    && !assigned.contains(&field.name)
                    && !base.fields.iter().any(|shared| shared.name == field.name)
            });
            slots.entry(root).or_default().extend(own.map(|field| MemberSlot {
                owner: name.clone(),
                field: field.clone(),
            }));
        }
        self.member_slots = slots;
    }

    /// The slots of `root`'s family.
    pub(super) fn family_slots(&self, root: &str) -> &[MemberSlot] {
        self.member_slots.get(root).map_or(&[], Vec::as_slice)
    }

    /// The slot a receiver statically typed `class` reads `field` from.
    fn member_slot(&self, class: &str, field: &str) -> Option<&MemberSlot> {
        let root = self.vtable_family(class)?;
        let (_, declared) = self.classes.get(class)?;
        let instance = declared_instance(declared);
        self.family_slots(&root).iter().find(|slot| {
            slot.field.name == field && self.instantiated_supertype(&instance, &slot.owner).is_some()
        })
    }

    /// The slot assignments a constructed `class` fills: its own fields and
    /// those of every class it extends, null for the rest of the family.
    pub(super) fn slot_assignments(&self, class: &str, root: &str) -> Vec<FieldAssignment> {
        let instance = self
            .classes
            .get(class)
            .map(|(_, declared)| declared_instance(declared));
        self.family_slots(root)
            .iter()
            .map(|slot| {
                let filled = instance
                    .as_ref()
                    .is_some_and(|instance| self.instantiated_supertype(instance, &slot.owner).is_some());
                let own = Expr::FieldAccess {
                    target: Box::new(Expr::Identifier("__self".to_owned())),
                    field: slot.field.name.clone(),
                };
                let value = if filled && slot.holds_nullable() {
                    own
                } else if filled {
                    super::imperative::returned(own)
                } else {
                    super::nullable::null_expr()
                };
                FieldAssignment {
                    name: slot.name(),
                    value,
                }
            })
            .collect()
    }
}

impl Lowerer<'_> {
    /// `target.field` read from its slot, when `target` is a family value
    /// statically typed as a class that declares or inherits `field`.
    pub(super) fn lower_member_slot_read(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "this") {
            return None;
        }
        let DartType::Named { name, .. } = self.expression_type_hint(target)? else {
            return None;
        };
        let slot = self.project?.member_slot(&name, field)?;
        let (slot, nullable) = (slot.name(), slot.holds_nullable());
        let read = Expr::FieldAccess {
            target: Box::new(self.lower_expr(target)),
            field: slot,
        };
        if nullable {
            return Some(read);
        }
        self.raises_null_check = true;
        Some(filled(read))
    }

    /// Whether `x is ty` narrows a family value `x` to a member of its
    /// family: its representation stays the family record.
    pub(super) fn narrows_within_family(&self, expr: &DartExpr, ty: &DartType) -> bool {
        let (Some(DartType::Named { name: source, .. }), DartType::Named { name: target, .. }) =
            (self.expression_type_hint(expr), ty)
        else {
            return false;
        };
        let Some(index) = self.project else {
            return false;
        };
        index.vtable_family(&source).is_some()
            && index.vtable_family(&source) == index.vtable_family(target)
    }
}

/// The value of a slot the receiver's static type guarantees is filled.
fn filled(read: Expr) -> Expr {
    Expr::Match {
        value: Box::new(read),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: vec![Pattern::Binding(SLOT_VALUE.to_owned())],
                },
                body: Expr::Identifier(SLOT_VALUE.to_owned()),
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                body: Expr::Call {
                    function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                        super::nullable::UNFILLED_PATH,
                    ))),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                },
            },
        ],
    }
}
