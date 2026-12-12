//! Subclass fields read through a vtable family ([FLAVOR-DART-MEMBER-SLOTS]).
//!
//! Every member of a vtable family lowers to the family's one record, which
//! holds the root's fields and one closure per method. A field a subclass
//! declares lives only in that subclass's own `C_Fields` record, which its
//! method closures capture. So the family record also carries one nullable
//! slot `__dart#C#f` for each such field `f` of each non-generic member `C`.
//! A constructor fills the slots of every class it is a subtype of and
//! leaves the rest null. `x.f` on a receiver statically typed as a `C` reads
//! the slot, which the static type guarantees is filled. A method or getter
//! a member declares beyond the root gets a slot holding its closure the
//! same way, which `x.m(…)` and `x.g` call.

use super::ast::{DartArg, DartExpr, DartField, DartFn, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, TypeField};
use std::collections::BTreeMap;

/// The binder a filled slot's value is matched into.
const SLOT_VALUE: &str = "__dart#slotValue";

/// One subclass member the family record carries.
#[derive(Debug, Clone)]
pub(super) struct MemberSlot {
    /// The class declaring the member.
    pub(super) owner: String,
    member: SlotMember,
}

#[derive(Debug, Clone)]
enum SlotMember {
    Field(DartField),
    /// A mutable cell field, exposed as a 0-arg getter closure over `__self.__dart#cells`.
    CellGetter(DartField),
    /// A method or getter, held as a closure over the receiver.
    Method(DartFn),
}

impl MemberSlot {
    pub(super) fn name(&self) -> String {
        slot_name(&self.owner, self.member_name())
    }

    fn member_name(&self) -> &str {
        match &self.member {
            SlotMember::Field(field) | SlotMember::CellGetter(field) => &field.name,
            SlotMember::Method(method) => &method.name,
        }
    }

    /// Whether the field is itself nullable: its slot then holds the field's
    /// own value, and null in the members that do not have the field.
    fn holds_nullable(&self) -> bool {
        matches!(&self.member, SlotMember::Field(field) if matches!(field.ty, Some(DartType::Nullable(_))))
    }

    pub(super) fn is_callable(&self) -> bool {
        matches!(
            self.member,
            SlotMember::Method(_) | SlotMember::CellGetter(_)
        )
    }

    pub(super) fn type_field(&self, index: &ProjectIndex, root: &str) -> TypeField {
        let ty = match &self.member {
            SlotMember::Method(method) => {
                let mut resolved = method.clone();
                for param in &mut resolved.params {
                    param.ty = param
                        .ty
                        .as_ref()
                        .map(|ty| index.resolve_slot_type(root, ty, 0));
                }
                resolved.return_type = resolved
                    .return_type
                    .as_ref()
                    .map(|ty| index.resolve_slot_type(root, ty, 0));
                super::hierarchy_lower::method_fn_type_string(&resolved)
            }
            SlotMember::CellGetter(_) => {
                format!("fn() -> {}", self.field_type_string(index, root))
            }
            SlotMember::Field(_) if self.holds_nullable() => self.field_type_string(index, root),
            SlotMember::Field(_) => {
                format!("Result<{}, Unit>", self.field_type_string(index, root))
            }
        };
        TypeField {
            name: self.name(),
            ty,
            constraint: None,
            effects: None,
        }
    }
}

impl MemberSlot {
    fn field_type_string(&self, index: &ProjectIndex, root: &str) -> String {
        let (SlotMember::Field(field) | SlotMember::CellGetter(field)) = &self.member else {
            return "Unit".to_owned();
        };
        let ty = field.ty.clone().unwrap_or_else(|| named("Object"));
        let resolved = index.resolve_slot_type(root, &index.sealed_widened(&ty), 0);
        super::lower::dart_type_string(&resolved)
    }

