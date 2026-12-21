//! Scope-aware free-variable analysis over the AST. The one collector behind
//! every capture mechanism in the compiler — closure cells and `spawn` thunks
//! in the backend, handler-owned `mut` promotion, and the checker's
//! file-scope initialization order — so "what does this expression close over"
//! has exactly one answer. Names bound *inside* the expression (lambda
//! parameters, `let`s in blocks, `match`/`select`/handler pattern bindings)
//! are subtracted; everything else referenced is free.

use crate::{AstNode, Expr, MatchArm, Pattern, Stmt};
use std::collections::{BTreeSet, HashMap};

/// Scope stack with O(1) membership lookup so deep lambda/let chains stay
/// linear instead of scanning bound names at every identifier ([MULTI-HANDLE-MANY]).
#[derive(Default)]
struct Bound {
    counts: HashMap<String, usize>,
    stack: Vec<String>,
    /// A name to watch for, and whether anything bound it.
    watched: Option<(String, bool)>,
}

impl Bound {
    fn len(&self) -> usize {
        self.stack.len()
    }

    fn contains(&self, name: &str) -> bool {
        self.counts.contains_key(name)
    }

    fn push(&mut self, name: String) {
        if let Some((watched, seen)) = &mut self.watched {
            *seen |= *watched == name;
        }
        *self.counts.entry(name.clone()).or_insert(0) += 1;
        self.stack.push(name);
    }

    fn extend(&mut self, names: Vec<String>) {
        for name in names {
            self.push(name);
        }
    }

    fn truncate(&mut self, depth: usize) {
        while self.stack.len() > depth {
            let Some(name) = self.stack.pop() else {
                break;
            };
            if let Some(count) = self.counts.get_mut(&name) {
                if *count <= 1 {
                    let _ = self.counts.remove(&name);
                } else {
                    *count -= 1;
                }
            }
        }
    }
}

/// Collect the free identifiers of `e` into `out` (sorted, deduplicated).
pub fn free_idents(e: &Expr, out: &mut BTreeSet<String>) {
    let mut bound = Bound::default();
    walk(e, &mut bound, out);
}

/// Whether anything inside `e` binds `name`: a lambda parameter, a `let`, a
/// local function or its parameter, or a pattern. A rewrite that renames the
/// free uses of `name` is sound only where nothing does.
#[must_use]
pub fn binds(e: &Expr, name: &str) -> bool {
    let mut bound = Bound {
        watched: Some((name.to_owned(), false)),
        ..Bound::default()
    };
    walk(e, &mut bound, &mut BTreeSet::new());
    bound.watched.is_some_and(|(_, seen)| seen)
}

fn note(name: &str, bound: &Bound, out: &mut BTreeSet<String>) {
    if !bound.contains(name) {
        let _ = out.insert(name.to_string());
    }
}

/// Work item for the iterative free-variable traversal. Keeping traversal state
/// on the heap prevents deep Dart/ML `let`/`match` chains from overflowing
/// small browser Worker stacks (512 KB on iOS `WebKit`).
enum Work<'a> {
    Expr(&'a Expr),
    Note(&'a str),
    Bind(&'a str),
    ScopedExpr(Vec<String>, &'a Expr),
    Truncate(usize),
}

fn push_children<'a>(e: &'a Expr, work: &mut Vec<Work<'a>>) {
    let start = work.len();
    AstNode::Expression(e).for_each_child(|child| {
        if let AstNode::Expression(expression) = child {
            work.push(Work::Expr(expression));
        }
    });
    if let Some(slice) = work.get_mut(start..) {
        slice.reverse();
    }
}

fn push_arms<'a>(arms: &'a [MatchArm], work: &mut Vec<Work<'a>>) {
    for arm in arms.iter().rev() {
        work.push(Work::ScopedExpr(pattern_bindings(&arm.pattern), &arm.body));
    }
}

fn push_block<'a, S: std::borrow::Borrow<Stmt>>(
    statements: &'a [S],
    value: Option<&'a Expr>,
    depth: usize,
    include_fns: bool,
    work: &mut Vec<Work<'a>>,
) {
    work.push(Work::Truncate(depth));
    if let Some(v) = value {
        work.push(Work::Expr(v));
    }
    let fn_names = if include_fns {
        block_fn_names(statements)
    } else {
        Vec::new()
    };
    for s in statements.iter().rev() {
        push_stmt(s.borrow(), &fn_names, include_fns, work);
    }
}

fn push_stmt<'a>(s: &'a Stmt, fn_names: &[String], include_fns: bool, work: &mut Vec<Work<'a>>) {
    match s {
        Stmt::Let { name, value, .. } => {
            work.push(Work::Bind(name));
            work.push(Work::Expr(value));
        }
        Stmt::Function {
            name,
            parameters,
            body,
            ..
        } if include_fns => {
            let mut locals = fn_names.to_vec();
            locals.extend(parameters.iter().map(|p| p.name.clone()));
            work.push(Work::Bind(name));
            work.push(Work::ScopedExpr(locals, body));
        }
        Stmt::Assignment { name, value, .. } => {
            // An assignment writes the existing binding; its target is a free
            // use even when the replacement never reads it.
            work.push(Work::Expr(value));
            work.push(Work::Note(name));
        }
        Stmt::Expr { value, .. } => work.push(Work::Expr(value)),
        _ => {}
    }
}

