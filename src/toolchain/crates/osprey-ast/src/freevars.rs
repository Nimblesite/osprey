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

/// Run `f` with `names` pushed onto the bound stack, restoring it after.
fn scoped(
    bound: &mut Bound,
    names: Vec<String>,
    out: &mut BTreeSet<String>,
    f: impl FnOnce(&mut Bound, &mut BTreeSet<String>),
) {
    let depth = bound.len();
    bound.extend(names);
    f(bound, out);
    bound.truncate(depth);
}

fn walk(e: &Expr, bound: &mut Bound, out: &mut BTreeSet<String>) {
    crate::with_stack(|| match e {
        Expr::Identifier(name) => note(name, bound, out),
        Expr::Path(path) => note(&path.to_string(), bound, out),
        Expr::Lambda {
            parameters, body, ..
        } => {
            let names = parameters.iter().map(|p| p.name.clone()).collect();
            scoped(bound, names, out, |b, o| walk(body, b, o));
        }
        Expr::Match { value, arms } => {
            walk(value, bound, out);
            walk_arms(arms, bound, out);
        }
        Expr::Select { operations, arms } => {
            for operand in operations.iter().flat_map(crate::SelectOperation::operands) {
                walk(operand, bound, out);
            }
            walk_arms(arms, bound, out);
        }
        Expr::Block {
            statements, value, ..
        } => walk_block(statements, value.as_deref(), bound, out, true),
        // A constructor spelling can name a local record update. Consumers
        // filter actual type names against locals; an update's base is a read.
        Expr::TypeConstructor { name, fields, .. }
        | Expr::Update {
            record: name,
            fields,
        } => {
            note(name, bound, out);
            walk_slice(fields, bound, out, |field| &field.value);
        }
        // An effect form may name a capability binding: that name is read
        // ([EFFECTS-INSTANCE]). An effect declaration's name binds nothing.
        Expr::Perform { effect, .. } | Expr::Mask { effect, .. } => {
            note(crate::effect_name::base(effect), bound, out);
            walk_children(e, bound, out);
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
            for arm in arms {
                scoped(bound, arm.params.clone(), out, |b, o| walk(&arm.body, b, o));
            }
            walk(body, bound, out);
            for clause in return_clause.iter().chain(finally) {
                walk(clause, bound, out);
            }
        }
        _ => walk_children(e, bound, out),
    });
}

/// Walk every expression child of `e` under the current bindings.
fn walk_children(e: &Expr, bound: &mut Bound, out: &mut BTreeSet<String>) {
    AstNode::Expression(e).for_each_child(|child| {
        if let AstNode::Expression(expression) = child {
            walk(expression, bound, out);
        }
    });
}

/// Free identifiers of a block continuation (`statements`, then the tail
/// `value`) — the liveness query behind last-use drops [GC-ARC-PERCEUS].
pub fn free_idents_of_stmts<S: std::borrow::Borrow<Stmt>>(
    statements: &[S],
    value: Option<&Expr>,
    out: &mut BTreeSet<String>,
) {
    let mut bound = Bound::default();
    walk_block(statements, value, &mut bound, out, false);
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

/// `let`s bind for the *rest* of the block, so statements thread the bound
/// stack left to right and the whole block's bindings pop together.
fn walk_block<S: std::borrow::Borrow<Stmt>>(
    statements: &[S],
    value: Option<&Expr>,
    bound: &mut Bound,
    out: &mut BTreeSet<String>,
    include_fns: bool,
) {
    let depth = bound.len();
    let fn_names = if include_fns {
        block_fn_names(statements)
    } else {
        Vec::new()
    };
    for s in statements {
        match s.borrow() {
            Stmt::Let { name, value, .. } => {
                walk(value, bound, out);
                bound.push(name.clone());
            }
            Stmt::Function {
                name,
                parameters,
                body,
                ..
            } if include_fns => {
                let mut locals = fn_names.clone();
                locals.extend(parameters.iter().map(|p| p.name.clone()));
                scoped(bound, locals, out, |b, o| walk(body, b, o));
                bound.push(name.clone());
            }
            Stmt::Assignment { name, value, .. } => {
                // An assignment writes the existing binding; its target is a
                // free use just as surely as an identifier on the RHS. Handler
                // arms need this to capture `cell` in `cell = replacement`
                // even when the replacement expression never reads `cell`.
                note(name, bound, out);
                walk(value, bound, out);
            }
            Stmt::Expr { value, .. } => walk(value, bound, out),
            _ => {}
        }
    }
    if let Some(v) = value {
        walk(v, bound, out);
    }
    bound.truncate(depth);
}

fn walk_arms(arms: &[MatchArm], bound: &mut Bound, out: &mut BTreeSet<String>) {
    for arm in arms {
        let names = pattern_bindings(&arm.pattern);
        scoped(bound, names, out, |b, o| walk(&arm.body, b, o));
    }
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

/// Recurse into each element of `items`, projecting it to its sub-expression
/// with `pick`. The one place the free-variable walker fans out over a
/// collection node, threading `bound`/`out` through [`crate::walk_each`].
fn walk_slice<T>(
    items: &[T],
    bound: &mut Bound,
    out: &mut BTreeSet<String>,
    pick: impl Fn(&T) -> &Expr,
) {
    crate::walk_each(items, &mut (bound, out), pick, |e, (b, o)| walk(e, b, o));
}
