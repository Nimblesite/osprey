//! [OPT-LOOP-RECORD-SPLIT] A loop that rebuilds a record of numbers on every
//! step keeps each field in a parameter of its own (#565).
//!
//! ```text
//! fn step(i, s) = match i < n {            fn step(i, s: State) = step$split(i, s.sum, s.last)
//!     true => step(i + 1, State {          fn step$split(i, s$sum, s$last) = match i < n {
//!         sum: s.sum + x, last: x })           true => step$split(i + 1, s$sum + x, x)
//!     false => s                               false => State { sum: s$sum, last: s$last }
//! }                                        }
//! ```
//!
//! The loop on the right allocates nothing: the backend turns its self-call
//! into a jump and its parameters into registers. The record is built once,
//! where the loop hands it back.
//!
//! The rewrite is syntactic and checks its own work. It applies to a record
//! type whose fields are all `int`, `float` or `bool`, so a field holds no
//! reference and reading it early changes nothing. The function keeps its name
//! and signature; every use the rewrite does not recognise still calls it.
//! When the rewritten body still names the record parameter, the function is
//! left exactly as written.

mod emit;
mod folds;
mod fusion;
mod tails;

use crate::freevars::{binds, free_idents};
use crate::{mutate, AstNode, Expr, FieldAssignment, Parameter, Program, Stmt};
use emit::{worker, wrapper};
use std::collections::{BTreeSet, HashMap};

/// Field types that are plain machine values.
const SCALARS: [&str; 3] = ["int", "float", "bool"];
/// Suffix of the loop a function is split into.
const LOOP_SUFFIX: &str = "$split";
/// A program is rewritten until nothing changes, at most this many times: one
/// pass splits one record parameter of each function.
const MAX_PASSES: usize = 4;

/// Record types of numbers: name to field names in layout order.
type Records = HashMap<String, Vec<String>>;

/// One record parameter being split.
struct Split<'a> {
    function: &'a str,
    worker: String,
    record: &'a str,
    type_name: &'a str,
    fields: &'a [String],
    index: usize,
    arity: usize,
}

impl Split<'_> {
    fn local(&self, field: &str) -> String {
        format!("{}${field}", self.record)
    }

    fn locals(&self) -> Vec<Expr> {
        self.fields
            .iter()
            .map(|field| Expr::Identifier(self.local(field)))
            .collect()
    }
}

/// `program` with every qualifying loop split, or `None` when none qualifies.
#[must_use]
pub fn split(program: &Program) -> Option<Program> {
    let fused = fusion::fuse(program);
    let fused = tails::straighten(fused.as_ref().unwrap_or(program)).or(fused);
    let program = fused.as_ref().unwrap_or(program);
    let records = scalar_records(program);
    if records.is_empty() {
        return fused;
    }
    let mut current = folds::lift(program, &records);
    for _ in 0..MAX_PASSES {
        match split_once(current.as_ref().unwrap_or(program), &records) {
            Some(next) => current = Some(next),
            None => break,
        }
    }
    current.or(fused)
}

fn scalar_records(program: &Program) -> Records {
    program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Type {
                name,
                type_params,
                variants,
                alias: None,
                validation_func: None,
                ..
            } if type_params.is_empty() => scalar_fields(name, variants),
            _ => None,
        })
        .collect()
}

fn scalar_fields(name: &str, variants: &[crate::TypeVariant]) -> Option<(String, Vec<String>)> {
    let [variant] = variants else {
        return None;
    };
    let plain = variant.name == name
        && !variant.fields.is_empty()
        && variant
            .fields
            .iter()
            .all(|field| field.constraint.is_none() && SCALARS.contains(&field.ty.as_str()));
    plain.then(|| {
        let fields = variant.fields.iter().map(|f| f.name.clone()).collect();
        (name.to_owned(), fields)
    })
}

/// Every function, extern and `let` name the program declares at the top
/// level: any of them can shadow a builtin a rewrite relies on.
fn top_level_names(program: &Program) -> BTreeSet<&str> {
    program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Function { name, .. } | Stmt::Extern { name, .. } | Stmt::Let { name, .. } => {
                Some(name.as_str())
            }
            _ => None,
        })
        .collect()
}

fn split_once(program: &Program, records: &Records) -> Option<Program> {
    let taken = top_level_names(program);
    let mut statements = Vec::with_capacity(program.statements.len());
    let mut changed = false;
    for statement in &program.statements {
        match split_function(statement, records, &taken) {
            Some((wrapper, worker)) => {
                statements.extend([wrapper, worker]);
                changed = true;
            }
            None => statements.push(statement.clone()),
        }
    }
    changed.then(|| Program {
        statements,
        ..program.clone()
    })
}

