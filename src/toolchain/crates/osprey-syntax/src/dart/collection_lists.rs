//! Lower Dart list elements into existing Osprey list operations.
use super::ast::{DartExpr, DartForParts, DartParam, DartStmt, DartVar, ParamFormal};
use super::lambda_answers::Given;
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Parameter, Position, Stmt};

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
                    super::nullable::or_default(value, Expr::List(Vec::new(), Some(pos)), false)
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
            DartExpr::CollectionForLoop { parts, item, pos } => {
                Some(self.lower_list_c_for(parts, item, *pos))
            }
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
        let known = self.each_given(&variable, iterable, &Given::new());
        let iterable = self.lower_expr(iterable);
        let previous = self.install_parameter_types(std::slice::from_ref(&variable));
        self.bindings.extend(known);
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

    /// Lower C-style counting collection `for (int i = start; i < end; i += step) elem`
    /// onto Osprey `range` + `fold` so each iteration gets a fresh immutable loop binding
    /// (matching Dart closure capture semantics) under GC and ARC.
    fn lower_list_c_for(&mut self, parts: &DartForParts, item: &DartExpr, pos: Position) -> Expr {
        let Some(spec) = extract_counting_loop(parts) else {
            return self.unlowered("collection `for` with unsupported header", pos);
        };
        let start_val = self.lower_expr(&spec.start);
        let end_val = self.lower_expr(&spec.end);
        let step_val = self.lower_expr(&spec.step);
        let variable = DartParam {
            name: spec.name.clone(),
            ty: spec.ty.clone(),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        };
        let known = self.loop_given(parts, &Given::new());
        let previous = self.install_parameter_types(std::slice::from_ref(&variable));
        self.bindings.extend(known);
        let elem_part = self.lower_list_branch(Some(item), pos);
        let var_param = self.lower_param(&variable);
        self.bindings = previous;
        build_counting_fold(
            &spec, var_param, start_val, end_val, step_val, elem_part, pos,
        )
    }
}

/// Whether a list literal's `item` stands for any number of elements.
pub(super) fn is_control(item: &DartExpr) -> bool {
    matches!(
        item,
        DartExpr::Spread { .. }
            | DartExpr::CollectionIf { .. }
            | DartExpr::CollectionFor { .. }
            | DartExpr::CollectionForLoop { .. }
    )
}

struct CountingLoopSpec {
    name: String,
    ty: Option<super::ast::DartType>,
    start: DartExpr,
    end: DartExpr,
    step: DartExpr,
    ascending: bool,
    inclusive: bool,
    unit_step: bool,
}

fn extract_counting_loop(parts: &DartForParts) -> Option<CountingLoopSpec> {
    let DartStmt::Vars(vars) = parts.init.as_deref()? else {
        return None;
    };
    let [DartVar {
        name,
        ty,
        init: Some(start),
        ..
    }] = vars.as_slice()
    else {
        return None;
    };
    let (ascending, step) = extract_counting_step(name, &parts.updates)?;
    let (cond_asc, inclusive, end) = extract_counting_bound(name, parts.condition.as_deref()?)?;
    if cond_asc != ascending {
        return None;
    }
    let unit_step = matches!(step, DartExpr::Int(1));
    Some(CountingLoopSpec {
        name: name.clone(),
        ty: ty.clone(),
        start: start.clone(),
        end,
        step,
        ascending,
        inclusive,
        unit_step,
    })
}

fn extract_counting_step(name: &str, updates: &[DartExpr]) -> Option<(bool, DartExpr)> {
    let [DartExpr::Assign {
        target, op, value, ..
    }] = updates
    else {
        return None;
    };
    if !matches!(target.as_ref(), DartExpr::Ident(id) if id == name) {
        return None;
    }
    match op.as_deref() {
        Some("+") => Some((true, value.as_ref().clone())),
        Some("-") => Some((false, value.as_ref().clone())),
        _ => None,
    }
}

fn extract_counting_bound(name: &str, cond: &DartExpr) -> Option<(bool, bool, DartExpr)> {
    let DartExpr::Binary {
        op, left, right, ..
    } = cond
    else {
        return None;
    };
    let (flipped, bound) = if matches!(left.as_ref(), DartExpr::Ident(id) if id == name) {
        (false, right.as_ref())
    } else if matches!(right.as_ref(), DartExpr::Ident(id) if id == name) {
        (true, left.as_ref())
    } else {
        return None;
    };
    let (ascending, inclusive) = match op.as_str() {
        "<" => (!flipped, false),
        "<=" => (!flipped, true),
        ">" => (flipped, false),
        ">=" => (flipped, true),
        _ => return None,
    };
    Some((ascending, inclusive, bound.clone()))
}

fn bin(op: &str, left: Expr, right: Expr, pos: Position) -> Expr {
    super::lower_forms::bin_op(op, left, right, Some(pos))
}

fn synth_let(name: &str, value: Expr) -> Stmt {
    super::lower_forms::let_stmt(name, value, None)
}

