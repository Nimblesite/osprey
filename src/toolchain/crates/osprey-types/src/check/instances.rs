//! Type checking: instances.
use super::{
    collect_site_candidates, dedupe_sites, display_effect_arguments, effect_keys, effect_type_key,
    push_site_candidate, resolved_binders, resolved_declared_rows, resolved_effect_keys,
    type_is_resolved, Checker, HashMap, HashSet, Type, VarId,
};

/// Compose call substitutions through aliases before specializing effects.
pub(super) fn resolved_instantiations(
    checker: &mut Checker,
) -> HashMap<usize, HashMap<VarId, Type>> {
    let substitutions: HashMap<_, HashMap<_, _>> = checker
        .instantiations
        .iter()
        .map(|(site, bindings)| {
            (
                *site,
                bindings
                    .iter()
                    .map(|(var, ty)| (*var, checker.ctx.apply(ty)))
                    .collect(),
            )
        })
        .collect();
    let mentions = crate::applications::Mentions::of(&substitutions, &checker.let_vars);
    substitutions
        .iter()
        .map(|(site, bindings)| (*site, crate::applications::expanded(bindings, &mentions)))
        .collect()
}
/// Preserve open as well as closed argument types for handler refinement.
pub(super) fn resolved_effect_arguments(checker: &mut Checker) -> Vec<Vec<Type>> {
    checker
        .perform_tys
        .clone()
        .into_iter()
        .map(|(_, _, args)| {
            args.iter()
                .map(|arg| checker.ctx.apply(arg))
                .collect::<Vec<_>>()
        })
        .collect()
}
fn collect_argument_types(
    checker: &mut Checker,
    substitutions: &HashMap<usize, HashMap<VarId, Type>>,
) -> HashMap<Vec<String>, Vec<Type>> {
    let mut argument_types: HashMap<_, _> = resolved_effect_arguments(checker)
        .into_iter()
        .map(|args| (resolved_effect_keys(checker, &args), args))
        .collect();
    // Only effect arguments that still contain a type variable can change under a
    // call-site instantiation; closed and 0-arg effects are already in `argument_types`.
    let open_arguments: Vec<Vec<Type>> = argument_types
        .values()
        .filter(|args| !args.iter().all(type_is_resolved))
        .cloned()
        .collect();
    if !open_arguments.is_empty() {
        for bindings in substitutions.values() {
            for args in &open_arguments {
                let substituted: Vec<_> = args
                    .iter()
                    .map(|arg| crate::env::subst_vars(arg, bindings))
                    .collect();
                let key = resolved_effect_keys(checker, &substituted);
                let _ = argument_types.entry(key).or_insert(substituted);
            }
        }
    }
    argument_types
}

/// Publish the current inference solution for the closed-program effect proof.
pub(super) fn effect_instances(checker: &mut Checker) -> crate::effect_rows::Instances {
    let substitutions = resolved_instantiations(checker);
    let argument_types = collect_argument_types(checker, &substitutions);
    let perform_tys = checker.perform_tys.clone();
    let perform_actual_tys = checker.perform_actual_tys.clone();
    let handler_tys = checker.handler_tys.clone();
    let scoped_performs =
        collect_site_candidates(perform_tys.into_iter().map(|(position, _, arguments)| {
            (
                (position.line, position.column),
                resolved_effect_keys(checker, &arguments),
            )
        }));
    let mut actual_performs = HashMap::new();
    let mut unresolved_actual_sites = HashSet::new();
    for (position, arguments) in perform_actual_tys {
        let key = (position.line, position.column);
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| checker.ctx.apply(argument))
            .collect();
        if arguments.iter().all(type_is_resolved) {
            push_site_candidate(
                &mut actual_performs,
                key,
                effect_keys(&checker.ctx, &arguments),
            );
        } else {
            let _ = unresolved_actual_sites.insert(key);
        }
    }
    let mut performs = scoped_performs;
    for (key, candidates) in actual_performs {
        if unresolved_actual_sites.contains(&key) {
            for candidate in candidates {
                push_site_candidate(&mut performs, key, candidate);
            }
        } else {
            drop(performs.insert(key, candidates));
        }
    }
    let declared_rows = resolved_declared_rows(checker);
    let mut instances = crate::effect_rows::Instances {
        signatures: super::publish::resolved_signatures(checker, crate::ctx::InferCtx::expose),
        expression_types: resolved_expression_types(checker).into(),
        data_types: crate::effect_rows::data_types(&checker.ctors),
        methods: checker.methods.clone(),
        non_callable_call_error: checker
            .errors
            .iter()
            .any(|error| error.message.contains(crate::error::NOT_CALLABLE)),
        performs,
        handlers: dedupe_sites(handler_tys.into_iter().map(|(position, site)| {
            (
                (position.line, position.column),
                resolved_effect_keys(checker, &site.effect_args),
            )
        })),
        declared_rows,
        display_arguments: display_effect_arguments(checker, &argument_types),
        argument_types,
        instantiation_types: substitutions.clone(),
        instantiations: substitutions
            .into_iter()
            .map(|(site, bindings)| {
                (
                    site,
                    bindings
                        .into_iter()
                        .map(|(var, ty)| {
                            (
                                Type::Var(var).to_string(),
                                effect_type_key(&checker.ctx, &ty),
                            )
                        })
                        .collect(),
                )
            })
            .collect(),
        binders: resolved_binders(checker),
        ..Default::default()
    };
    tag_capabilities(checker, &mut instances);
    instances
}

/// A capability site's identity is part of its effect identity: append it to
/// the published arguments, so only that capability's handlers discharge its
/// requests, and record the effect each capability name stands for.
/// Implements [EFFECTS-INSTANCE].
fn tag_capabilities(checker: &Checker, instances: &mut crate::effect_rows::Instances) {
    for (position, effect, identity) in &checker.capability_sites {
        // Rendered under the final substitution: a capability parameter's
        // identity is a variable that unification may since have renamed.
        let identity = effect_type_key(&checker.ctx, &checker.ctx.apply(identity));
        let key = (position.line, position.column);
        for candidate in instances.performs.get_mut(&key).into_iter().flatten() {
            candidate.push(identity.clone());
        }
        if let Some(arguments) = instances.handlers.get_mut(&key) {
            arguments.push(identity.clone());
        }
        drop(instances.capabilities.insert(key, effect.clone()));
    }
}
/// Every inferred expression type under the final substitution, so the effect
/// proof can tell an `int` operator site from a `float` one.
/// Implements [ARITH-EFFECT-DISCHARGE].
pub(super) fn resolved_expression_types(
    checker: &mut Checker,
) -> osprey_ast::fast_hash::FastMap<usize, Type> {
    checker
        .expression_types
        .iter()
        .flatten()
        .map(|(site, ty)| (*site, checker.ctx.apply(ty)))
        .collect()
}
