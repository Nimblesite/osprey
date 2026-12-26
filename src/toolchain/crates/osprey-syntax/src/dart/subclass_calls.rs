//! A call that builds an object of a class with others above it
//! ([FLAVOR-DART-SUBCLASS]): `Dog(…)` runs `Dog_new`, which takes every field,
//! those of the classes above it included, in one order.
use super::ast::{DartArg, DartExpr, DartType};
use super::generic_hierarchy::patch_type;
use super::hierarchy::{ProjectIndex, SubclassCtor};
use super::lower::Lowerer;
use super::super_values::Constructed;
use osprey_ast::{Expr, Position};
use std::collections::BTreeMap;

type FieldTypes = BTreeMap<String, DartType>;

/// The type of each field of `name<type_args>`.
fn applied_field_types(index: &ProjectIndex, name: &str, type_args: &[DartType]) -> FieldTypes {
    let class = index.classes.get(name).map(|(_, class)| class);
    let apply = |ty: DartType| match class {
        Some(class) if !type_args.is_empty() => {
            let applied = DartType::Named {
                name: name.to_owned(),
                args: type_args.to_vec(),
                pos: class.pos,
            };
            patch_type(&ty, class, &applied, &[])
        }
        _ => ty,
    };
    let fields = index.inherited_fields(name).into_iter();
    fields
        .filter_map(|field| Some((field.name, apply(field.ty?))))
        .collect()
}

impl Lowerer<'_> {
    /// Lower a constructor call to a cross-file subclass (`Dog(...)` -> `Dog_new(...)`).
    pub(super) fn lower_subclass_ctor_call(
        &mut self,
        name: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let index = self.project?;
        let ctor = index.subclass_ctors.get(name)?;
        if let Some(refused) = self.refuse_subclass_body(name, pos) {
            return Some(refused);
        }
        let types = applied_field_types(index, name, type_args);
        let built = if index.constructor_computes(name) {
            self.computed_subclass_fields(name, type_args, args, pos)?
        } else {
            self.passed_subclass_fields(ctor, args, &types)
        };
        let mut by_name: BTreeMap<String, Expr> = BTreeMap::new();
        for field in built.fields {
            drop(by_name.insert(field.name, field.value));
        }
        let mut ordered: Vec<Expr> = Vec::with_capacity(ctor.param_order.len());
        for field in &ctor.param_order {
            let value = by_name.remove(field);
            ordered
                .push(value.unwrap_or_else(|| self.omitted_field_default(types.get(field), pos)));
        }
        ordered.extend(self.witness_values(name, type_args, &mut by_name, pos));
        let call = Expr::Call {
            function: Box::new(self.subclass_constructor(ctor, type_args, pos)),
            arguments: ordered,
            named_arguments: Vec::new(),
        };
        Some(super::lower_expr::finish_block(built.ran, Some(call), pos))
    }

    /// Each argument under the name of its parameter, where every parameter of
    /// the constructor is a field.
    fn passed_subclass_fields(
        &mut self,
        ctor: &SubclassCtor,
        args: &[DartArg],
        types: &FieldTypes,
    ) -> Constructed {
        let mut built = Constructed::default();
        let mut at = 0;
        for arg in args {
            let field = super::lower_forms::arg_key(arg, &ctor.positional, &mut at);
            let value = self.lower_typed_value(&arg.value, types.get(&field));
            built.set(&field, value);
        }
        for (field, default) in &ctor.defaults {
            let ty = types.get(field);
            let unset = matches!(default, DartExpr::Null)
                && ty.is_some_and(|ty| !matches!(ty, DartType::Nullable(_)));
            if !unset && !built.has(field) {
                let value = self.lower_typed_value(default, ty);
                built.set(field, value);
            }
        }
        built
    }

    /// What the constructors of `name` and the classes above it compute, with
    /// the runtime type tests a factory hands on.
    fn computed_subclass_fields(
        &mut self,
        name: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Constructed> {
        let is_witness = super::receiver_witness::is_witness;
        let (witnesses, args): (Vec<_>, Vec<_>) = args.iter().cloned().partition(is_witness);
        let mut built = self.computed_fields(name, type_args, &args, pos)?;
        for witness in witnesses {
            let value = self.lower_expr(&witness.value);
            built.set(&witness.name.unwrap_or_default(), value);
        }
        Some(built)
    }

    fn witness_values(
        &mut self,
        name: &str,
        type_args: &[DartType],
        by_name: &mut BTreeMap<String, Expr>,
        pos: Position,
    ) -> Vec<Expr> {
        let targets = self
            .project
            .and_then(|index| index.receiver_witnesses.get(name));
        targets
            .and_then(|targets| {
                (0..targets.len())
                    .map(|slot| by_name.remove(&super::receiver_witness::witness_field(slot)))
                    .collect()
            })
            .unwrap_or_else(|| self.receiver_witness_arguments(name, type_args, pos))
    }

    fn subclass_constructor(
        &self,
        ctor: &SubclassCtor,
        type_args: &[DartType],
        pos: Position,
    ) -> Expr {
        let function = Expr::Identifier(ctor.fn_name.clone());
        if !ctor.generic_vtable || type_args.is_empty() {
            return function;
        }
        Expr::TypeApply {
            function: Box::new(function),
            type_args: type_args.iter().map(|ty| self.lower_type(ty)).collect(),
            position: Some(pos),
        }
    }

    fn omitted_field_default(&mut self, ty: Option<&DartType>, pos: Position) -> Expr {
        let Some(ty) = ty else {
            return super::nullable::null_expr();
        };
        match ty {
            DartType::Nullable(_) => super::nullable::null_expr(),
            DartType::Named { name, .. } => match name.as_str() {
                "int" => Expr::Integer(0),
                "double" | "num" => Expr::Float(0.0),
                "bool" => Expr::Bool(false),
                "String" | "Symbol" | "StackTrace" => Expr::Str(String::new()),
                "List" | "Iterable" | "Set" => Expr::List(Vec::new(), Some(pos)),
                "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => Expr::Map(Vec::new()),
                "void" => Expr::Block {
                    statements: Vec::new(),
                    value: None,
                    position: Some(pos),
                },
                _ => {
                    self.raises_null_check = true;
                    super::lower_forms::unfilled_call()
                }
            },
            DartType::Function { .. } => {
                self.raises_null_check = true;
                super::lower_forms::unfilled_call()
            }
        }
    }
}
