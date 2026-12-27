//! A name declared twice where one is meant: a field of a record or a variant, a variant of a union, an
//! operation of an effect, a type or an effect.
//!
//! The checker keeps declarations in maps, where the last of two wins, and codegen reads the first slot it finds. With
//! two types under one name the two disagree about what the slot holds, so no such declaration may reach codegen.
//! Implements [TYPE-NAMES-ONCE].

use crate::convert::{record_fields, type_expr_to_type, type_name_to_type};
use crate::{Type, TypeError};
use osprey_ast::{AstVisitor, Expr, Parameter, Position, Program, Stmt, TypeExpr, TypeVariant};
use std::collections::{HashMap, HashSet};

/// The first name that stands in `names` twice.
pub(crate) fn repeated<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = HashSet::new();
    names.into_iter().find(|name| !seen.insert(*name))
}

/// An error for each declaration in `program` that uses a name twice.
pub(crate) fn check(program: &Program) -> Vec<TypeError> {
    let mut found = Repeats::default();
    found.declarations(&program.statements);
    osprey_ast::walk_program(program, &mut found);
    found.errors
}

#[derive(Default)]
struct Repeats {
    errors: Vec<TypeError>,
    /// Where the statement being read stands.
    position: Option<Position>,
}

impl Repeats {
    fn report(&mut self, message: String, position: Option<Position>) {
        self.errors.push(TypeError::new(message).with_pos(position));
    }

    /// Two types or two effects of one name. A program may use a name that the prelude has.
    fn declarations(&mut self, statements: &[Stmt]) {
        let mut seen = HashSet::new();
        for statement in statements {
            let (kind, name, position) = match statement {
                Stmt::Type { name, position, .. } => ("type", name, *position),
                Stmt::Effect { name, position, .. } => ("effect", name, *position),
                _ => continue,
            };
            let in_program = position.is_none_or(|p| !crate::prelude::is_prelude_line(p.line));
            if in_program && !seen.insert((kind, name)) {
                let message = format!(
                    "The {kind} `{name}` is declared more than once. Remove one declaration, or give it another name."
                );
                self.report(message, position);
            }
        }
    }

    fn variants(&mut self, owner: &str, variants: &[TypeVariant]) {
        if let Some(name) = repeated(variants.iter().map(|variant| variant.name.as_str())) {
            let message = format!(
                "The type `{owner}` declares variant `{name}` more than once. Remove one, or give it another name."
            );
            self.report(message, self.position);
        }
        for variant in variants {
            if let Some(name) = repeated(variant.fields.iter().map(|field| field.name.as_str())) {
                let owner = &variant.name;
                let message = format!(
                    "`{owner}` declares field `{name}` more than once. Remove one, or give it another name."
                );
                self.report(message, self.position);
            }
            for field in &variant.fields {
                self.written(&type_name_to_type(&field.ty, &HashMap::new()), None);
            }
        }
    }

    fn annotation(&mut self, annotation: Option<&TypeExpr>) {
        if let Some(written) = annotation {
            let ty = type_expr_to_type(written, &HashMap::new());
            self.written(&ty, written.position);
        }
    }

    fn signature(&mut self, parameters: &[Parameter], answer: Option<&TypeExpr>) {
        for parameter in parameters {
            self.annotation(parameter.ty.as_ref());
        }
        self.annotation(answer);
    }

    /// Looks through `ty` for a record type that `convert` refused because a field stands in it twice.
    fn written(&mut self, ty: &Type, position: Option<Position>) {
        match ty {
            Type::Con { name, args } => {
                let fields = record_fields(name).unwrap_or_default();
                if let Some(field) = repeated(fields.iter().map(|(field, _)| field.as_str())) {
                    let message = format!(
                        "The record type `{name}` declares field `{field}` more than once. Remove one, or give it another name."
                    );
                    self.report(message, position.or(self.position));
                }
                for arg in args {
                    self.written(arg, position);
                }
            }
            Type::Fun { params, ret } => {
                let parts = params.iter().chain(std::iter::once(ret.as_ref()));
                parts.for_each(|part| self.written(part, position));
            }
            Type::Record { fields, .. } => {
                for field in fields.values() {
                    self.written(field, position);
                }
            }
            _ => {}
        }
    }
}

impl AstVisitor for Repeats {
    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let { ty, position, .. } => {
                self.position = *position;
                self.annotation(ty.as_ref());
            }
            Stmt::Function {
                parameters,
                return_type,
                position,
                ..
            } => {
                self.position = *position;
                self.signature(parameters, return_type.as_ref());
            }
            Stmt::Extern {
                parameters,
                return_type,
                position,
                ..
            } => {
                self.position = *position;
                for parameter in parameters {
                    self.annotation(Some(&parameter.ty));
                }
                self.annotation(return_type.as_ref());
            }
            Stmt::Type {
                name,
                variants,
                alias,
                position,
                ..
            } => {
                self.position = *position;
                self.variants(name, variants);
                self.annotation(alias.as_ref());
            }
            Stmt::Effect {
                name,
                operations,
                position,
                ..
            } => {
                if let Some(twice) = repeated(operations.iter().map(|op| op.name.as_str())) {
                    let message = format!(
                        "The effect `{name}` declares operation `{twice}` more than once. Remove one, or give it another name."
                    );
                    self.report(message, *position);
                }
                for operation in operations {
                    self.position = operation.position.or(*position);
                    self.written(&type_name_to_type(&operation.ty, &HashMap::new()), None);
                }
            }
            _ => {}
        }
    }

    fn expression(&mut self, expression: &Expr) {
        match expression {
            Expr::Lambda {
                parameters,
                return_type,
                position,
                ..
            } => {
                self.position = position.or(self.position);
                self.signature(parameters, return_type.as_ref());
            }
            Expr::TypeApply { type_args, .. } | Expr::TypeConstructor { type_args, .. } => {
                for argument in type_args {
                    self.annotation(Some(argument));
                }
            }
            _ => {}
        }
    }
}
