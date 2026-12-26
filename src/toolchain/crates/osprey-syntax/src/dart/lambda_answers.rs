//! [FLAVOR-DART-SHOW] The type of what a function answers when it is handed
//! over, such as `(p) => p.name` in `people.map(…)`, and of the item of a
//! collection `for`: the body's, once each name in it has the type of what it
//! is given.
use super::ast::{
    DartArg, DartExpr, DartFnBody, DartForParts, DartParam, DartStmt, DartSwitchArm, DartType,
    DartVar,
};
use super::lower::{dart_type_string, Lowerer};
use super::operand_order::operands_mut;
use super::static_cells::{collect_pattern_names, mentions_in};
use super::stdlib_methods::list_element_of;
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};

/// The names a body is given, each with its type where that is known.
pub(super) type Given = BTreeMap<String, Option<DartType>>;

/// What one `return` of a function answers.
enum Answer {
    Of(DartType),
    Null,
    Unknown,
}

fn may_return(statement: &DartStmt) -> bool {
    matches!(statement, DartStmt::Return(..))
        || statement.nested_statements().into_iter().any(may_return)
}

/// A value of type `ty` that stands in for one the program computes.
fn value_of(ty: &DartType) -> DartExpr {
    DartExpr::Cast {
        expr: Box::new(DartExpr::Null),
        ty: ty.clone(),
        pos: Position::default(),
    }
}

/// Every use of a name of `given` in `expr` becomes a value of its type.
fn give_types(expr: &mut DartExpr, given: &Given) {
    match expr {
        DartExpr::Ident(name) => {
            if let Some(Some(ty)) = given.get(name) {
                *expr = value_of(ty);
            }
        }
        DartExpr::Lambda { params, body, .. } => {
            let mut inner = given.clone();
            inner.retain(|name, _| params.iter().all(|param| param.name != *name));
            if let Some(value) = only_value_mut(body) {
                give_types(value, &inner);
            }
        }
        DartExpr::SwitchExpr {
            scrutinee, arms, ..
        } => {
            give_types(scrutinee, given);
            for arm in arms {
                give_arm(arm, given);
            }
        }
        DartExpr::CollectionFor {
            variable,
            iterable,
            item,
            ..
        } => {
            give_types(iterable, given);
            give_types(item, &without(given, [variable.name.as_str()]));
        }
        DartExpr::CollectionForLoop { parts, item, .. } => {
            let own: Vec<_> = loop_variables(parts).iter().map(|var| &var.name).collect();
            let inner = without(given, own.into_iter().map(String::as_str));
            for start in loop_starts_mut(&mut parts.init) {
                give_types(start, given);
            }
            let after = parts.condition.as_deref_mut().into_iter();
            for part in after.chain(&mut parts.updates).chain([item.as_mut()]) {
                give_types(part, &inner);
            }
        }
        _ => {
            for part in typed_parts(expr) {
                give_types(part, given);
            }
        }
    }
}

/// `given` but for the names that code inside gives another meaning.
fn without<'n>(given: &Given, own: impl IntoIterator<Item = &'n str>) -> Given {
    let mut inner = given.clone();
    for name in own {
        let _hidden = inner.remove(name);
    }
    inner
}

/// The variables `for (var i = 0; …)` declares.
fn loop_variables(parts: &DartForParts) -> &[DartVar] {
    match parts.init.as_deref() {
        Some(DartStmt::Vars(vars)) => vars,
        _ => &[],
    }
}

fn loop_starts_mut(init: &mut Option<Box<DartStmt>>) -> Vec<&mut DartExpr> {
    match init.as_deref_mut() {
        Some(DartStmt::Vars(vars)) => vars
            .iter_mut()
            .filter_map(|var| var.init.as_mut())
            .collect(),
        _ => Vec::new(),
    }
}

/// The arm's own names keep theirs.
fn give_arm(arm: &mut DartSwitchArm, given: &Given) {
    let mut bound = BTreeSet::new();
    collect_pattern_names(&arm.pattern, &mut bound);
    let mut inner = given.clone();
    inner.retain(|name, _| !bound.contains(name));
    if let Some(guard) = &mut arm.guard {
        give_types(guard, &inner);
    }
    give_types(&mut arm.body, &inner);
}

/// The expressions in `expr` that its type may come from. One that is left out
/// keeps its names, and the type of the whole stays unknown.
fn typed_parts(expr: &mut DartExpr) -> Vec<&mut DartExpr> {
    match expr {
        DartExpr::Field { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. } => vec![target],
        DartExpr::Binary { left, right, .. } => vec![left, right],
        DartExpr::NullAware { target, rest, .. } => vec![target, rest],
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => vec![cond, then_expr, else_expr],
        DartExpr::List(items, ..) | DartExpr::MapElements(items, ..) => items.iter_mut().collect(),
        DartExpr::MapEntry { key, value } => vec![key, value],
        DartExpr::Spread { value, .. } => vec![value],
        DartExpr::CollectionIf {
            condition,
            then_item,
            else_item,
            ..
        } => {
            let items = [then_item.as_mut()]
                .into_iter()
                .chain(else_item.as_deref_mut());
            [condition.as_mut()].into_iter().chain(items).collect()
        }
        _ => operands_mut(expr),
    }
}

/// The value a body that does nothing else answers.
fn only_value_mut(body: &mut DartFnBody) -> Option<&mut DartExpr> {
    match body {
        DartFnBody::Expr(value) => Some(value),
        DartFnBody::Block(statements, _) => match statements.as_mut_slice() {
            [DartStmt::Return(Some(value), _)] => Some(value),
            _ => None,
        },
    }
}

