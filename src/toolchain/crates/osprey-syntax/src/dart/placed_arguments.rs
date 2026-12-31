//! Each argument of a Dart call in the place of the parameter that takes it.
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, NamedArgument};
use std::collections::BTreeMap;

/// What a parameter is called, its default and its type.
type Param = (String, Option<DartExpr>, Option<DartType>);

impl Lowerer<'_> {
    pub(super) fn lower_args_against_params_with(
        &mut self,
        params: &[Param],
        args: &[DartArg],
        bind: impl FnMut(Expr) -> Expr,
    ) -> (Vec<Expr>, Vec<NamedArgument>) {
        let (mut by_name, mut extra) = self.lower_by_name(params, args, bind);
        let mut ordered = Vec::with_capacity(params.len());
        for (name, default, ty) in params {
            let default = default.as_ref();
            let given = by_name.remove(name);
            let value = given.or_else(|| Some(self.lower_default_arg(default?, ty.as_ref())));
            ordered.extend(value);
        }
        // What no parameter takes stays in the call, for the checker to refuse.
        ordered.append(&mut extra);
        let unknown = by_name.into_iter();
        let unknown = unknown.map(|(name, value)| NamedArgument { name, value });
        (ordered, unknown.collect())
    }

    /// The argument each name takes, and those that no parameter has room for.
    fn lower_by_name(
        &mut self,
        params: &[Param],
        args: &[DartArg],
        mut bind: impl FnMut(Expr) -> Expr,
    ) -> (BTreeMap<String, Expr>, Vec<Expr>) {
        let (mut by_name, mut extra) = (BTreeMap::new(), Vec::new());
        for (arg, param) in placed(params, args) {
            let ty = param.and_then(|(_, _, ty)| ty.as_ref());
            if let Some(name) = arg.name.as_ref().or(param.map(|(name, ..)| name)) {
                let value = bind(self.lower_typed_value(&arg.value, ty));
                extra.extend(by_name.insert(name.clone(), value));
            } else {
                extra.push(bind(self.lower_expr(&arg.value)));
            }
        }
        (by_name, extra)
    }

    /// `foldList(list, init, combine)`, whose callback takes its types from the
    /// other two.
    pub(super) fn lower_fold_list(&mut self, callee: &DartExpr, args: &[DartArg]) -> Option<Expr> {
        let (DartExpr::Ident(name), [list, init, combine]) = (callee, args) else {
            return None;
        };
        if name != "foldList" || self.is_local(name) {
            return None;
        }
        let items = self.expression_type_hint(&list.value);
        let item = items.and_then(|ty| super::stdlib_methods::list_element_of(&ty).cloned());
        let from = self.expression_type_hint(&init.value);
        let lowered = vec![
            self.lower_expr(&list.value),
            self.lower_expr(&init.value),
            self.lower_fold_combine(&combine.value, from, item),
        ];
        Some(positional_call("foldList", lowered))
    }
}

/// Each argument with the parameter that it is for: the one of its name, or the next one.
fn placed<'a>(
    params: &'a [Param],
    args: &'a [DartArg],
) -> impl Iterator<Item = (&'a DartArg, Option<&'a Param>)> {
    let mut places = params.iter();
    args.iter().map(move |arg| match &arg.name {
        Some(name) => (arg, params.iter().find(|(own, ..)| own == name)),
        None => (arg, places.next()),
    })
}