fn split_function(
    statement: &Stmt,
    records: &Records,
    taken: &BTreeSet<&str>,
) -> Option<(Stmt, Stmt)> {
    let Stmt::Function {
        name,
        type_params,
        parameters,
        body,
        ..
    } = statement
    else {
        return None;
    };
    let worker = format!("{name}{LOOP_SUFFIX}");
    let simple = type_params.is_empty()
        && name != "main"
        && !taken.contains(worker.as_str())
        && parameters
            .iter()
            .all(|p| !p.inline_constraint && p.name != *name)
        && !binds(body, name);
    if !simple {
        return None;
    }
    (0..parameters.len()).find_map(|index| {
        let (type_name, fields) = record_passed(name, parameters, index, body, records)?;
        let split = Split {
            function: name,
            worker: worker.clone(),
            record: &parameters.get(index)?.name,
            type_name,
            fields,
            index,
            arity: parameters.len(),
        };
        rewritten(statement, &split)
    })
}

/// The record type the loop rebuilds for parameter `index`: the one a self-call
/// constructs there, or the declared one a self-call updates there.
fn record_passed<'a>(
    function: &str,
    parameters: &[Parameter],
    index: usize,
    body: &Expr,
    records: &'a Records,
) -> Option<(&'a str, &'a [String])> {
    let parameter = parameters.get(index)?;
    let declared = parameter
        .ty
        .as_ref()
        .and_then(|ty| records.get_key_value(&ty.name));
    let mut found = None;
    each_expression(body, &mut |expression| {
        let passed = self_call(expression, function, parameters.len())
            .and_then(|arguments| arguments.get(index));
        let built = match passed {
            Some(Expr::TypeConstructor {
                name,
                type_args,
                fields,
            }) if type_args.is_empty() => records
                .get_key_value(name)
                .filter(|(_, layout)| in_layout_order(fields, layout, true))
                .or_else(|| declared.filter(|_| *name == parameter.name)),
            Some(Expr::Update { record, .. }) if *record == parameter.name => declared,
            _ => None,
        };
        found = found.or(built);
    });
    found.map(|(name, layout)| (name.as_str(), layout.as_slice()))
}

fn each_expression(expression: &Expr, visit: &mut impl FnMut(&Expr)) {
    crate::with_stack(|| {
        visit(expression);
        AstNode::Expression(expression).for_each_child(|child| each_node(child, visit));
    });
}

fn each_node(node: AstNode<'_>, visit: &mut impl FnMut(&Expr)) {
    match node {
        AstNode::Expression(expression) => each_expression(expression, visit),
        AstNode::Statement(_) => node.for_each_child(|child| each_node(child, visit)),
    }
}

/// The arguments of a plain positional call of `function` with every argument.
fn self_call<'a>(expression: &'a Expr, function: &str, arity: usize) -> Option<&'a [Expr]> {
    match expression {
        Expr::Call {
            function: callee,
            arguments,
            named_arguments,
        } if named_arguments.is_empty()
            && arguments.len() == arity
            && matches!(callee.as_ref(), Expr::Identifier(id) if id == function) =>
        {
            Some(arguments)
        }
        _ => None,
    }
}

/// Whether `fields` name declared fields once each in layout order, so reading
/// them as separate values keeps the order they are computed in; `all` also
/// requires every declared field.
fn in_layout_order(fields: &[FieldAssignment], declared: &[String], all: bool) -> bool {
    let mut next = 0;
    for field in fields {
        match declared
            .iter()
            .skip(next)
            .position(|name| *name == field.name)
        {
            Some(skipped) if !all || skipped == 0 => next += skipped + 1,
            _ => return false,
        }
    }
    !all || next == declared.len()
}

fn rewritten(statement: &Stmt, split: &Split<'_>) -> Option<(Stmt, Stmt)> {
    let Stmt::Function {
        parameters, body, ..
    } = statement
    else {
        return None;
    };
    let locals: Vec<String> = split.fields.iter().map(|f| split.local(f)).collect();
    let mut used = BTreeSet::new();
    free_idents(body, &mut used);
    let reserved = format!("{}$arg", split.function);
    let fresh = !used.iter().any(|name| name.starts_with(&reserved))
        && locals.iter().all(|local| {
            !used.contains(local)
                && !binds(body, local)
                && parameters.iter().all(|p| p.name != *local)
        });
    if !fresh || binds(body, split.record) {
        return None;
    }
    let mut loop_body = body.clone();
    rewrite(&mut loop_body, split);
    let mut left = BTreeSet::new();
    free_idents(&loop_body, &mut left);
    if left.contains(split.record) || !left.contains(&split.worker) {
        return None;
    }
    Some((
        wrapper(statement, split),
        worker(statement, split, loop_body, &locals),
    ))
}