fn build_counting_fold(
    spec: &CountingLoopSpec,
    var_param: Parameter,
    start_val: Expr,
    end_val: Expr,
    step_val: Expr,
    elem_part: Expr,
    pos: Position,
) -> Expr {
    const START: &str = "__dart#cfor_start";
    const END: &str = "__dart#cfor_end";
    const STEP: &str = "__dart#cfor_step";
    const IDX: &str = "__dart#cfor_k";

    if spec.ascending && !spec.inclusive && spec.unit_step {
        let iter = positional_call("range", vec![start_val, end_val]);
        return fold_range_parts(iter, var_param, elem_part, pos);
    }

    let start_id = Expr::Identifier(START.to_owned());
    let end_id = Expr::Identifier(END.to_owned());
    let step_id = Expr::Identifier(STEP.to_owned());
    let k_id = Expr::Identifier(IDX.to_owned());

    let (empty_cond, span) = if spec.ascending {
        let cmp = if spec.inclusive { "<" } else { "<=" };
        (
            bin(cmp, end_id.clone(), start_id.clone(), pos),
            positional_call("wrapSub", vec![end_id, start_id.clone()]),
        )
    } else {
        let cmp = if spec.inclusive { "<" } else { "<=" };
        (
            bin(cmp, start_id.clone(), end_id.clone(), pos),
            positional_call("wrapSub", vec![start_id.clone(), end_id]),
        )
    };

    let count = if spec.unit_step {
        let total = if spec.inclusive {
            positional_call("wrapAdd", vec![span, Expr::Integer(1)])
        } else {
            span
        };
        crate::desugar::bool_match(empty_cond, Expr::Integer(0), total)
    } else {
        let num = if spec.inclusive {
            span
        } else {
            positional_call("wrapSub", vec![span, Expr::Integer(1)])
        };
        let quotient = if matches!(step_val, Expr::Integer(k) if k != 0 && k != -1) {
            positional_call("intDiv", vec![num, step_val.clone()])
        } else {
            crate::desugar::result_default(
                crate::desugar::arithmetic_try(
                    positional_call("intDiv", vec![num, step_id.clone()]),
                    None,
                    pos,
                ),
                Expr::Integer(0),
            )
        };
        let total = positional_call("wrapAdd", vec![quotient, Expr::Integer(1)]);
        crate::desugar::bool_match(empty_cond, Expr::Integer(0), total)
    };

    let delta = if spec.unit_step {
        k_id
    } else {
        positional_call("wrapMul", vec![k_id, step_id])
    };
    let current = positional_call(
        if spec.ascending { "wrapAdd" } else { "wrapSub" },
        vec![start_id, delta],
    );
    let bound_part = Expr::Block {
        statements: vec![synth_let(&var_param.name, current)],
        value: Some(Box::new(elem_part)),
        position: Some(pos),
    };
    let iter = positional_call("range", vec![Expr::Integer(0), count]);
    let folded = fold_range_parts(iter, generated_parameter(IDX), bound_part, pos);
    let mut stmts = vec![synth_let(START, start_val), synth_let(END, end_val)];
    if !spec.unit_step {
        stmts.push(synth_let(STEP, step_val));
    }
    Expr::Block {
        statements: stmts,
        value: Some(Box::new(folded)),
        position: Some(pos),
    }
}

fn fold_range_parts(iter: Expr, param: Parameter, part: Expr, pos: Position) -> Expr {
    fold_collection_parts("fold", iter, param, part, pos)
}

fn collect_list_parts(iterable: Expr, param: Parameter, part: Expr, pos: Position) -> Expr {
    fold_collection_parts("foldList", iterable, param, part, pos)
}

// Prepend each emitted element and reverse once, avoiding repeated prefix copies.
// Distinct inner accumulator and synthetic positions prevent ARC type-table collisions.
fn fold_collection_parts(
    fold_fn: &str,
    source: Expr,
    param: Parameter,
    part: Expr,
    pos: Position,
) -> Expr {
    const INNER_ACC: &str = "__dart#collection_inner_acc";
    let accumulator = Expr::Identifier(ACCUMULATOR.to_owned());
    let inner_acc = Expr::Identifier(INNER_ACC.to_owned());
    let prepend_pos = Position {
        line: pos.line,
        column: pos.column.saturating_add(1),
    };
    let empty_pos = Position {
        line: pos.line,
        column: pos.column.saturating_add(2),
    };
    let prepend = list_callback(
        vec![generated_parameter(INNER_ACC), generated_parameter(ELEMENT)],
        positional_call(
            "listPrepend",
            vec![inner_acc, Expr::Identifier(ELEMENT.to_owned())],
        ),
        prepend_pos,
    );
    let inner_fold = positional_call("foldList", vec![part, accumulator, prepend]);
    let step = list_callback(
        vec![generated_parameter(ACCUMULATOR), param],
        inner_fold,
        pos,
    );
    let reversed = positional_call(
        fold_fn,
        vec![source, Expr::List(Vec::new(), Some(empty_pos)), step],
    );
    positional_call("listReverse", vec![reversed])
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