    /// The slot's value in a constructed `class` that has the member.
    fn filled_value(&self, class: &str) -> Expr {
        match &self.member {
            SlotMember::Method(method) => {
                super::hierarchy_lower::method_closure_expr(class, method, None)
            }
            SlotMember::CellGetter(field) => {
                let cells_cls = super::cells::cells_class_name(class);
                let getter = super::mutable_store::accessor(
                    &cells_cls,
                    super::mutable_store::GET,
                    &field.name,
                );
                let handle = Expr::FieldAccess {
                    target: Box::new(Expr::Identifier("__self".to_owned())),
                    field: super::cells::CELLS_FIELD.to_owned(),
                };
                let body = Expr::MethodCall {
                    target: Box::new(handle),
                    method: getter,
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                };
                Expr::Lambda {
                    parameters: Vec::new(),
                    return_type: None,
                    body: Box::new(body),
                    position: Some(field.pos),
                }
            }
            SlotMember::Field(field) => {
                let own = Expr::FieldAccess {
                    target: Box::new(Expr::Identifier("__self".to_owned())),
                    field: field.name.clone(),
                };
                if self.holds_nullable() {
                    own
                } else {
                    super::imperative::returned(own)
                }
            }
        }
    }

    /// Every slot lambda carries its member's position: the checker records a
    /// lambda's type by function and source position, and codegen looks it up.
    pub(super) fn empty_value(&self) -> Expr {
        match &self.member {
            SlotMember::Method(method) => {
                let parameters = method
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, _)| osprey_ast::Parameter {
                        name: format!("_p{i}"),
                        ty: None,
                        inline_constraint: false,
                    })
                    .collect();
                Expr::Lambda {
                    parameters,
                    return_type: None,
                    body: Box::new(Expr::Call {
                        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                            super::nullable::UNFILLED_PATH,
                        ))),
                        arguments: Vec::new(),
                        named_arguments: Vec::new(),
                    }),
                    position: Some(method.pos),
                }
            }
            SlotMember::CellGetter(field) => Expr::Lambda {
                parameters: Vec::new(),
                return_type: None,
                body: Box::new(Expr::Call {
                    function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                        super::nullable::UNFILLED_PATH,
                    ))),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                }),
                position: Some(field.pos),
            },
            SlotMember::Field(_) => super::nullable::null_expr(),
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

fn mentions_type_param(ty: &DartType, tparams: &[String]) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            tparams.iter().any(|p| p == name)
                || args.iter().any(|a| mentions_type_param(a, tparams))
        }
        DartType::Function { params, ret, .. } => {
            params.iter().any(|p| mentions_type_param(p, tparams))
                || mentions_type_param(ret, tparams)
        }
        DartType::Nullable(inner) => mentions_type_param(inner, tparams),
    }
}

impl ProjectIndex {
    /// The slots of each vtable family, by root. A field some member's
    /// methods assign lives in a cell store, not the record, so it gets no
    /// slot; neither does a field of a generic member, whose type the
    /// family record cannot name.
    pub(super) fn collect_member_slots(&mut self) {
        let mut slots: BTreeMap<String, Vec<MemberSlot>> = BTreeMap::new();
        for (name, (_, class)) in &self.classes {
            let Some(root) = self.vtable_root_of(name) else {
                continue;
            };
            let Some(base) = self.vtable_bases.get(&root) else {
                continue;
            };
            let own_cells = self.cells.get(name);
            let tparams = &class.type_params;
            let entry = slots.entry(root).or_default();
            for field in &class.fields {
                if field.is_static || base.fields.iter().any(|shared| shared.name == field.name) {
                    continue;
                }
                let Some(ty) = field.ty.as_ref() else {
                    continue;
                };
                if !tparams.is_empty() && mentions_type_param(ty, tparams) {
                    continue;
                }
                let widened = self.sealed_widened_field(field.clone());
                if own_cells.is_some_and(|cells| cells.contains(&field.name)) {
                    entry.push(MemberSlot {
                        owner: name.clone(),
                        member: SlotMember::CellGetter(widened),
                    });
                } else {
                    entry.push(MemberSlot {
                        owner: name.clone(),
                        member: SlotMember::Field(widened),
                    });
                }
            }
            if tparams.is_empty() {
                let methods = class.methods.iter().filter(|method| {
                    !method.is_static
                        && !method.is_setter
                        && method.type_params.is_empty()
                        && method.body.is_some()
                        && !method.name.starts_with("operator")
                        && !base.methods.iter().any(|shared| shared.name == method.name)
                        && !self.inherits_method(name, &method.name)
                });
                entry.extend(methods.map(|method| MemberSlot {
                    owner: name.clone(),
                    member: SlotMember::Method(self.sealed_widened_method(method.clone())),
                }));
            }
        }
        self.member_slots = slots;
    }

