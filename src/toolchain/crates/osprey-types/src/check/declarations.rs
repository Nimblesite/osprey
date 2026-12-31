//! Type checking: declarations.
use super::{
    parse_fn_sig, type_name_to_type, Checker, CtorInfo, EffectInfo, EffectOperation, EffectRef,
    EffectScope, HashMap, Position, Type, TypeError, TypeParam, TypeVariant,
};
use crate::ty::names;

/// An `abort` operation that declares a result other than `never`: the arm's
/// value answers the whole region, so the `perform` has no result to give.
/// Implements [MULTI-DECL-ABORT-RESULT].
fn abort_result_error(effect: &str, operation: &EffectOperation) -> Option<String> {
    if operation.declared_multiplicity != Some(osprey_ast::Multiplicity::Abort) {
        return None;
    }
    let Type::Fun { ret, .. } = type_name_to_type(&operation.ty, &HashMap::new()) else {
        return None;
    };
    (!ret.is_named(names::NEVER)).then(|| {
        format!(
            "Operation `{effect}.{}` is declared `abort`, so it never returns, but its result type is `{ret}`. Declare its result `never`.",
            operation.name
        )
    })
}

/// The first `Fiber` or `Channel` in `ty` written with no element type. Codegen
/// needs that type at `await` and `recv`; a bare `Map` or `List` field does not.
fn bare_handle(ty: &Type) -> Option<&str> {
    match ty {
        Type::Con { name, args } if args.is_empty() => [names::FIBER, names::CHANNEL]
            .contains(&name.as_str())
            .then_some(name.as_str()),
        Type::Con { args, .. } => args.iter().find_map(bare_handle),
        Type::Fun { params, ret } => params
            .iter()
            .chain(std::iter::once(ret.as_ref()))
            .find_map(bare_handle),
        _ => None,
    }
}

/// Record one supplied effect argument, in written order, and bind it to the
/// declaration's parameter.
fn bind_effect_argument(
    resolved: Type,
    parameter: &str,
    args: &mut Vec<Type>,
    bindings: &mut HashMap<String, Type>,
) {
    args.push(resolved.clone());
    drop(bindings.insert(parameter.to_owned(), resolved));
}

impl Checker {
    /// A program cannot declare compiler-constructed error types: the backend
    /// builds them at their own layout. Implements [BUILTIN-LIST-GET] and
    /// [ARITH-EFFECT-OPS].
    pub(super) fn reject_builtin_type(
        &mut self,
        name: &str,
        variants: &[TypeVariant],
        position: Option<Position>,
    ) {
        let in_program = position.is_none_or(|p| !crate::prelude::is_prelude_line(p.line));
        if !in_program {
            return;
        }
        let builtins = [
            (names::INDEX_OUT_OF_BOUNDS, "list-read error"),
            (names::ARITH_FAULT, "arithmetic fault"),
            (names::ARITH_KIND, "arithmetic fault kind"),
        ];
        for (builtin, role) in builtins {
            if name == builtin || variants.iter().any(|v| v.name == builtin) {
                self.record_err(
                    TypeError::new(format!("`{builtin}` is the built-in {role} type")),
                    position,
                );
            }
        }
    }

    /// Registers constructor fields before body inference, including fields
    /// that refer to their own or another declared union [TYPE-UNION-REC].
    pub(super) fn collect_type(
        &mut self,
        name: &str,
        type_params: &[TypeParam],
        variants: &[TypeVariant],
        position: Option<Position>,
    ) {
        let is_record = match variants.first() {
            Some(first) => variants.len() == 1 && first.name == name,
            None => false,
        };
        if !is_record {
            drop(self.union_variants.insert(
                name.to_string(),
                variants.iter().map(|v| v.name.clone()).collect(),
            ));
        }
        let param_names: Vec<String> = type_params.iter().map(|p| p.name.clone()).collect();
        for v in variants {
            let fields: Vec<(String, String)> = v
                .fields
                .iter()
                .map(|f| (f.name.clone(), f.ty.clone()))
                .collect();
            if is_record {
                self.ctx
                    .set_record(name.to_owned(), param_names.clone(), fields.clone());
            }
            drop(self.ctors.insert(
                v.name.clone(),
                CtorInfo {
                    owner: name.to_string(),
                    owner_is_record: is_record,
                    type_params: param_names.clone(),
                    fields,
                },
            ));
        }
        self.capability_carriers.borrow_mut().clear();
        for e in crate::variance::validate_type_decl(&self.ctx, name, type_params, variants) {
            self.record_err(e, position);
        }
        self.reject_bare_fields(name, variants, position);
    }

    /// A field typed with a bare `Fiber` or `Channel` names no element type,
    /// which no later use can supply: the check passed it and codegen refused
    /// the program at `await`/`recv` (#340). Implements [TYPE-GENERICS-FIELD-BARE].
    fn reject_bare_fields(
        &mut self,
        owner: &str,
        variants: &[TypeVariant],
        position: Option<Position>,
    ) {
        for field in variants.iter().flat_map(|variant| &variant.fields) {
            let ty = type_name_to_type(&field.ty, &HashMap::new());
            if let Some(bare) = bare_handle(&ty) {
                let message = format!(
                    "The field `{}` of `{owner}` is a `{bare}` with no element type. Write the element type, as in `{bare}<int>`, or make `{owner}` generic.",
                    field.name
                );
                self.record_err(TypeError::new(message), position);
            }
        }
    }

