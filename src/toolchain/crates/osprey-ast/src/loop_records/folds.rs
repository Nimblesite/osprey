//! A fold whose step builds a record of numbers, written out as the loop the
//! split takes [OPT-LOOP-RECORD-SPLIT] (#565).
//!
//! ```text
//! fn run(xs, gain) =                     fn run(xs, gain) = {
//!     foldList(xs, State { .. },             let run$fold0$xs = xs
//!         fn(s, x) => State { .. })          run$fold0(run$fold0$xs, 0, listLength(run$fold0$xs), State { .. }, gain)
//!                                        }
//!                                        fn run$fold0(run$fold0$xs, run$fold0$i, run$fold0$n, s, run$fold0$c0) =
//!                                            match run$fold0$i < run$fold0$n {
//!                                                true => match listGet(run$fold0$xs, run$fold0$i) {
//!                                                    Success(value = x) => { let gain = run$fold0$c0
//!                                                        run$fold0(run$fold0$xs, satAdd(run$fold0$i, 1), run$fold0$n, State { .. }, run$fold0$c0) }
//!                                                    _ => s }
//!                                                false => s }
//! ```
//!
//! The step's own names keep their meaning: the loop's counters and the values
//! it closes over travel under names no program can write, and each closed-over
//! value is named again at the top of the step. `fold` is written out only over
//! a literal `range(a, b)`.

use super::{each_expression, in_layout_order, Records};
use crate::freevars::{binds, free_idents};
use crate::{mutate, Expr, MatchArm, Parameter, Pattern, Program, Stmt};
use std::collections::BTreeSet;

/// Builtins the written-out loop calls; a function that binds one is left alone.
const USED: [&str; 6] = [
    "fold",
    "foldList",
    "range",
    "listGet",
    "listLength",
    "satAdd",
];

/// One function whose folds are being written out.
struct Lift<'a> {
    enclosing: &'a str,
    parameters: &'a [Parameter],
    body: &'a Expr,
    records: &'a Records,
    taken: &'a BTreeSet<&'a str>,
    mutable: BTreeSet<String>,
    made: Vec<Stmt>,
}

/// The pieces of one fold.
pub(super) struct Fold<'a> {
    pub(super) list: Option<&'a Expr>,
    bounds: Option<(&'a Expr, &'a Expr)>,
    initial: &'a Expr,
    pub(super) accumulator: &'a Parameter,
    pub(super) item: &'a Parameter,
    pub(super) step: &'a Expr,
}

/// `program` with every qualifying fold written out, or `None` when none is.
pub(super) fn lift(program: &Program, records: &Records) -> Option<Program> {
    let taken = super::top_level_names(program);
    let mut statements = Vec::with_capacity(program.statements.len());
    let mut changed = false;
    for statement in &program.statements {
        let lifted = lift_function(statement, records, &taken);
        changed |= lifted.len() > 1;
        statements.extend(lifted);
    }
    changed.then(|| Program {
        statements,
        ..program.clone()
    })
}

fn lift_function(statement: &Stmt, records: &Records, taken: &BTreeSet<&str>) -> Vec<Stmt> {
    let Stmt::Function {
        name,
        parameters,
        body,
        type_params,
        ..
    } = statement
    else {
        return vec![statement.clone()];
    };
    // A fold lifted out of a generic function would name its type parameters
    // where nothing binds them.
    if !type_params.is_empty() {
        return vec![statement.clone()];
    }
    let rebound = USED
        .iter()
        .any(|used| binds(body, used) || parameters.iter().any(|p| p.name == *used));
    if rebound || taken.iter().any(|other| USED.contains(other)) {
        return vec![statement.clone()];
    }
    let mut lift = Lift {
        enclosing: name,
        parameters,
        body,
        records,
        taken,
        mutable: mutable_names(body),
        made: Vec::new(),
    };
    let mut rewritten = statement.clone();
    if let Stmt::Function { body, .. } = &mut rewritten {
        lift.rewrite(body);
    }
    if lift.made.is_empty() {
        return vec![statement.clone()];
    }
    let mut all = vec![rewritten];
    all.append(&mut lift.made);
    all
}

pub(super) fn mutable_names(body: &Expr) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    each_expression(body, &mut |expression| {
        if let Expr::Block { statements, .. } = expression {
            names.extend(statements.iter().filter_map(|statement| match statement {
                Stmt::Let {
                    name,
                    mutable: true,
                    ..
                } => Some(name.clone()),
                _ => None,
            }));
        }
    });
    names
}

