//! Type checking: publish.
use std::sync::Arc;

use super::sites::{listed_apart, open_shared_places, read_apart};
use super::{
    dedupe_sites, erased_type_params, open_lambda_vars, resolve_aliases, resolve_named_positioned,
    resolve_op, resolve_positioned, type_name_to_type, Checker, HashMap, HashSet, Program, Type,
};

pub(super) fn resolved_signatures(
    checker: &mut Checker,
    resolve: fn(&mut crate::ctx::InferCtx, &Type) -> Type,
) -> HashMap<String, (Vec<Type>, Type)> {
    checker
        .fn_sigs
        .iter()
        .map(|(name, (params, ret))| {
            let params = params
                .iter()
                .map(|ty| resolve(&mut checker.ctx, ty))
                .collect();
            (name.clone(), (params, resolve(&mut checker.ctx, ret)))
        })
        .collect()
}

/// Runtime site tables keep field layouts after the effect proof has retained
/// and checked the complete nominal instance, including phantom parameters.
pub(super) fn runtime_site_type(ctx: &crate::ctx::InferCtx, ty: &Type) -> Type {
    match ty {
        Type::Con { name, args } if !args.is_empty() => runtime_record(ctx, name, args),
        Type::Fun { params, ret } => Type::fun(
            params.iter().map(|ty| runtime_site_type(ctx, ty)).collect(),
            runtime_site_type(ctx, ret),
        ),
        _ => ty.clone(),
    }
}

fn runtime_record(ctx: &crate::ctx::InferCtx, name: &str, args: &[Type]) -> Type {
    ctx.record_fields(name, args).map_or_else(
        || {
            Type::con(
                name.to_owned(),
                args.iter().map(|ty| runtime_site_type(ctx, ty)).collect(),
            )
        },
        |fields| Type::Record {
            name: name.to_owned(),
            fields,
        },
    )
}

/// The erased view of every effect: each declared type parameter resolves to a
/// type variable, which the backend lowers to its uniform boxed representation
/// — one operation ABI per program regardless of how many instantiations
/// exist. Implements [EFFECTS-GENERIC-RUNTIME].
pub(super) fn publish_effects(
    checker: &Checker,
) -> HashMap<String, HashMap<String, crate::info::OpType>> {
    checker
        .effects
        .iter()
        .map(|(name, info)| {
            let pmap = erased_type_params(&info.type_params);
            (name.clone(), Checker::instantiate_ops(info, &pmap))
        })
        .collect()
}
/// Capability sites for the backend: position → the capability's effect.
/// Implements [EFFECTS-INSTANCE].
fn published_capabilities(checker: &Checker) -> HashMap<(u32, u32), String> {
    checker
        .capability_sites
        .iter()
        .map(|(position, effect, _)| ((position.line, position.column), effect.clone()))
        .collect()
}

/// Runtime layouts for file-level bindings shared across functions.
fn published_top_level_lets(
    checker: &Checker,
    uses: &crate::mentions::Mentions,
) -> HashMap<crate::info::TopLevelLetKey, Type> {
    checker
        .top_level_let_tys
        .iter()
        .map(|(key, ty)| {
            let resolved = uses.of_value(&checker.ctx.apply(ty));
            (key.clone(), runtime_site_type(&checker.ctx, &resolved))
        })
        .collect()
}

fn publish_handlers(checker: &mut Checker) -> HashMap<(u32, u32), crate::info::HandlerSite> {
    dedupe_sites(checker.handler_tys.iter().map(|(pos, raw)| {
        let mut site = raw.clone();
        for ty in crate::info::Typed::types_mut(&mut site) {
            *ty = checker.ctx.apply(ty);
        }
        ((pos.line, pos.column), site)
    }))
}

fn publish_performs(checker: &mut Checker) -> HashMap<(u32, u32), crate::info::PerformSite> {
    let ctx = &mut checker.ctx;
    dedupe_sites(checker.perform_tys.iter().map(|(pos, op, args)| {
        let site = crate::info::PerformSite {
            op: resolve_op(ctx, op),
            effect_args: args.iter().map(|t| ctx.apply(t)).collect(),
        };
        ((pos.line, pos.column), site)
    }))
}

/// Where a `match` arm names what a `Result` failed with, and that name.
fn published_failure_binders(checker: &Checker) -> HashSet<((u32, u32), String)> {
    let is_result = |ty: &Type| checker.ctx.apply(ty).is_named(crate::ty::names::RESULT);
    checker
        .failure_binders
        .iter()
        .filter(|(_, _, ty)| is_result(ty))
        .map(|(at, name, _)| ((at.line, at.column), name.clone()))
        .collect()
}