    pub(super) fn collect_effect(
        &mut self,
        stage: osprey_ast::Stage,
        name: &str,
        type_params: &[TypeParam],
        operations: &[EffectOperation],
        position: Option<Position>,
    ) {
        if name == osprey_ast::ARITH_EFFECT {
            self.record_err(
                TypeError::new("`Arith` is a built-in effect and cannot be declared again. Remove this declaration, or give your effect another name."),
                position,
            );
            return;
        }
        drop(
            self.effects.insert(
                name.to_string(),
                EffectInfo {
                    type_params: type_params.iter().map(|p| p.name.clone()).collect(),
                    ops: operations
                        .iter()
                        .map(|op| (op.name.clone(), op.ty.clone(), op.mode))
                        .collect(),
                },
            ),
        );
        for e in crate::variance::validate_effect_decl(&self.ctx, name, type_params, operations) {
            self.record_err(e, position);
        }
        self.check_modifiers(name, stage, operations, position);
    }

    /// Reports every rule that the modifiers of `operations` break. Implements [MULTI-DECL].
    fn check_modifiers(
        &mut self,
        name: &str,
        stage: osprey_ast::Stage,
        operations: &[EffectOperation],
        position: Option<Position>,
    ) {
        for operation in operations {
            let mut messages = operation.modifier_errors(name, stage);
            if messages.is_empty() {
                messages.extend(abort_result_error(name, operation));
            }
            for message in messages {
                self.record_err(TypeError::new(message), operation.position.or(position));
            }
        }
    }

    /// Instantiate an effect's operations at fresh type arguments — one
    /// instance per handle site / unresolved perform. Returns `None` for an
    /// undeclared effect. Implements [EFFECTS-GENERIC-INSTANTIATION].
    pub(crate) fn effect_instance_ops(
        &mut self,
        effect: &str,
    ) -> Option<(Vec<Type>, HashMap<String, crate::info::OpType>)> {
        let info = self
            .effects
            .get(osprey_ast::effect_name::base(effect))?
            .clone();
        let mut pmap = HashMap::new();
        let mut args = Vec::new();
        let written = match type_name_to_type(effect, &HashMap::new()) {
            Type::Con { args, .. } => args,
            _ => Vec::new(),
        };
        for (index, p) in info.type_params.iter().enumerate() {
            let v = written
                .get(index)
                .cloned()
                .unwrap_or_else(|| self.ctx.fresh());
            bind_effect_argument(self.resolve_effect_argument(v), p, &mut args, &mut pmap);
        }
        Some((args, Self::instantiate_ops(&info, &pmap)))
    }

    /// A written `Echo<Point>` and an inferred `Echo` fed a `Point` value
    /// identify the same operation. Resolve non-generic records to their
    /// named field shape, while generic records retain every argument:
    /// phantom parameters can govern a field's effect contract even when
    /// they do not occur in its runtime fields. [EFFECTS-FIELD-ROWS]
    pub(super) fn resolve_effect_argument(&mut self, ty: Type) -> Type {
        match ty {
            Type::Con { name, args } => {
                let args: Vec<_> = args
                    .into_iter()
                    .map(|argument| self.resolve_effect_argument(argument))
                    .collect();
                if let Some(fields) = args
                    .is_empty()
                    .then(|| self.ctx.record_fields(&name, &args))
                    .flatten()
                {
                    Type::Record { name, fields }
                } else {
                    Type::Con { name, args }
                }
            }
            Type::Fun { params, ret } => Type::Fun {
                params: params
                    .into_iter()
                    .map(|parameter| self.resolve_effect_argument(parameter))
                    .collect(),
                ret: Box::new(self.resolve_effect_argument(*ret)),
            },
            other => other,
        }
    }

    /// Instantiate an effect at an effect-row entry's declared type arguments
    /// (`!State<int>`), resolving each argument against the enclosing
    /// function's type parameters. An omitted argument list is inferred; a
    /// written list must supply exactly the declared number of arguments.
    /// Implements [EFFECTS-GENERIC-ROWS].
    pub(super) fn effect_row_scope(
        &mut self,
        row: &EffectRef,
        fn_typarams: &HashMap<String, Type>,
        position: Option<Position>,
    ) -> Option<EffectScope> {
        let info = self.effects.get(&row.name)?.clone();
        if !row.type_args.is_empty() && row.type_args.len() != info.type_params.len() {
            self.errors.push(
                TypeError::type_arguments(
                    "effect",
                    &row.name,
                    info.type_params.len(),
                    row.type_args.len(),
                )
                .with_pos(position),
            );
        }
        let mut pmap = HashMap::new();
        let mut args = Vec::new();
        for (i, p) in info.type_params.iter().enumerate() {
            let t = match row.type_args.get(i) {
                Some(te) => self.written_type_argument(te, fn_typarams, position),
                None => self.ctx.fresh(),
            };
            bind_effect_argument(self.resolve_effect_argument(t), p, &mut args, &mut pmap);
        }
        Some(EffectScope {
            name: row.name.clone(),
            args,
            ops: Self::instantiate_ops(&info, &pmap),
        })
    }

    /// Parse an effect's raw operation signatures against an instantiation of
    /// its type parameters.
    pub(crate) fn instantiate_ops(
        info: &EffectInfo,
        pmap: &HashMap<String, Type>,
    ) -> HashMap<String, crate::info::OpType> {
        info.ops
            .iter()
            .map(|(op_name, sig, mode)| {
                let (params, ret) = parse_fn_sig(sig, pmap);
                (
                    op_name.clone(),
                    crate::info::OpType {
                        params,
                        ret,
                        mode: *mode,
                    },
                )
            })
            .collect()
    }
}