impl Lowerer<'_> {
    /// The type of `expr` where each name of `given` stands for a value of the
    /// type beside it, whatever else in scope has that name.
    pub(super) fn type_given(&self, expr: &DartExpr, given: &Given) -> Option<DartType> {
        let mut typed = expr.clone();
        give_types(&mut typed, given);
        let body = DartFnBody::Expr(typed);
        if given.keys().any(|name| mentions_in(&body, name)) {
            return None;
        }
        match &body {
            DartFnBody::Expr(typed) => self.expression_type_hint(typed),
            DartFnBody::Block(..) => None,
        }
    }

    /// `given` with the name of `for (variable in iterable)`.
    pub(super) fn each_given(
        &self,
        variable: &DartParam,
        iterable: &DartExpr,
        given: &Given,
    ) -> Given {
        let ty = variable.ty.clone().or_else(|| {
            let items = self.type_given(iterable, given)?;
            list_element_of(&items).cloned()
        });
        let mut inner = given.clone();
        let _hidden = inner.insert(variable.name.clone(), ty);
        inner
    }

    /// `given` with what `for (var i = 0; …)` declares.
    pub(super) fn loop_given(&self, parts: &DartForParts, given: &Given) -> Given {
        let mut inner = given.clone();
        for var in loop_variables(parts) {
            let start = || self.type_given(var.init.as_ref()?, &inner);
            let ty = var.ty.clone().or_else(start);
            let _hidden = inner.insert(var.name.clone(), ty);
        }
        inner
    }

    /// The type of what `item` adds to a list, where each name of `given` has
    /// its type there.
    pub(super) fn item_type(&self, item: &DartExpr, given: &Given) -> Option<DartType> {
        match item {
            DartExpr::Spread { value, .. } => match self.type_given(value, given)? {
                DartType::Named { args, .. } => args.into_iter().next(),
                _ => None,
            },
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => self.item_type(item, &self.each_given(variable, iterable, given)),
            DartExpr::CollectionForLoop { parts, item, .. } => {
                self.item_type(item, &self.loop_given(parts, given))
            }
            DartExpr::CollectionIf { then_item, .. } => self.item_type(then_item, given),
            _ => self.type_given(item, given),
        }
    }

    /// The type of what `function` answers when it is given a `T` for each
    /// type of `given`.
    pub(super) fn answer_type(&self, function: &DartExpr, given: &[DartType]) -> Option<DartType> {
        let DartExpr::Lambda { params, body, .. } = function else {
            return self.named_answer(function, given);
        };
        let types = given.iter().map(Some).chain(std::iter::repeat(None));
        let names = params
            .iter()
            .zip(types)
            .map(|(param, ty)| (param.name.clone(), param.ty.as_ref().or(ty).cloned()))
            .collect();
        match body.as_ref() {
            DartFnBody::Expr(value) => self.type_given(value, &names),
            DartFnBody::Block(statements, _) => self.body_answer(statements, names),
        }
    }

    /// The type of what a function with the body `statements` answers.
    fn body_answer(&self, statements: &[DartStmt], given: Given) -> Option<DartType> {
        let mut answers = Vec::new();
        self.collect_answers(statements, given, &mut answers);
        let some = |answer: &Answer| match answer {
            Answer::Of(ty) => Some(ty.non_nullable().clone()),
            Answer::Null | Answer::Unknown => None,
        };
        let first = answers.iter().find_map(some)?;
        let plain = dart_type_string(&first);
        let agrees = |answer: &Answer| match answer {
            Answer::Of(ty) => dart_type_string(ty.non_nullable()) == plain,
            Answer::Null => true,
            Answer::Unknown => false,
        };
        answers.iter().all(agrees).then_some(())?;
        let nullable = |answer: &Answer| match answer {
            Answer::Of(ty) => matches!(ty, DartType::Nullable(_)),
            Answer::Null | Answer::Unknown => true,
        };
        Some(if answers.iter().any(nullable) {
            DartType::Nullable(Box::new(first))
        } else {
            first
        })
    }

    /// Adds what each `return` of `statements` answers. One inside a loop, a
    /// `switch` or a `try` is not followed.
    fn collect_answers(&self, statements: &[DartStmt], mut given: Given, found: &mut Vec<Answer>) {
        for statement in statements {
            match statement {
                DartStmt::Vars(declared) => {
                    for variable in declared {
                        let init = || self.type_given(variable.init.as_ref()?, &given);
                        let ty = variable.ty.clone().or_else(init);
                        drop(given.insert(variable.name.clone(), ty));
                    }
                }
                DartStmt::Return(None | Some(DartExpr::Null), _) => found.push(Answer::Null),
                DartStmt::Return(Some(value), _) => {
                    let ty = self.type_given(value, &given);
                    found.push(ty.map_or(Answer::Unknown, Answer::Of));
                }
                DartStmt::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    self.collect_answers(then_branch, given.clone(), found);
                    let other = else_branch.as_deref().unwrap_or_default();
                    self.collect_answers(other, given.clone(), found);
                }
                DartStmt::Block(inner, _) => self.collect_answers(inner, given.clone(), found),
                _ if may_return(statement) => found.push(Answer::Unknown),
                _ => {}
            }
        }
    }

    /// What a function handed over by name answers: `people.map(nameOf)`.
    fn named_answer(&self, function: &DartExpr, given: &[DartType]) -> Option<DartType> {
        let (DartExpr::Ident(_) | DartExpr::Field { .. }) = function else {
            return None;
        };
        let argument = |ty| DartArg {
            name: None,
            value: value_of(ty),
        };
        self.expression_type_hint(&DartExpr::Call {
            callee: Box::new(function.clone()),
            type_args: Vec::new(),
            args: given.iter().map(argument).collect(),
            pos: Position::default(),
        })
    }
}
