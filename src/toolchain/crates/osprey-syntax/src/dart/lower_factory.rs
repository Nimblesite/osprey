//! Dart factory forwarding onto the existing constructor call lowering.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartFn, DartFnBody, DartParam, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use crate::SyntaxError;
use osprey_ast::Stmt;

impl Lowerer<'_> {
    pub(super) fn lower_redirecting_factories(&mut self, class: &DartClass) -> Vec<Stmt> {
        class
            .constructors
            .iter()
            .filter(|ctor| ctor.redirect.is_some())
            .filter_map(|ctor| {
                match self
                    .project
                    .ok_or("factory has no project index")
                    .and_then(|index| redirecting_factory(index, class, ctor))
                {
                    Ok(function) => self.lower_function(&function, None),
                    Err(message) => {
                        self.errors.push(SyntaxError {
                            message: format!("Dart flavor: {message}"),
                            position: ctor.pos,
                        });
                        None
                    }
                }
            })
            .collect()
    }
}

fn redirecting_factory(
    index: &ProjectIndex,
    class: &DartClass,
    ctor: &DartCtor,
) -> Result<DartFn, &'static str> {
    let named = ctor
        .named
        .as_ref()
        .ok_or("unnamed redirecting factories are unsupported")?;
    let (body, params) = prepare_redirect(index, ctor)?;
    let type_args = class
        .type_params
        .iter()
        .map(|name| named_type(name, Vec::new(), ctor))
        .collect();
    Ok(DartFn {
        is_static: true,
        is_getter: false,
        is_setter: false,
        name: format!("{}_{named}", class.name),
        type_params: class.type_params.clone(),
        params,
        return_type: Some(named_type(&class.name, type_args, ctor)),
        body: Some(DartFnBody::Expr(body)),
        receiver_tests: Vec::new(),
        pos: ctor.pos,
        start: 0,
    })
}

pub(super) fn prepare_redirect(
    index: &ProjectIndex,
    ctor: &DartCtor,
) -> Result<(DartExpr, Vec<DartParam>), &'static str> {
    let Some((DartType::Named { name, args, .. }, member)) = ctor.redirect.as_ref() else {
        return Err("a redirecting factory requires a named target type");
    };
    let (name, member) = decode_target(index, name, member.as_deref())?;
    let target = target_parameters(index, name, member)?;
    let (arguments, params) = redirect_arguments(&ctor.params, target)?;
    let callee = DartExpr::Ident(name.to_owned());
    let callee = if let Some(member) = member {
        DartExpr::Field {
            target: Box::new(callee),
            field: member.to_owned(),
        }
    } else {
        callee
    };
    Ok((
        DartExpr::Call {
            callee: Box::new(callee),
            type_args: args.clone(),
            args: arguments,
            pos: ctor.pos,
        },
        params,
    ))
}

fn target_parameters<'a>(
    index: &'a ProjectIndex,
    name: &str,
    member: Option<&str>,
) -> Result<&'a [DartParam], &'static str> {
    let (_, class) = index
        .classes
        .get(name)
        .ok_or("redirecting factory target class was not found")?;
    match class
        .constructors
        .iter()
        .find(|ctor| ctor.named.as_deref() == member)
    {
        Some(ctor) if ctor.redirect.is_some() => Err("redirecting factory chains are unsupported"),
        Some(ctor) => Ok(&ctor.params),
        None if member.is_none() && class.constructors.is_empty() => Ok(&[]),
        None => Err("redirecting factory target constructor was not found"),
    }
}

fn redirect_arguments(
    source: &[DartParam],
    target: &[DartParam],
) -> Result<(Vec<DartArg>, Vec<DartParam>), &'static str> {
    let mut positions = target.iter().filter(|p| !p.is_named);
    let mut params = source.to_vec();
    let mut arguments = Vec::with_capacity(params.len());
    for param in &mut params {
        let target_param = if param.is_named {
            target
                .iter()
                .find(|p| p.is_named && p.argument_label() == param.argument_label())
        } else {
            positions.next()
        };
        let target_param = target_param
            .ok_or("redirecting factory parameters do not match the target constructor")?;
        param.default = inherited_default(param, target_param)?;
        arguments.push(DartArg {
            name: param.is_named.then(|| target_param.name.clone()),
            value: DartExpr::Ident(param.name.clone()),
        });
    }
    if positions.any(|p| !p.is_optional) || missing_named(source, target) {
        return Err("redirecting factory parameters do not match the target constructor");
    }
    Ok((arguments, params))
}

fn missing_named(source: &[DartParam], target: &[DartParam]) -> bool {
    target
        .iter()
        .filter(|p| p.is_named && !p.is_optional)
        .any(|p| {
            !source
                .iter()
                .any(|arg| arg.is_named && arg.argument_label() == p.argument_label())
        })
}

fn inherited_default(
    source: &DartParam,
    target: &DartParam,
) -> Result<Option<DartExpr>, &'static str> {
    if source.default.is_some() {
        return Err("redirecting factories inherit defaults from their targets");
    }
    if !source.is_optional {
        return Ok(None);
    }
    if !target.is_optional {
        return Err("an optional redirect parameter requires an optional target parameter");
    }
    match &target.default {
        None => Ok(Some(DartExpr::Null)),
        Some(
            value @ (DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Str(_)
            | DartExpr::Bool(_)
            | DartExpr::Null),
        ) => Ok(Some(value.clone())),
        Some(_) => Err("nonliteral redirecting factory defaults are unsupported"),
    }
}

fn decode_target<'a>(
    index: &ProjectIndex,
    name: &'a str,
    member: Option<&'a str>,
) -> Result<(&'a str, Option<&'a str>), &'static str> {
    let Some((head, tail)) = name.split_once('.') else {
        return Ok((name, member));
    };
    if member.is_none() && index.classes.contains_key(head) {
        Ok((head, Some(tail)))
    } else {
        Err("prefixed redirecting factory targets are unsupported")
    }
}

fn named_type(name: &str, args: Vec<DartType>, ctor: &DartCtor) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args,
        pos: ctor.pos,
    }
}
