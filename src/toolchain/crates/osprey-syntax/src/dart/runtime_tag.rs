//! Runtime type tags for plain record classes ([FLAVOR-DART-RUNTIME-TAG]).
//!
//! A plain Dart class lowers to an Osprey record, and records are
//! structural: an erased `Object` value carries its field names, never its
//! class. So a plain class that some `is`, `as` or `on` test names (itself
//! or through a supertype) carries one hidden `__dart#typeName` string
//! field, set by every constructor. `e is C` over an erased value then
//! matches the open row `{ __dart#typeName, .. }` and compares that string
//! with each tagged class that is a `C`: an exact answer, never a guess
//! from field names.

use super::ast::{DartClass, DartFile, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::token::Comment;
use osprey_ast::{Expr, FieldAssignment, Pattern, Stmt};
use std::collections::BTreeSet;

/// The binder the erased value's tag is matched into.
const TAG_BINDER: &str = "__dart#tag";

impl ProjectIndex {
    /// Tag each plain record class that a tested type names.
    pub(super) fn collect_runtime_tags(&mut self, files: &[(&DartFile, &[Comment])]) {
        let tested: BTreeSet<&String> = files
            .iter()
            .flat_map(|(file, _)| &file.tested_types)
            .collect();
        self.runtime_tags = self
            .classes
            .values()
            .map(|(_, class)| class)
            .filter(|class| self.lowers_as_plain_record(class))
            .filter(|class| {
                let instance = declared_instance(class);
                tested
                    .iter()
                    .any(|name| self.instantiated_supertype(&instance, name).is_some())
            })
            .map(|class| class.name.clone())
            .collect();
    }

    /// Whether `class` reaches the plain record lowering of `lower_class`.
    fn lowers_as_plain_record(&self, class: &DartClass) -> bool {
        !class.is_abstract
            && !class.is_sealed
            && super::state::state_base(class).is_none()
            && self.vtable_family(&class.name).is_none()
            && !super::hierarchy::is_stateless_widget_sub(self, &class.name)
            && !self.mutable_classes.contains(&class.name)
            && !self.sealed_parents.contains_key(&class.name)
            && !self.sealed_variants.contains_key(&class.name)
            && !self.cycles.contains(&class.name)
            && !self.shared_class_names.contains(&class.name)
            && !super::lower::is_static_only_class(class)
    }

    /// Whether no value of the program can be a `ty`: `ty` names an
    /// abstract class or mixin the program declares, and no concrete class
    /// extends, implements or mixes it in. The program is closed, so
    /// `e is ty` is then false for every `e` ([FLAVOR-DART-RUNTIME-TAG]).
    pub(super) fn uninhabited(&self, ty: &DartType) -> bool {
        let DartType::Named { name, .. } = ty else {
            return false;
        };
        let Some((_, declared)) = self.classes.get(name) else {
            return false;
        };
        (declared.is_abstract || declared.is_mixin)
            && !self.classes.values().any(|(_, class)| {
                !class.is_abstract
                    && !class.is_mixin
                    && self
                        .instantiated_supertype(&declared_instance(class), name)
                        .is_some()
            })
    }

    /// The tagged classes that are a `ty`, when `ty` names a class or
    /// interface some tagged class implements.
    pub(super) fn tagged_members(&self, ty: &DartType) -> Option<Vec<String>> {
        let DartType::Named { name, args, .. } = ty else {
            return None;
        };
        if !args.is_empty() {
            return None;
        }
        let mut members = self.members(name, |class| self.runtime_tags.contains(class));
        members.extend(self.core_error_members(name));
        (!members.is_empty()).then_some(members)
    }

    /// The concrete classes `among` takes that are a `name`.
    fn members(&self, name: &str, among: impl Fn(&str) -> bool) -> Vec<String> {
        self.classes
            .values()
            .map(|(_, class)| class)
            .filter(|class| !class.is_abstract && among(&class.name))
            .filter(|class| {
                self.instantiated_supertype(&declared_instance(class), name)
                    .is_some()
            })
            .map(|class| class.name.clone())
            .collect()
    }

    /// The classes that are a `ty` and whose objects a mutable store holds: a
    /// handle to one says nothing of its class.
    pub(super) fn stored_members(&self, ty: &DartType) -> Vec<String> {
        match ty {
            DartType::Named { name, .. } => {
                self.members(name, |class| self.mutable_classes.contains(class))
            }
            _ => Vec::new(),
        }
    }

    /// The classes of a hierarchy that are a `ty` no class of the program
    /// declares, such as `Exception`. Each object carries its class's name.
    fn hierarchy_members(&self, ty: &DartType) -> Vec<String> {
        match ty {
            DartType::Named { name, .. } if !self.classes.contains_key(name) => {
                self.members(name, |class| self.has_nominal_runtime_type(class))
            }
            _ => Vec::new(),
        }
    }
}

impl Lowerer<'_> {
    /// The tag field a constructed `class` carries, when it is tagged. The
    /// class name is written once per file, in a zero-argument function every
    /// construction calls, so it is never the user's repeated literal.
    pub(super) fn runtime_tag_assignment(&mut self, class: &str) -> Option<FieldAssignment> {
        if !self.project?.runtime_tags.contains(class) {
            return None;
        }
        let function = format!("__dartTag_{class}");
        if self.tag_functions.insert(class.to_owned()) {
            self.hoisted.push(Stmt::Function {
                name: function.clone(),
                type_params: Vec::new(),
                parameters: Vec::new(),
                return_type: Some(super::synthetic_named("string")),
                effects: Vec::new(),
                effect_tail: None,
                effect_row_present: false,
                body: Expr::Str(class.to_owned()),
                doc: None,
                position: None,
            });
        }
        Some(FieldAssignment {
            name: super::lower_runtime_type::TYPE_NAME.to_owned(),
            value: super::lower_forms::positional_call(&function, Vec::new()),
        })
    }

    /// Whether `class` declares the hidden tag field.
    pub(super) fn has_runtime_tag(&self, class: &str) -> bool {
        self.project
            .is_some_and(|index| index.runtime_tags.contains(class))
    }

    /// `value is ty` over an erased `Object`/`Object?` value whose tested
    /// type some tagged class implements.
    pub(super) fn lower_tagged_test(
        &mut self,
        expr: &super::ast::DartExpr,
        negated: bool,
        ty: &DartType,
    ) -> Option<Expr> {
        let index = self.project?;
        if index.uninhabited(ty) {
            let value = self.lower_expr(expr);
            return Some(super::lower_runtime_type::discard_and_bool(value, negated));
        }
        let nullable = self.erased_source(expr)?;
        let mut members = index.tagged_members(ty).unwrap_or_default();
        members.extend(index.hierarchy_members(ty));
        if members.is_empty() {
            return None;
        }
        let value = self.lower_expr(expr);
        Some(tag_match(value, nullable, members, negated))
    }
}

