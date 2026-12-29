//! Named arguments of a function that is a value: a closure, a local function,
//! a field or a tear-off ([FLAVOR-DART-FUNCTION-VALUES]). Osprey calls such a
//! function by the place of each argument and knows no names, so its named
//! parameters stand in the order of their names wherever a value of its type is
//! made, taken or called.
use super::ast::{DartArg, DartExpr, DartFnBody, DartParam, DartType, ParamFormal};
use super::built::ident;
use super::lower::Lowerer;
use super::numbers::{as_double, takes_double};
use super::operand_order::position_of;
use osprey_ast::{Expr, NamedArgument};

/// `params` with the named ones in the order of their names.
pub(super) fn in_name_order(mut params: Vec<DartParam>) -> Vec<DartParam> {
    params.sort_by(|one, other| {
        let name = |param: &DartParam| param.is_named.then(|| param.name.clone());
        name(one).cmp(&name(other))
    });
    params
}

/// The binding that says the local `name` only names a function from outside
/// the project. It leaves scope with its block, as every binding does.
fn second_name(name: &str) -> String {
    format!("__dart#second_name_{name}")
}

impl Lowerer<'_> {
    /// The local `name` was declared as `init` and never changes: when that is
    /// a function from outside the project, a call of `name` is a call of it,
    /// and the names it gives its arguments have to be right (#961).
    pub(super) fn note_second_name(&mut self, name: &str, init: &DartExpr) {
        let DartExpr::Ident(first) = init else {
            return;
        };
        if self.bindings.contains_key(&second_name(first)) || self.is_from_outside(first) {
            drop(self.bindings.insert(second_name(name), None));
        }
    }

    /// Another local called `name` hides the one that names a function.
    pub(super) fn forget_second_name(&mut self, name: &str) {
        drop(self.bindings.remove(&second_name(name)));
    }

    /// Whether nothing in the project answers `name`.
    fn is_from_outside(&self, name: &str) -> bool {
        let of_project = |project: &super::hierarchy::ProjectIndex| {
            project.static_sigs.contains_key(name)
                || project.classes.values().any(|(_, class)| {
                    class.methods.iter().any(|method| method.name == name)
                        || class.fields.iter().any(|field| field.name == name)
                })
        };
        !self.is_local(name)
            && self.expression_type_hint(&ident(name)).is_none()
            && !self.project.is_some_and(of_project)
    }

    /// The arguments of a call of the local or value `callee`: as they are
    /// written for a second name, else by place.
    pub(super) fn lower_args_of_value(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        match callee {
            DartExpr::Ident(name) if self.bindings.contains_key(&second_name(name)) => {
                self.lower_args(args)
            }
            _ => (self.lower_args_by_place(callee, args), Vec::new()),
        }
    }

    /// The arguments of a call of the function value `callee`: by place, then
    /// by name, each int literal a double where the function takes one.
    pub(super) fn lower_args_by_place(&mut self, callee: &DartExpr, args: &[DartArg]) -> Vec<Expr> {
        let taken = match self.expression_type_hint(callee) {
            Some(DartType::Function { params, .. }) => params,
            _ => Vec::new(),
        };
        let given = |(at, arg): (usize, &DartArg)| {
            let doubles = arg.name.is_none() && takes_double(taken.get(at));
            let value = doubles.then(|| as_double(&arg.value)).flatten();
            DartArg {
                name: arg.name.clone(),
                value: value.unwrap_or_else(|| arg.value.clone()),
            }
        };
        let args: Vec<_> = args.iter().enumerate().map(given).collect();
        let (mut placed, named) = self.lower_args(&args);
        placed.extend(named.into_iter().map(|arg| arg.value));
        placed
    }

    /// The function `expr` names, as a value: a closure that takes its named
    /// parameters in the order of their names. `None` when they stand so.
    pub(super) fn torn_off(&mut self, expr: &DartExpr) -> Option<Expr> {
        let key = match expr {
            DartExpr::Ident(name) if !self.is_local(name) => name.clone(),
            DartExpr::Field { target, field } => match target.as_ref() {
                DartExpr::Ident(owner) if !self.is_local(owner) => format!("{owner}_{field}"),
                _ => return None,
            },
            _ => return None,
        };
        let sig = self.project?.static_sigs.get(&key)?;
        let param = |(at, (name, _, ty)): (usize, &(String, _, Option<DartType>))| DartParam {
            name: name.clone(),
            ty: ty.clone().filter(|ty| self.is_concrete(ty)),
            is_named: at >= sig.positional,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        };
        let params: Vec<_> = sig.params.iter().enumerate().map(param).collect();
        let sorted = in_name_order(params.clone());
        let same = params
            .iter()
            .map(|param| &param.name)
            .eq(sorted.iter().map(|param| &param.name));
        (!same).then_some(())?;
        let pos = position_of(expr);
        let given = |param: &DartParam| DartArg {
            name: param.is_named.then(|| param.name.clone()),
            value: ident(&param.name),
        };
        let call = DartExpr::Call {
            callee: Box::new(expr.clone()),
            type_args: Vec::new(),
            args: params.iter().map(given).collect(),
            pos,
        };
        let body = Box::new(DartFnBody::Expr(call));
        Some(self.lower_expr(&DartExpr::Lambda {
            params: sorted,
            body,
            pos,
        }))
    }
}