impl Lift<'_> {
    fn rewrite(&mut self, expression: &mut Expr) {
        crate::with_stack(|| {
            mutate::children_mut(expression, &mut |child| self.rewrite(child));
            if let Some(replacement) = self.written_out(expression) {
                *expression = replacement;
            }
        });
    }

    /// The call that replaces a fold, after its loop is added to `made`.
    fn written_out(&mut self, expression: &Expr) -> Option<Expr> {
        let fold = fold_of(expression)?;
        if !builds_record(fold.step, self.records) {
            return None;
        }
        let name = format!("{}$fold{}", self.enclosing, self.made.len());
        let captured = self.captured(&fold, &name)?;
        if self.taken.contains(name.as_str()) {
            return None;
        }
        let names = Names::new(&name, captured.len());
        self.made.push(loop_function(&fold, &names, &captured));
        Some(first_call(&fold, &names, &captured))
    }

    /// The enclosing function's values the step reads, or `None` when the step
    /// cannot move out: it writes one of them, or uses a name kept for the loop.
    fn captured(&self, fold: &Fold<'_>, name: &str) -> Option<Vec<String>> {
        let mut free = BTreeSet::new();
        free_idents(fold.step, &mut free);
        let _ = free.remove(&fold.accumulator.name);
        let _ = free.remove(&fold.item.name);
        let reserved = free.iter().any(|used| used.starts_with(name))
            || binds(fold.step, &fold.accumulator.name)
            || fold.accumulator.name == fold.item.name;
        let local = |used: &String| {
            self.parameters.iter().any(|p| p.name == *used) || binds(self.body, used)
        };
        let captured: Vec<String> = free.into_iter().filter(local).collect();
        (!reserved && captured.iter().all(|used| !self.mutable.contains(used))).then_some(captured)
    }
}

/// `foldList(list, initial, fn(acc, item) => step)`, or the same `fold` over a
/// literal `range(low, high)`.
pub(super) fn fold_of(expression: &Expr) -> Option<Fold<'_>> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = expression
    else {
        return None;
    };
    let [source, initial, Expr::Lambda {
        parameters, body, ..
    }] = arguments.as_slice()
    else {
        return None;
    };
    let [accumulator, item] = parameters.as_slice() else {
        return None;
    };
    let (list, bounds) = match function.as_ref() {
        Expr::Identifier(id) if id == "foldList" => (Some(source), None),
        Expr::Identifier(id) if id == "fold" => (None, Some(range_bounds(source)?)),
        _ => return None,
    };
    // A constrained parameter keeps its check only where it is written.
    let plain = !accumulator.inline_constraint && !item.inline_constraint;
    (plain && named_arguments.is_empty()).then_some(Fold {
        list,
        bounds,
        initial,
        accumulator,
        item,
        step: body,
    })
}