    /// `ty` expanded for `root`'s module: typedefs expanded, non-generic vtable
    /// family members written as their family root, raw generic classes padded,
    /// and cross-module public classes qualified as `ns::Module::Name`.
    fn resolve_slot_type(&self, root: &str, ty: &DartType, depth: usize) -> DartType {
        match super::lower::awaited(ty) {
            DartType::Named { name, args, pos } => {
                if matches!(name.as_str(), "Future" | "FutureOr" | "SynchronousFuture") {
                    return named("Object");
                }
                if depth < 4
                    && let Some((tparams, target)) = self.typedefs.get(name)
                {
                    let mut expanded = target.clone();
                    if !tparams.is_empty() {
                        let map: BTreeMap<String, DartType> = tparams
                            .iter()
                            .enumerate()
                            .map(|(i, p)| {
                                (
                                    p.clone(),
                                    args.get(i).cloned().unwrap_or_else(|| named("Object")),
                                )
                            })
                            .collect();
                        expanded = super::lower_context::substitute_type(&expanded, &map);
                    }
                    return self.resolve_slot_type(root, &expanded, depth + 1);
                }
                let canonical = self
                    .vtable_root_of(name)
                    .filter(|_| args.is_empty())
                    .filter(|_| {
                        self.classes
                            .get(name)
                            .is_some_and(|(_, c)| c.type_params.is_empty())
                    })
                    .unwrap_or_else(|| name.clone());
                let mut resolved_args: Vec<DartType> = args
                    .iter()
                    .map(|arg| self.resolve_slot_type(root, arg, depth))
                    .collect();
                if resolved_args.is_empty()
                    && let Some((_, cls)) = self.classes.get(&canonical)
                    && !cls.type_params.is_empty()
                {
                    resolved_args = (0..cls.type_params.len())
                        .map(|_| named("Object"))
                        .collect();
                }
                let root_mod = self.class_modules.get(root);
                let qualified = match self.class_modules.get(&canonical) {
                    Some(target_mod) if root_mod != Some(target_mod) => {
                        if canonical.starts_with('_') {
                            "Object".to_owned()
                        } else {
                            format!("{}::{}::{canonical}", target_mod.0, target_mod.1)
                        }
                    }
                    _ => canonical,
                };
                DartType::Named {
                    name: qualified,
                    args: resolved_args,
                    pos: *pos,
                }
            }
            DartType::Function { params, ret, pos } => DartType::Function {
                params: params
                    .iter()
                    .map(|param| self.resolve_slot_type(root, param, depth))
                    .collect(),
                ret: Box::new(self.resolve_slot_type(root, ret, depth)),
                pos: *pos,
            },
            DartType::Nullable(inner) => {
                DartType::Nullable(Box::new(self.resolve_slot_type(root, inner, depth)))
            }
        }
    }

    /// The slots of `root`'s family.
    pub(super) fn family_slots(&self, root: &str) -> &[MemberSlot] {
        self.member_slots.get(root).map_or(&[], Vec::as_slice)
    }