pub(super) fn publish_program(
    program: &Program,
    mut checker: Checker,
    applications: bool,
) -> crate::info::ProgramTypes {
    use crate::info::ProgramTypes;
    let (call_bindings, uses) = if applications {
        crate::applications::collect(program, &mut checker)
    } else {
        Default::default()
    };

    let functions = resolved_signatures(&mut checker, |ctx, ty| ctx.apply(ty));
    let ctors = publish_ctors(&checker);
    let unions = checker.union_variants.clone();
    let effects = publish_effects(&checker);
    let mut lambdas = resolve_positioned(&mut checker.ctx, &checker.lambda_tys);
    let mut lets = resolve_named_positioned(&mut checker.ctx, &checker.let_tys);
    let mut lists = resolve_positioned(&mut checker.ctx, &checker.list_tys);
    let handler_sites: HashSet<_> = checker
        .handler_tys
        .iter()
        .map(|(position, _)| (position.line, position.column))
        .collect();
    let lambda_candidates = open_lambda_vars(&lambdas, &handler_sites, &mut checker.ctx);
    resolve_aliases(
        &lambda_candidates,
        &mut [&mut lambdas, &mut lets, &mut lists],
        &checker.instantiations,
        &mut checker.ctx,
    );
    let source_lets = Arc::new(lets.clone());
    for ty in lets.values_mut() {
        *ty = uses.of_value(ty);
    }
    for table in [&mut lambdas, &mut lets, &mut lists] {
        for ty in table.values_mut() {
            *ty = runtime_site_type(&checker.ctx, ty);
        }
    }
    open_shared_places(
        &mut checker.ctx,
        &checker.lambda_tys,
        read_apart,
        &mut lambdas,
    );
    open_shared_places(
        &mut checker.ctx,
        &checker.list_tys,
        listed_apart,
        &mut lists,
    );
    let performs = publish_performs(&mut checker);
    let handler_ops = publish_handlers(&mut checker);
    ProgramTypes {
        implicit_failures: std::mem::take(&mut checker.implicit_failures).into(),
        failure_binders: Arc::new(published_failure_binders(&checker)),
        obligations: Arc::new(publish_obligations(&mut checker)),
        methods: crate::methods::collect(program, &checker.methods).into(),
        resolved_deferred_methods: crate::methods::collect_resolved(
            program,
            &checker.resolved_deferred_methods,
        )
        .into(),
        functions: functions.into(),
        signal_queries: checker.signal_queries.clone().into(),
        function_effects: checker.function_effects.clone().into(),
        ctors: ctors.into(),
        unions: unions.into(),
        effects: effects.into(),
        lambdas,
        lets,
        top_level_lets: published_top_level_lets(&checker, &uses).into(),
        source_lets,
        binders: Arc::new(checker.binder_tys.resolved(|ty| checker.ctx.apply(ty))),
        lists,
        arms: resolve_positioned(&mut checker.ctx, &checker.arm_tys),
        performs: performs.into(),
        handler_ops: handler_ops.into(),
        capabilities: published_capabilities(&checker).into(),
        call_bindings: Arc::new(call_bindings),
        applications: publish_applications(&mut checker).among(uses),
        declared_params: checker
            .fn_typarams
            .iter()
            .map(|(name, bindings)| {
                (
                    name.clone(),
                    bindings
                        .iter()
                        .map(|(name, ty)| (name.clone(), checker.ctx.apply(ty)))
                        .collect(),
                )
            })
            .collect::<HashMap<_, _>>()
            .into(),
    }
}
/// The types that each explicit application writes.
fn publish_applications(checker: &mut Checker) -> crate::SiteApplications {
    let ctx = &mut checker.ctx;
    checker
        .application_tys
        .iter()
        .map(|(position, bindings)| {
            let types = bindings.iter().map(|(var, ty)| (*var, ctx.apply(ty)));
            ((position.line, position.column), types.collect())
        })
        .collect()
}

pub(super) fn publish_obligations(checker: &mut Checker) -> HashMap<String, Vec<(String, Type)>> {
    checker
        .scheme_obligations
        .iter()
        .map(|(owner, obligations)| {
            let resolved = obligations
                .iter()
                .map(|(name, ty)| (name.clone(), checker.ctx.apply(ty)))
                .collect();
            (owner.clone(), resolved)
        })
        .collect()
}
/// Publish constructor fields using the common erased binder numbering.
pub(super) fn publish_ctors(checker: &Checker) -> HashMap<String, crate::info::CtorLayout> {
    use crate::info::CtorLayout;
    checker
        .ctors
        .iter()
        .map(|(name, info)| {
            // A declared type parameter resolves to a type variable — the
            // backend lowers a variable to its uniform boxed representation,
            // which is exactly the generic-payload rule.
            let pmap = erased_type_params(&info.type_params);
            let fields = info
                .fields
                .iter()
                .map(|(f, written)| (f.clone(), type_name_to_type(written, &pmap)))
                .collect();
            (
                name.clone(),
                CtorLayout {
                    owner: info.owner.clone(),
                    owner_is_record: info.owner_is_record,
                    type_params: info.type_params.clone(),
                    fields,
                },
            )
        })
        .collect()
}