fn rewrite(expression: &mut Expr, split: &Split<'_>) {
    crate::with_stack(|| {
        if let Some(replacement) = replaced(expression, split) {
            *expression = replacement;
        }
        if !matches!(expression, Expr::Identifier(_)) {
            mutate::children_mut(expression, &mut |child| rewrite(child, split));
        }
    });
}

fn replaced(expression: &Expr, split: &Split<'_>) -> Option<Expr> {
    match expression {
        Expr::FieldAccess { target, field }
            if is_record(target, split) && split.fields.contains(field) =>
        {
            Some(Expr::Identifier(split.local(field)))
        }
        Expr::Identifier(id) if id == split.record => Some(rebuilt(split, &[])),
        Expr::Update { record, fields }
        | Expr::TypeConstructor {
            name: record,
            fields,
            ..
        } if record == split.record && in_layout_order(fields, split.fields, false) => {
            Some(rebuilt(split, fields))
        }
        Expr::Call { .. } => loop_call(expression, split),
        _ => None,
    }
}

fn is_record(target: &Expr, split: &Split<'_>) -> bool {
    matches!(target, Expr::Identifier(id) if id == split.record)
}

/// One value per field: the `changed` one, else the field's own parameter.
fn updated(split: &Split<'_>, changed: &[FieldAssignment]) -> Vec<Expr> {
    split
        .fields
        .iter()
        .map(|name| {
            changed
                .iter()
                .find(|field| field.name == *name)
                .map_or_else(
                    || Expr::Identifier(split.local(name)),
                    |field| field.value.clone(),
                )
        })
        .collect()
}

/// The record built from its field parameters, with `changed` fields replaced.
fn rebuilt(split: &Split<'_>, changed: &[FieldAssignment]) -> Expr {
    let fields = split
        .fields
        .iter()
        .zip(updated(split, changed))
        .map(|(name, value)| FieldAssignment {
            name: name.clone(),
            value,
        })
        .collect();
    Expr::TypeConstructor {
        name: split.type_name.to_owned(),
        type_args: Vec::new(),
        fields,
    }
}

/// A self-call that hands the record on, or builds its next value, as a call of
/// the loop with one argument per field.
fn loop_call(expression: &Expr, split: &Split<'_>) -> Option<Expr> {
    let arguments = self_call(expression, split.function, split.arity)?;
    let passed = match arguments.get(split.index)? {
        Expr::TypeConstructor {
            name,
            type_args,
            fields,
        } if name == split.type_name
            && type_args.is_empty()
            && in_layout_order(fields, split.fields, true) =>
        {
            fields.iter().map(|field| field.value.clone()).collect()
        }
        Expr::Update { record, fields }
        | Expr::TypeConstructor {
            name: record,
            fields,
            ..
        } if record == split.record && in_layout_order(fields, split.fields, false) => {
            updated(split, fields)
        }
        argument if is_record(argument, split) => split.locals(),
        _ => return Some(bound_call(arguments, split)),
    };
    Some(call(&split.worker, spliced(arguments, split.index, passed)))
}

/// A self-call whose record argument is any other expression: every argument
/// is named first, in order, and the loop reads the record's fields. The call
/// stays a call of the loop, so a loop that is a jump stays one.
fn bound_call(arguments: &[Expr], split: &Split<'_>) -> Expr {
    let name = |at: usize| format!("{}$arg{at}", split.function);
    let statements = arguments
        .iter()
        .enumerate()
        .map(|(at, value)| Stmt::Let {
            name: name(at),
            mutable: false,
            ty: None,
            value: value.clone(),
            doc: None,
            position: None,
        })
        .collect();
    let named: Vec<Expr> = (0..arguments.len())
        .map(|at| Expr::Identifier(name(at)))
        .collect();
    let fields = split.fields.iter().map(|field| Expr::FieldAccess {
        target: Box::new(Expr::Identifier(name(split.index))),
        field: field.clone(),
    });
    Expr::Block {
        statements,
        value: Some(Box::new(call(
            &split.worker,
            spliced(&named, split.index, fields.collect()),
        ))),
        position: None,
    }
}

fn spliced(arguments: &[Expr], index: usize, passed: Vec<Expr>) -> Vec<Expr> {
    let mut all: Vec<Expr> = arguments.iter().take(index).cloned().collect();
    all.extend(passed);
    all.extend(arguments.iter().skip(index + 1).cloned());
    all
}

fn call(function: &str, arguments: Vec<Expr>) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier(function.to_owned())),
        arguments,
        named_arguments: Vec::new(),
    }
}