fn run(mut work: Vec<Work<'_>>, bound: &mut Bound, out: &mut BTreeSet<String>) {
    while let Some(item) = work.pop() {
        match item {
            Work::Expr(e) => step_expr(e, bound, out, &mut work),
            Work::Note(name) => note(name, bound, out),
            Work::Bind(name) => bound.push(name.to_owned()),
            Work::ScopedExpr(names, expr) => {
                work.push(Work::Truncate(bound.len()));
                bound.extend(names);
                work.push(Work::Expr(expr));
            }
            Work::Truncate(depth) => bound.truncate(depth),
        }
    }
}

fn step_expr<'a>(
    e: &'a Expr,
    bound: &mut Bound,
    out: &mut BTreeSet<String>,
    work: &mut Vec<Work<'a>>,
) {
    match e {
        Expr::Identifier(name) => note(name, bound, out),
        Expr::Path(path) => note(&path.to_string(), bound, out),
        Expr::Lambda {
            parameters, body, ..
        } => {
            let names = parameters.iter().map(|p| p.name.clone()).collect();
            work.push(Work::ScopedExpr(names, body));
        }
        Expr::Match { value, arms } => {
            push_arms(arms, work);
            work.push(Work::Expr(value));
        }
        Expr::Select { operations, arms } => {
            push_arms(arms, work);
            let start = work.len();
            for operand in operations.iter().flat_map(crate::SelectOperation::operands) {
                work.push(Work::Expr(operand));
            }
            if let Some(slice) = work.get_mut(start..) {
                slice.reverse();
            }
        }
        Expr::Block {
            statements, value, ..
        } => push_block(statements, value.as_deref(), bound.len(), true, work),
        // A constructor spelling can name a local record update. Consumers
        // filter actual type names against locals; an update's base is a read.
        Expr::TypeConstructor { name, fields, .. }
        | Expr::Update {
            record: name,
            fields,
        } => {
            note(name, bound, out);
            for field in fields.iter().rev() {
                work.push(Work::Expr(&field.value));
            }
        }
        // An effect form may name a capability binding: that name is read
        // ([EFFECTS-INSTANCE]). An effect declaration's name binds nothing.
        Expr::Perform { effect, .. } | Expr::Mask { effect, .. } => {
            note(crate::effect_name::base(effect), bound, out);
            push_children(e, work);
        }
        Expr::Handler {
            effect,
            arms,
            body,
            return_clause,
            finally,
            ..
        } => {
            note(crate::effect_name::base(effect), bound, out);
            for clause in finally.iter().chain(return_clause) {
                work.push(Work::Expr(clause));
            }
            work.push(Work::Expr(body));
            for arm in arms.iter().rev() {
                work.push(Work::ScopedExpr(arm.params.clone(), &arm.body));
            }
        }
        _ => push_children(e, work),
    }
}

fn walk(e: &Expr, bound: &mut Bound, out: &mut BTreeSet<String>) {
    run(vec![Work::Expr(e)], bound, out);
}

/// Free identifiers of a block continuation (`statements`, then the tail
/// `value`) — the liveness query behind last-use drops [GC-ARC-PERCEUS].
pub fn free_idents_of_stmts<S: std::borrow::Borrow<Stmt>>(
    statements: &[S],
    value: Option<&Expr>,
    out: &mut BTreeSet<String>,
) {
    let mut bound = Bound::default();
    let mut work = Vec::new();
    push_block(statements, value, 0, false, &mut work);
    run(work, &mut bound, out);
}

fn block_fn_names<S: std::borrow::Borrow<Stmt>>(statements: &[S]) -> Vec<String> {
    statements
        .iter()
        .filter_map(|s| match s.borrow() {
            Stmt::Function { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Every name a pattern binds in its arm's scope.
#[must_use]
pub fn pattern_bindings(p: &Pattern) -> Vec<String> {
    match p {
        Pattern::Wildcard | Pattern::Literal(_) => Vec::new(),
        Pattern::Constructor {
            fields,
            sub_patterns,
            ..
        } => {
            let mut names = if sub_patterns.is_empty() {
                fields.clone()
            } else {
                Vec::new()
            };
            for sp in sub_patterns {
                names.extend(pattern_bindings(sp));
            }
            names
        }
        Pattern::TypeAnnotated { name, .. } => vec![name.clone()],
        Pattern::Structural { fields, .. } => fields
            .iter()
            .flat_map(|(_, slot)| pattern_bindings(slot))
            .collect(),
        Pattern::List { elements, rest } => {
            let mut names: Vec<String> = elements.iter().flat_map(pattern_bindings).collect();
            names.extend(rest.clone());
            names
        }
        // Every alternative binds the same names ([PATTERN-OR-BINDINGS]).
        Pattern::Or(alternatives) => alternatives.first().map_or_default(pattern_bindings),
        Pattern::Binding(n) => vec![n.clone()],
    }
}
