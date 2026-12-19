//! [FLAVOR-DART-FORWARDING-FACTORY] A named factory whose body is one call of
//! a constructor of its own class, each argument a parameter or a literal
//! (`factory Button.tonal({..}) => Button._(onPressed, child, true)`), is
//! inlined at each call site instead of lowering to a function. The target's
//! record is then built where the caller writes its callback, so the callback
//! is checked against the field's effect row exactly as a `this.` parameter
//! is (#721). A call-site argument with side effects is bound first, in call
//! order, so Dart's evaluation order holds.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartFnBody, DartParam};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position, Stmt};
use std::collections::BTreeMap;

/// The constructor call a factory forwards to, when it is inlinable.
pub(super) fn forwarded_call<'a>(class: &DartClass, ctor: &'a DartCtor) -> Option<&'a DartExpr> {
    let Some(DartFnBody::Expr(
        call @ DartExpr::Call {
            callee,
            type_args,
            args,
            ..
        },
    )) = ctor.body.as_ref()
    else {
        return None;
    };
    let own_class = match callee.as_ref() {
        DartExpr::Ident(name) => name == &class.name,
        DartExpr::Field { target, .. } => {
            matches!(target.as_ref(), DartExpr::Ident(n) if n == &class.name)
        }
        _ => false,
    };
    let mut used = Vec::new();
    let forwards = args.iter().all(|arg| match &arg.value {
        DartExpr::Ident(name) if ctor.params.iter().any(|p| &p.name == name) => {
            let fresh = !used.contains(name);
            used.push(name.clone());
            fresh
        }
        value => is_literal(value),
    });
    (ctor.is_factory
        && ctor.named.is_some()
        && ctor.redirect.is_none()
        && class.type_params.is_empty()
        && type_args.is_empty()
        && own_class
        && forwards)
        .then_some(call)
}

impl Lowerer<'_> {
    /// `Owner.member(args)` with `member` an inlinable forwarding factory.
    pub(super) fn lower_forwarding_factory(
        &mut self,
        owner: &str,
        member: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        if index.mutable_classes.contains(owner) {
            return None;
        }
        let ctor = class
            .constructors
            .iter()
            .find(|ctor| ctor.named.as_deref() == Some(member))?;
        let DartExpr::Call {
            callee,
            args: forwarded,
            ..
        } = forwarded_call(class, ctor)?
        else {
            return None;
        };
        let mut statements = Vec::new();
        let values = self.factory_arguments(&ctor.params, args, pos, &mut statements)?;
        let args = forwarded
            .iter()
            .map(|arg| DartArg {
                name: arg.name.clone(),
                value: match &arg.value {
                    DartExpr::Ident(name) => values.get(name).cloned().unwrap_or(DartExpr::Null),
                    literal => literal.clone(),
                },
            })
            .collect();
        let call = DartExpr::Call {
            callee: callee.clone(),
            type_args: Vec::new(),
            args,
            pos,
        };
        let value = self.lower_expr(&call);
        Some(if statements.is_empty() {
            value
        } else {
            Expr::Block {
                statements,
                value: Some(Box::new(value)),
                position: None,
            }
        })
    }

    /// Each factory parameter's call-site value; one with side effects is
    /// bound to a temporary first. `None` when an argument matches no
    /// parameter or a required one is missing.
    fn factory_arguments(
        &mut self,
        params: &[DartParam],
        args: &[DartArg],
        pos: Position,
        statements: &mut Vec<Stmt>,
    ) -> Option<BTreeMap<String, DartExpr>> {
        let positional: Vec<_> = params.iter().filter(|p| !p.is_named).collect();
        let mut values = BTreeMap::new();
        let mut slot = 0;
        for arg in args {
            let param = if let Some(name) = &arg.name {
                params.iter().find(|p| p.is_named && &p.name == name)?
            } else {
                slot += 1;
                positional.get(slot - 1)?
            };
            let value = if is_pure(&arg.value) {
                arg.value.clone()
            } else {
                let temp = self.bind_setter_temp(&arg.value, param.ty.as_ref(), pos, statements);
                DartExpr::Ident(temp)
            };
            drop(values.insert(param.name.clone(), value));
        }
        for param in params {
            if !values.contains_key(&param.name) {
                let fallback = param
                    .default
                    .clone()
                    .or_else(|| param.is_optional.then_some(DartExpr::Null))?;
                drop(values.insert(param.name.clone(), fallback));
            }
        }
        Some(values)
    }
}

fn is_literal(value: &DartExpr) -> bool {
    matches!(
        value,
        DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Null
            | DartExpr::Str(_)
    )
}

/// A value whose evaluation has no effect, so moving it keeps Dart's order.
fn is_pure(value: &DartExpr) -> bool {
    is_literal(value) || matches!(value, DartExpr::Ident(_) | DartExpr::Lambda { .. })
}