fn range_bounds(source: &Expr) -> Option<(&Expr, &Expr)> {
    match source {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty()
            && matches!(function.as_ref(), Expr::Identifier(id) if id == "range") =>
        {
            match arguments.as_slice() {
                [low, high] => Some((low, high)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a result of `step` is a record of numbers built in layout order.
fn builds_record(step: &Expr, records: &Records) -> bool {
    match step {
        Expr::Block {
            value: Some(value), ..
        } => builds_record(value, records),
        Expr::Match { arms, .. } => arms.iter().any(|arm| builds_record(&arm.body, records)),
        Expr::TypeConstructor {
            name,
            type_args,
            fields,
        } => {
            type_args.is_empty()
                && records
                    .get(name)
                    .is_some_and(|layout| in_layout_order(fields, layout, true))
        }
        _ => false,
    }
}

/// The names the loop keeps to itself.
struct Names {
    function: String,
    list: String,
    index: String,
    end: String,
    captured: Vec<String>,
}

impl Names {
    fn new(function: &str, captured: usize) -> Self {
        Self {
            function: function.to_owned(),
            list: format!("{function}$xs"),
            index: format!("{function}$i"),
            end: format!("{function}$n"),
            captured: (0..captured)
                .map(|at| format!("{function}$c{at}"))
                .collect(),
        }
    }

    /// The loop's arguments around its counter and accumulator.
    fn call(&self, list: Option<Expr>, index: Expr, end: Expr, accumulator: Expr) -> Expr {
        let mut arguments: Vec<Expr> = list.into_iter().collect();
        arguments.extend([index, end, accumulator]);
        arguments.extend(self.captured.iter().map(|name| ident(name)));
        call(&self.function, arguments)
    }
}

pub(super) fn ident(name: &str) -> Expr {
    Expr::Identifier(name.to_owned())
}

fn call(function: &str, arguments: Vec<Expr>) -> Expr {
    Expr::Call {
        function: Box::new(ident(function)),
        arguments,
        named_arguments: Vec::new(),
    }
}

pub(super) fn binding(name: &str, value: Expr) -> Stmt {
    Stmt::Let {
        name: name.to_owned(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: None,
    }
}

pub(super) fn block(statements: Vec<Stmt>, value: Expr) -> Expr {
    Expr::Block {
        statements,
        value: Some(Box::new(value)),
        position: None,
    }
}

pub(super) fn arm(pattern: Pattern, body: Expr) -> MatchArm {
    MatchArm { pattern, body }
}

/// The fold as a call of its loop: the source and the initial value are
/// computed once, in the order the fold computed them.
fn first_call(fold: &Fold<'_>, names: &Names, captured: &[String]) -> Expr {
    let outer = Names {
        captured: captured.to_vec(),
        ..Names::new(&names.function, 0)
    };
    match (fold.list, fold.bounds) {
        (Some(list), _) => block(
            vec![binding(&names.list, list.clone())],
            outer.call(
                Some(ident(&names.list)),
                Expr::Integer(0),
                call("listLength", vec![ident(&names.list)]),
                fold.initial.clone(),
            ),
        ),
        (None, Some((low, high))) => {
            outer.call(None, low.clone(), high.clone(), fold.initial.clone())
        }
        (None, None) => fold.initial.clone(),
    }
}

fn loop_function(fold: &Fold<'_>, names: &Names, captured: &[String]) -> Stmt {
    let plain = |name: &String| Parameter {
        name: name.clone(),
        ty: None,
        inline_constraint: false,
    };
    let mut parameters: Vec<Parameter> = fold.list.iter().map(|_| plain(&names.list)).collect();
    parameters.extend([
        plain(&names.index),
        plain(&names.end),
        fold.accumulator.clone(),
    ]);
    parameters.extend(names.captured.iter().map(plain));
    let more = Expr::Binary {
        op: "<".to_owned(),
        left: Box::new(ident(&names.index)),
        right: Box::new(ident(&names.end)),
        position: None,
    };
    let done = || ident(&fold.accumulator.name);
    let arms = vec![
        arm(
            Pattern::Literal(Box::new(Expr::Bool(true))),
            step(fold, names, captured),
        ),
        arm(Pattern::Literal(Box::new(Expr::Bool(false))), done()),
    ];
    Stmt::Function {
        name: names.function.clone(),
        type_params: Vec::new(),
        parameters,
        return_type: None,
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body: Expr::Match {
            value: Box::new(more),
            arms,
        },
        doc: None,
        position: None,
    }
}

/// One step: name the item and the closed-over values, then run the fold's
/// step with each result handed to the next turn of the loop.
fn step(fold: &Fold<'_>, names: &Names, captured: &[String]) -> Expr {
    let mut body = fold.step.clone();
    let next = call("satAdd", vec![ident(&names.index), Expr::Integer(1)]);
    into_results(&mut body, &|result| {
        let list = fold.list.map(|_| ident(&names.list));
        names.call(list, next.clone(), ident(&names.end), result)
    });
    let mut statements: Vec<Stmt> = captured
        .iter()
        .zip(&names.captured)
        .map(|(name, kept)| binding(name, ident(kept)))
        .collect();
    if fold.list.is_none() {
        statements.insert(0, binding(&fold.item.name, ident(&names.index)));
        return block(statements, body);
    }
    let found = Pattern::Constructor {
        name: "Success".to_owned(),
        fields: vec!["value".to_owned()],
        sub_patterns: vec![Pattern::Binding(fold.item.name.clone())],
    };
    Expr::Match {
        value: Box::new(call(
            "listGet",
            vec![ident(&names.list), ident(&names.index)],
        )),
        arms: vec![
            arm(found, block(statements, body)),
            arm(Pattern::Wildcard, ident(&fold.accumulator.name)),
        ],
    }
}

/// Replace each value `expression` can end in with `wrap` of it.
fn into_results(expression: &mut Expr, wrap: &impl Fn(Expr) -> Expr) {
    match expression {
        Expr::Block {
            value: Some(value), ..
        } => into_results(value, wrap),
        Expr::Match { arms, .. } => {
            for arm in arms {
                into_results(&mut arm.body, wrap);
            }
        }
        _ => *expression = wrap(std::mem::replace(expression, Expr::Integer(0))),
    }
}
