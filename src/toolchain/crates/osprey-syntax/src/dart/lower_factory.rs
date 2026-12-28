//! Dart factory forwarding onto the existing constructor call lowering.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartFn, DartFnBody, DartParam, DartType};
use super::generic_hierarchy::patch_type;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use super::lower_runtime_type::closed_avoiding;
use crate::SyntaxError;
use osprey_ast::{Expr, Position, Stmt};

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
                    Ok(function) => {
                        let mut stmt = self.lower_function(&function, None)?;
                        if let Stmt::Function {
                            return_type,
                            parameters,
                            ..
                        } = &mut stmt
                        {
                            *return_type = return_type.take().map(super::synthetic_type);
                            for (index, param) in parameters.iter_mut().enumerate() {
                                if ctor.params.get(index).is_none_or(|p| p.ty.is_none()) {
                                    param.ty = param.ty.take().map(super::synthetic_type);
                                }
                            }
                        }
                        Some(stmt)
                    }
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

    pub(super) fn lower_witness_factory_call(
        &mut self,
        callee: &DartExpr,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let (key, actual) = self.witness_factory_binding(callee, type_args)?;
        let Some(DartType::Named {
            name,
            args: actual_args,
            ..
        }) = actual
        else {
            return Some(self.unlowered(
                "a generic factory without constructor witness arguments",
                pos,
            ));
        };
        let witnesses = self.receiver_witness_arguments(&name, &actual_args, pos);
        let function = self.factory_callee(&key, type_args, pos);
        Some(self.lower_factory_invocation(&key, function, args, witnesses, pos))
    }

    fn witness_factory_binding(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
    ) -> Option<(String, Option<DartType>)> {
        let DartExpr::Field { target, field } = callee else {
            return None;
        };
        let DartExpr::Ident(owner) = target.as_ref() else {
            return None;
        };
        if self.bindings.contains_key(owner) {
            return None;
        }
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        let ctor = class
            .constructors
            .iter()
            .find(|ctor| ctor.named.as_ref() == Some(field))?;
        let target = witness_target(index, ctor)?;
        let actual = instantiate_target(index, class, ctor, target, type_args);
        Some((format!("{owner}_{field}"), actual))
    }

    fn factory_callee(&self, name: &str, type_args: &[DartType], pos: Position) -> Expr {
        let function = Expr::Identifier(name.to_owned());
        if type_args.is_empty() {
            return function;
        }
        Expr::TypeApply {
            function: Box::new(function),
            type_args: type_args.iter().map(|ty| self.lower_type(ty)).collect(),
            position: Some(pos),
        }
    }

    fn lower_factory_invocation(
        &mut self,
        key: &str,
        function: Expr,
        args: &[DartArg],
        witnesses: Vec<Expr>,
        pos: Position,
    ) -> Expr {
        let mut bindings = Vec::new();
        let capture = args.len() > 1 && args.iter().any(|arg| arg.name.is_some());
        let (mut arguments, named_arguments) =
            self.lower_static_call_args_with(key, args, |value| {
                if capture {
                    bind_factory_argument(&mut bindings, value, pos)
                } else {
                    value
                }
            });
        arguments.extend(witnesses);
        let call = Expr::Call {
            function: Box::new(function),
            arguments,
            named_arguments,
        };
        finish_block(bindings, Some(call), pos)
    }
}

fn bind_factory_argument(bindings: &mut Vec<Stmt>, value: Expr, pos: Position) -> Expr {
    let name = format!("__dart#factoryArg{}", bindings.len());
    bindings.push(Stmt::Let {
        name: name.clone(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: Some(pos),
    });
    Expr::Identifier(name)
}

fn witness_target<'a>(index: &ProjectIndex, ctor: &'a DartCtor) -> Option<&'a DartType> {
    let (target @ DartType::Named { name, .. }, None) = ctor.redirect.as_ref()? else {
        return None;
    };
    index
        .receiver_witnesses
        .contains_key(name)
        .then_some(target)
}

fn instantiate_target(
    index: &ProjectIndex,
    class: &DartClass,
    ctor: &DartCtor,
    target: &DartType,
    type_args: &[DartType],
) -> Option<DartType> {
    if class.type_params.len() == type_args.len() {
        let owner = named_type(&class.name, type_args.to_vec(), ctor);
        return Some(patch_type(target, class, &owner, &[]));
    }
    let shadowed: Vec<_> = class.type_params.iter().collect();
    (type_args.is_empty() && closed_avoiding(index, target, &shadowed)).then(|| target.clone())
}

fn forward_witnesses(
    index: &ProjectIndex,
    ctor: &DartCtor,
    body: &mut DartExpr,
    params: &mut Vec<DartParam>,
) {
    let Some(DartType::Named { name, .. }) = witness_target(index, ctor) else {
        return;
    };
    let (Some((_, class)), DartExpr::Call { args, .. }) = (index.classes.get(name), body) else {
        return;
    };
    for field in index.receiver_witness_fields(class) {
        args.push(DartArg {
            name: Some(field.name.clone()),
            value: DartExpr::Ident(field.name.clone()),
        });
        params.push(DartParam {
            name: field.name,
            ty: field.ty,
            is_named: false,
            is_optional: false,
            formal: super::ast::ParamFormal::Plain,
            default: None,
        });
    }
}

fn redirecting_factory(
    index: &ProjectIndex,
    class: &DartClass,
    ctor: &DartCtor,
) -> Result<DartFn, &'static str> {
    let fn_name = match ctor.named.as_deref() {
        Some(named) => format!("{}_{named}", class.name),
        None => format!("{}_new", class.name),
    };
    let (mut body, mut params) = prepare_redirect(index, ctor)?;
    forward_witnesses(index, ctor, &mut body, &mut params);
    let type_args = class
        .type_params
        .iter()
        .map(|name| named_type(name, Vec::new(), ctor))
        .collect();
    Ok(DartFn {
        is_static: true,
        is_getter: false,
        is_setter: false,
        name: fn_name,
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
            name: param
                .is_named
                .then(|| target_param.argument_label().to_owned()),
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
