//! Lower Dart list elements into existing Osprey list operations.
use super::ast::{DartExpr, DartParam};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Parameter, Position};

const ACCUMULATOR: &str = "__dart#collection_accumulator";
const ELEMENT: &str = "__dart#collection_element";

impl Lowerer<'_> {
    /// [FLAVOR-DART-LIST-SPREAD] Group ordinary elements and concatenate in source order.
    pub(super) fn lower_list_elements(&mut self, items: &[DartExpr], pos: Position) -> Expr {
        let mut parts = Vec::new();
        let mut pending = Vec::new();
        for item in items {
            if let Some(part) = self.lower_list_part(item, pos) {
                flush_list_part(&mut parts, &mut pending, pos);
                parts.push(part);
            } else {
                pending.push(self.lower_expr(item));
            }
        }
        flush_list_part(&mut parts, &mut pending, pos);
        parts
            .into_iter()
            .reduce(concat_list_parts)
            .unwrap_or_else(|| Expr::List(Vec::new(), Some(pos)))
    }

    fn lower_list_part(&mut self, item: &DartExpr, pos: Position) -> Option<Expr> {
        match item {
            DartExpr::Spread {
                value, null_aware, ..
            } => {
                let value = self.lower_expr(value);
                Some(if *null_aware {
                    crate::desugar::result_default(value, Expr::List(Vec::new(), Some(pos)))
                } else {
                    value
                })
            }
            DartExpr::CollectionIf {
                condition,
                then_item,
                else_item,
                ..
            } => {
                let condition = self.lower_expr(condition);
                let yes = self.lower_list_branch(Some(then_item), pos);
                let no = self.lower_list_branch(else_item.as_deref(), pos);
                Some(crate::desugar::bool_match(condition, yes, no))
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                pos,
            } => Some(self.lower_list_iteration(variable, iterable, item, *pos)),
            _ => None,
        }
    }

    fn lower_list_branch(&mut self, item: Option<&DartExpr>, pos: Position) -> Expr {
        match item {
            Some(item) => self
                .lower_list_part(item, pos)
                .unwrap_or_else(|| Expr::List(vec![self.lower_expr(item)], Some(pos))),
            None => Expr::List(Vec::new(), Some(pos)),
        }
    }

    /// [FLAVOR-DART-LIST-FOR-IN] Bind each item only inside its iteration.
    fn lower_list_iteration(
        &mut self,
        variable: &DartParam,
        iterable: &DartExpr,
        item: &DartExpr,
        pos: Position,
    ) -> Expr {
        let mut variable = variable.clone();
        if variable.ty.is_none() {
            variable.ty = self.list_element_type(iterable).cloned();
        }
        let iterable = self.lower_expr(iterable);
        let previous = self.install_parameter_types(std::slice::from_ref(&variable));
        let parameter = self.lower_param(&variable);
        let mapped = if let Some(part) = self.lower_list_part(item, pos) {
            collect_list_parts(iterable, parameter, part, pos)
        } else {
            let callback = list_callback(vec![parameter], self.lower_expr(item), pos);
            positional_call("mapList", vec![iterable, callback])
        };
        self.bindings = previous;
        mapped
    }
}

fn flush_list_part(parts: &mut Vec<Expr>, pending: &mut Vec<Expr>, pos: Position) {
    if !pending.is_empty() {
        parts.push(Expr::List(std::mem::take(pending), Some(pos)));
    }
}

fn concat_list_parts(left: Expr, right: Expr) -> Expr {
    positional_call("listConcat", vec![left, right])
}

fn list_callback(parameters: Vec<Parameter>, body: Expr, pos: Position) -> Expr {
    Expr::Lambda {
        parameters,
        return_type: None,
        body: Box::new(body),
        position: Some(pos),
    }
}

fn generated_parameter(name: &str) -> Parameter {
    Parameter {
        name: name.to_owned(),
        ty: None,
        inline_constraint: false,
    }
}

// Prepend each emitted element and reverse once, avoiding repeated prefix copies.
fn collect_list_parts(iterable: Expr, param: Parameter, part: Expr, pos: Position) -> Expr {
    let accumulator = Expr::Identifier(ACCUMULATOR.to_owned());
    let prepend = list_callback(
        vec![
            generated_parameter(ACCUMULATOR),
            generated_parameter(ELEMENT),
        ],
        positional_call(
            "listPrepend",
            vec![accumulator.clone(), Expr::Identifier(ELEMENT.to_owned())],
        ),
        pos,
    );
    let inner_fold = positional_call("foldList", vec![part, accumulator, prepend]);
    let step = list_callback(
        vec![generated_parameter(ACCUMULATOR), param],
        inner_fold,
        pos,
    );
    let reversed = positional_call(
        "foldList",
        vec![iterable, Expr::List(Vec::new(), Some(pos)), step],
    );
    positional_call("listReverse", vec![reversed])
}