/// `match value { { __dart#typeName: t, .. } => match t { "C" => yes, … }, _ => no }`,
/// reaching a nullable value's `Some` payload first.
pub(super) fn tag_match(value: Expr, nullable: bool, members: Vec<String>, negated: bool) -> Expr {
    let row = Pattern::Structural {
        fields: vec![(
            super::lower_runtime_type::TYPE_NAME.to_owned(),
            Pattern::Binding(TAG_BINDER.to_owned()),
        )],
        open: true,
    };
    let tag = Expr::Identifier(TAG_BINDER.to_owned());
    super::nullable::match_maybe_some(
        nullable,
        value,
        row,
        super::lower_runtime_type::match_tag(tag, members, negated),
        Expr::Bool(negated),
    )
}

/// Rebuilding a tagged class's value from an erased one: the one tagged
/// class a test names, when every field it declares is a scalar the checked
/// arms of [TYPE-ANY-REIFIED] can read back.
pub(super) struct TaggedRecovery {
    class: String,
    fields: Vec<(String, &'static str)>,
    nullable: bool,
}

impl Lowerer<'_> {
    /// How `expr is ty` recovers a typed `ty`, when it can.
    pub(super) fn tagged_recovery(
        &self,
        expr: &super::ast::DartExpr,
        ty: &DartType,
    ) -> Option<TaggedRecovery> {
        let nullable = self.erased_source(expr)?;
        let index = self.project?;
        let members = index.tagged_members(ty)?;
        let [class] = members.as_slice() else {
            return None;
        };
        if let Some(fields) = super::core_errors::scalar_fields(class)
            && self.names_core_error(ty)
        {
            return Some(TaggedRecovery {
                class: class.clone(),
                fields,
                nullable,
            });
        }
        let (_, decl) = index.classes.get(class)?;
        if !decl.type_params.is_empty() {
            return None;
        }
        let fields = decl
            .fields
            .iter()
            .filter(|field| !field.is_static)
            .map(|field| {
                let scalar = super::lower_erased_test::scalar_name(field.ty.as_ref()?)?;
                Some((field.name.clone(), scalar))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(TaggedRecovery {
            class: class.clone(),
            fields,
            nullable,
        })
    }
}

impl TaggedRecovery {
    /// `match <recovered> { Some { value: binder } => matched, _ => otherwise }`.
    pub(super) fn build(self, value: Expr, binder: &str, matched: Expr, otherwise: Expr) -> Expr {
        let recovered = self.recovered(value);
        super::nullable::match_present(
            recovered,
            Some(Pattern::Binding(binder.to_owned())),
            matched,
            otherwise,
        )
    }

    /// The value as a present `C`, or null when it is not exactly a `C`.
    fn recovered(self, value: Expr) -> Expr {
        let slot = |index: usize| format!("__dart#field{index}");
        let mut row = vec![(
            super::lower_runtime_type::TYPE_NAME.to_owned(),
            Pattern::Binding(TAG_BINDER.to_owned()),
        )];
        row.extend(
            self.fields
                .iter()
                .enumerate()
                .map(|(index, (name, _))| (name.clone(), Pattern::Binding(slot(index)))),
        );
        let mut built = super::nullable::some_expr(Expr::TypeConstructor {
            name: self.class.clone(),
            type_args: Vec::new(),
            fields: self
                .fields
                .iter()
                .enumerate()
                .map(|(index, (name, _))| FieldAssignment {
                    name: name.clone(),
                    value: Expr::Identifier(slot(index)),
                })
                .chain([super::lower_runtime_type::runtime_type_assignment(
                    &self.class,
                )])
                .collect(),
        });
        for (index, (_, scalar)) in self.fields.iter().enumerate().rev() {
            let typed = Pattern::TypeAnnotated {
                name: slot(index),
                ty: osprey_ast::TypeExpr::named(*scalar),
            };
            let read = Expr::Identifier(slot(index));
            built = super::lower_forms::match_or_default(
                read,
                typed,
                built,
                super::nullable::null_expr(),
            );
        }
        let tag = Expr::Identifier(TAG_BINDER.to_owned());
        let named = Pattern::Literal(Box::new(Expr::Str(self.class)));
        let checked =
            super::lower_forms::match_or_default(tag, named, built, super::nullable::null_expr());
        let row = Pattern::Structural {
            fields: row,
            open: false,
        };
        super::nullable::match_maybe_some(
            self.nullable,
            value,
            row,
            checked,
            super::nullable::null_expr(),
        )
    }
}
