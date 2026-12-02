//! [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS] Evaluate field initializers in their declaring library.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use osprey_ast::{Expr, FieldAssignment, Parameter, Stmt, TypeExpr};
use std::collections::BTreeMap;

impl ProjectIndex {
    pub(super) fn initialized_constructor(&self, name: &str) -> Option<&DartCtor> {
        let (_, class) = self.classes.get(name)?;
        let ctor = class.unnamed_constructor()?;
        if class.is_abstract
            || class.is_sealed
            || !class.type_params.is_empty()
            || !class.mixins.is_empty()
            || ctor.is_factory
            || ctor.initializers.is_empty()
            || ctor.body.is_some()
            || ctor.redirect.is_some()
            || ctor
                .params
                .iter()
                .any(|p| p.is_named || p.is_optional || p.default.is_some())
        {
            return None;
        }
        if class.superclass.is_some() && !self.noop_parent_construction(name) {
            return None;
        }
        ctor.initializers
            .iter()
            .all(|initializer| field_initializer(initializer).is_some())
            .then_some(ctor)
    }

    fn noop_parent_construction(&self, name: &str) -> bool {
        if self.vtable_root_of(name).is_none() || !self.subclass_ctors.contains_key(name) {
            return false;
        }
        self.instantiated_ancestors(name).into_iter()
            .filter(|(ancestor, _)| ancestor.name != name)
            .all(|(ancestor, _)| {
                ancestor.mixins.is_empty()
                    && ancestor.superclass.as_ref().is_none_or(|base| matches!(
                        base, super::ast::DartType::Named { name, .. } if self.classes.contains_key(name)
                    ))
                    && ancestor.fields.iter().all(|field| field.is_static)
                    && (ancestor.constructors.is_empty() || ancestor.constructors.iter().any(|ctor| {
                        !ctor.is_factory && ctor.named.is_none() && ctor.params.is_empty() && ctor.initializers.is_empty()
                            && ctor.body.is_none() && ctor.redirect.is_none()
                    }))
            })
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_initialized_call(&mut self, name: &str, args: &[DartArg]) -> Option<Expr> {
        let _ = self.project?.initialized_constructor(name)?;
        let (arguments, named_arguments) = self.lower_args(args);
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(initializer_name(name))),
            arguments,
            named_arguments,
        })
    }

    pub(super) fn lower_initialized_constructor(&mut self, class: &DartClass) -> Option<Stmt> {
        let project = self.project?;
        let ctor = project.initialized_constructor(&class.name)?;
        let parameters = ctor
            .params
            .iter()
            .map(|param| {
                let field_type = class
                    .fields
                    .iter()
                    .find(|field| {
                        param.initializes_field() && !field.is_static && field.name == param.name
                    })
                    .and_then(|field| field.ty.as_ref());
                Parameter {
                    name: param.name.clone(),
                    ty: param
                        .ty
                        .as_ref()
                        .or(field_type)
                        .map(|ty| self.lower_type(ty)),
                    inline_constraint: false,
                }
            })
            .collect();
        let previous = self.install_parameter_types(&ctor.params);
        let body = self.initialized_body(class, ctor);
        self.bindings = previous;
        Some(Stmt::Function {
            name: initializer_name(&class.name),
            type_params: Vec::new(),
            parameters,
            return_type: Some(TypeExpr::named(&class.name)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(ctor.pos),
        })
    }

    fn initialized_body(&mut self, class: &DartClass, ctor: &DartCtor) -> Expr {
        let mut values: BTreeMap<String, Expr> = ctor
            .params
            .iter()
            .filter(|p| p.initializes_field())
            .map(|p| (p.name.clone(), Expr::Identifier(p.name.clone())))
            .collect();
        let mut statements = Vec::new();
        for (index, initializer) in ctor.initializers.iter().enumerate() {
            let Some((name, value)) = field_initializer(initializer) else {
                return self.unlowered("non-field constructor initializers", ctor.pos);
            };
            let Some(field) = class
                .fields
                .iter()
                .find(|field| !field.is_static && field.name == name)
            else {
                return self.unlowered(
                    "a constructor initializer for an undeclared instance field",
                    ctor.pos,
                );
            };
            let binding = format!("__dart.fieldInit{index}");
            if values
                .insert(name.to_owned(), Expr::Identifier(binding.clone()))
                .is_some()
            {
                return self.unlowered("multiple initializers for one instance field", ctor.pos);
            }
            statements.push(Stmt::Let {
                name: binding,
                mutable: false,
                ty: field.ty.as_ref().map(|ty| self.lower_type(ty)),
                value: self.lower_typed_value(value, field.ty.as_ref()),
                doc: None,
                position: Some(ctor.pos),
            });
        }
        let fields = self.initialized_fields(class, ctor, &mut values);
        let value = self.initialized_allocation(class, fields);
        Expr::Block {
            statements,
            value: Some(Box::new(value)),
            position: Some(ctor.pos),
        }
    }

    fn initialized_fields(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        values: &mut BTreeMap<String, Expr>,
    ) -> Vec<FieldAssignment> {
        class
            .fields
            .iter()
            .filter(|field| !field.is_static)
            .map(|field| {
                let value = if field.init.is_some() {
                    self.unlowered(
                        "declaration defaults combined with constructor initializers",
                        ctor.pos,
                    )
                } else {
                    values.remove(&field.name).unwrap_or_else(|| {
                        self.unlowered("a field missing its constructor initializer", ctor.pos)
                    })
                };
                FieldAssignment {
                    name: field.name.clone(),
                    value,
                }
            })
            .collect()
    }

    fn initialized_allocation(&self, class: &DartClass, fields: Vec<FieldAssignment>) -> Expr {
        if let Some(ctor) = self
            .project
            .and_then(|index| index.subclass_ctors.get(&class.name))
        {
            return Expr::Call {
                function: Box::new(Expr::Identifier(ctor.fn_name.clone())),
                arguments: fields.into_iter().map(|field| field.value).collect(),
                named_arguments: Vec::new(),
            };
        }
        Expr::TypeConstructor {
            name: class.name.clone(),
            type_args: Vec::new(),
            fields,
        }
    }
}

fn field_initializer(expr: &DartExpr) -> Option<(&str, &DartExpr)> {
    let DartExpr::Assign {
        target,
        op: None,
        value,
        ..
    } = expr
    else {
        return None;
    };
    let name = match target.as_ref() {
        DartExpr::Ident(name) => name,
        DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(name) if name == "this") => {
            field
        }
        _ => return None,
    };
    Some((name, value))
}

fn initializer_name(name: &str) -> String {
    format!("{name}.dartInitializer")
}