    /// The slot a receiver statically typed `class` reads `member` from.
    fn member_slot(&self, class: &str, member: &str) -> Option<&MemberSlot> {
        let root = self.vtable_family(class)?;
        let (_, declared) = self.classes.get(class)?;
        let instance = declared_instance(declared);
        self.family_slots(&root).iter().find(|slot| {
            slot.member_name() == member
                && self
                    .instantiated_supertype(&instance, &slot.owner)
                    .is_some()
        })
    }

    /// Whether a non-generic superclass of `class` already provides a slot for `method`.
    fn inherits_method(&self, class: &str, method: &str) -> bool {
        self.instantiated_ancestors(class)
            .into_iter()
            .any(|(ancestor, _)| {
                ancestor.name != class
                    && ancestor.type_params.is_empty()
                    && ancestor.methods.iter().any(|m| {
                        !m.is_static
                            && !m.is_setter
                            && m.type_params.is_empty()
                            && m.body.is_some()
                            && m.name == method
                    })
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
                let filled = instance.as_ref().is_some_and(|instance| {
                    self.instantiated_supertype(instance, &slot.owner).is_some()
                });
                let value = if filled {
                    slot.filled_value(class)
                } else {
                    slot.empty_value()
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
    pub(super) fn lower_member_slot_read(
        &mut self,
        target: &DartExpr,
        field: &str,
    ) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "this") {
            return None;
        }
        let DartType::Named { name, .. } = self.expression_type_hint(target)? else {
            return None;
        };
        let slot = self.project?.member_slot(&name, field)?;
        let (getter, nullable) = (
            matches!(
                slot.member,
                SlotMember::Method(_) | SlotMember::CellGetter(_)
            ),
            slot.holds_nullable(),
        );
        let read = Expr::FieldAccess {
            target: Box::new(self.lower_expr(target)),
            field: slot.name(),
        };
        if getter {
            return Some(Expr::Call {
                function: Box::new(read),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            });
        }
        if nullable {
            return Some(read);
        }
        self.raises_null_check = true;
        Some(filled(read, None))
    }

    /// `target.method(args)` through its slot, when `target` is a family
    /// value statically typed as a class that declares or inherits `method`.
    pub(super) fn lower_member_slot_call(
        &mut self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
        pos: osprey_ast::Position,
    ) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "this") {
            return None;
        }
        let DartType::Named { name, .. } = self.expression_type_hint(target)? else {
            return None;
        };
        let slot = self.project?.member_slot(&name, method)?;
        match &slot.member {
            SlotMember::Method(declared) => {
                if declared.is_getter {
                    return None;
                }
                let slot = slot.name();
                let (arguments, named) = self.lower_method_call_args(target, method, args, pos);
                if !named.is_empty() {
                    return None;
                }
                let read = Expr::FieldAccess {
                    target: Box::new(self.lower_expr(target)),
                    field: slot,
                };
                Some(Expr::Call {
                    function: Box::new(read),
                    arguments,
                    named_arguments: Vec::new(),
                })
            }
            SlotMember::Field(_) => {
                let func = self.lower_member_slot_read(target, method)?;
                let (arguments, named) = self.lower_args(args);
                Some(Expr::Call {
                    function: Box::new(func),
                    arguments,
                    named_arguments: named,
                })
            }
            SlotMember::CellGetter(_) => None,
        }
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

/// The value of a slot the receiver's static type guarantees is filled, or
/// the result of calling it with `call` when it holds a method.
fn filled(read: Expr, call: Option<Vec<Expr>>) -> Expr {
    let value = Expr::Identifier(SLOT_VALUE.to_owned());
    let body = match call {
        Some(arguments) => Expr::Call {
            function: Box::new(value),
            arguments,
            named_arguments: Vec::new(),
        },
        None => value,
    };
    Expr::Match {
        value: Box::new(read),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: vec![Pattern::Binding(SLOT_VALUE.to_owned())],
                },
                body,
            },
            MatchArm {
                pattern: super::lower_forms::failure_wildcard(),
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
