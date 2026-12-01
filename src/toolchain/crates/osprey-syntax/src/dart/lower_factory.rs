//! Dart factory forwarding onto the existing constructor call lowering.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartFn, DartFnBody, DartParam, DartType};
use super::lower::Lowerer;
use crate::SyntaxError;
use osprey_ast::Stmt;

impl Lowerer<'_> {
    pub(super) fn lower_redirecting_factories(&mut self, class: &DartClass) -> Vec<Stmt> {
        class
            .constructors
            .iter()
            .filter_map(|ctor| {
                let (target, member) = ctor.redirect.as_ref()?;
                match self.redirecting_factory(class, ctor, target, member.as_deref()) {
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

    fn redirecting_factory(
        &self,
        class: &DartClass,
        ctor: &DartCtor,
        target: &DartType,
        member: Option<&str>,
    ) -> Result<DartFn, &'static str> {
        let named = ctor
            .named
            .as_ref()
            .ok_or("unnamed redirecting factories are unsupported")?;
        if ctor.params.iter().any(|p| p.default.is_some()) {
            return Err("redirecting factories inherit defaults from their targets");
        }
        if ctor.params.iter().any(|p| p.is_optional) {
            return Err("optional parameters in redirecting factories are unsupported");
        }
        let body = self.redirect_call(ctor, target, member)?;
        let result = named_type(
            &class.name,
            class
                .type_params
                .iter()
                .map(|parameter| named_type(parameter, Vec::new(), ctor)),
            ctor,
        );
        Ok(DartFn {
            is_static: true,
            is_getter: false,
            is_setter: false,
            name: format!("{}_{named}", class.name),
            type_params: class.type_params.clone(),
            params: ctor.params.clone(),
            return_type: Some(result),
            body: Some(DartFnBody::Expr(body)),
            pos: ctor.pos,
            start: 0,
        })
    }

    fn redirect_call(
        &self,
        ctor: &DartCtor,
        target: &DartType,
        member: Option<&str>,
    ) -> Result<DartExpr, &'static str> {
        let DartType::Named { name, args, .. } = target else {
            return Err("a redirecting factory requires a named target type");
        };
        let (name, member) = decode_target(name, member, self)?;
        let target_class = self
            .project
            .and_then(|p| p.classes.get(name))
            .map(|(_, class)| class)
            .ok_or("redirecting factory target class was not found")?;
        let selected = target_class
            .constructors
            .iter()
            .find(|c| c.named.as_deref() == member);
        if selected.is_some_and(|target| target.redirect.is_some()) {
            return Err("redirecting factory chains are unsupported");
        }
        if selected.is_none() && (member.is_some() || !target_class.constructors.is_empty()) {
            return Err("redirecting factory target constructor was not found");
        }
        let parameters = selected.map_or(&[][..], |target| target.params.as_slice());
        if !matches_parameters(&ctor.params, parameters) {
            return Err("redirecting factory parameters do not match the target constructor");
        }
        let callee = redirect_callee(name, member);
        Ok(DartExpr::Call {
            callee: Box::new(callee),
            type_args: args.clone(),
            args: ctor
                .params
                .iter()
                .map(|param| DartArg {
                    name: param.is_named.then(|| param.name.clone()),
                    value: DartExpr::Ident(param.name.clone()),
                })
                .collect(),
            pos: ctor.pos,
        })
    }
}

fn matches_parameters(source: &[DartParam], target: &[DartParam]) -> bool {
    let count = source
        .iter()
        .filter(|parameter| !parameter.is_named)
        .count();
    let positions = target.iter().filter(|parameter| !parameter.is_named);
    let required = positions
        .clone()
        .filter(|parameter| !parameter.is_optional)
        .count();
    (required..=positions.count()).contains(&count)
        && named_subset(source, target, false)
        && named_subset(target, source, true)
}

fn named_subset(source: &[DartParam], target: &[DartParam], required_only: bool) -> bool {
    source
        .iter()
        .filter(|p| p.is_named && (!required_only || !p.is_optional))
        .all(|p| {
            target
                .iter()
                .any(|other| other.is_named && other.name == p.name)
        })
}

fn decode_target<'a>(
    name: &'a str,
    member: Option<&'a str>,
    lowerer: &Lowerer<'_>,
) -> Result<(&'a str, Option<&'a str>), &'static str> {
    let Some((head, tail)) = name.split_once('.') else {
        return Ok((name, member));
    };
    if member.is_none()
        && lowerer
            .project
            .is_some_and(|p| p.classes.contains_key(head))
    {
        Ok((head, Some(tail)))
    } else {
        Err("prefixed redirecting factory targets are unsupported")
    }
}

fn redirect_callee(name: &str, member: Option<&str>) -> DartExpr {
    let target = DartExpr::Ident(name.to_owned());
    match member {
        Some(member) => DartExpr::Field {
            target: Box::new(target),
            field: member.to_owned(),
        },
        None => target,
    }
}

fn named_type(name: &str, args: impl IntoIterator<Item = DartType>, ctor: &DartCtor) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: args.into_iter().collect(),
        pos: ctor.pos,
    }
}
