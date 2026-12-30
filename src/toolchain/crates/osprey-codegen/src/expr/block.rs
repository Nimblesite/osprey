//! Function bodies share their frame scope; nested blocks own a lexical scope.
//! Implements [DEBUGGER-BLOCK-SCOPES].
use super::{gen_expr, Codegen, Expr, Position, Result, Stmt, Value};

pub(crate) fn gen_body(cg: &mut Codegen, body: &Expr) -> Result<Value> {
    let is_tail = std::mem::take(&mut cg.tail.position);
    let value = if let Expr::Block {
        statements,
        value,
        position,
    } = body
    {
        gen_block_contents(cg, statements, value.as_deref(), *position, |cg, e| {
            cg.tail.position = is_tail;
            gen_expr(cg, e)
        })
    } else {
        gen_tail_body(cg, body, is_tail)
    }?;
    let _ = cg.set_debug_position(crate::stmt::tail_position(body));
    Ok(value)
}

/// A body that is one expression is its own tail [GC-ARC-PERCEUS].
fn gen_tail_body(
    cg: &mut Codegen,
    body: &Expr,
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    crate::arc::scope_parameters(cg);
    crate::arc::begin_moves(cg, body, &std::collections::BTreeSet::new());
    cg.tail.position = is_tail;
    let value = gen_expr(cg, body);
    cg.tail.position = crate::tco::TailPosition::default();
    crate::arc::end_moves(cg);
    value
}

pub(super) fn gen_block_tail(
    cg: &mut Codegen,
    statements: &[Stmt],
    value: Option<&Expr>,
    position: Option<Position>,
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    gen_block_with(cg, statements, value, position, |cg, e| {
        cg.tail.position = is_tail;
        gen_expr(cg, e)
    })
}

pub(crate) fn gen_block_with(
    cg: &mut Codegen,
    statements: &[Stmt],
    value: Option<&Expr>,
    position: Option<Position>,
    tail: impl FnOnce(&mut Codegen, &Expr) -> Result<Value>,
) -> Result<Value> {
    let start = statements
        .first()
        .and_then(crate::stmt::stmt_position)
        .or(position);
    cg.with_debug_scope(start, |cg| {
        let result = gen_block_contents(cg, statements, value, position, tail)?;
        if !cg.tail.jumped {
            cg.mark_debug_block_exit(position)?;
        }
        Ok(result)
    })
}

fn gen_block_contents(
    cg: &mut Codegen,
    statements: &[Stmt],
    value: Option<&Expr>,
    position: Option<Position>,
    tail: impl FnOnce(&mut Codegen, &Expr) -> Result<Value>,
) -> Result<Value> {
    // A child scope preserves outer bindings across nested blocks [BLOCK-SCOPE].
    cg.with_local_scope(|cg| {
        crate::arc::scope_parameters(cg);
        let (stmts, fused_tail) = split_fused_tail(cg, statements, value);
        let tail_ref = fused_tail.as_ref().or(value);
        let mut i = 0;
        while let Some(s) = stmts.get(i) {
            if let Some(fused_stmt) = try_fuse_adjacent_stmt(cg, stmts, i, tail_ref) {
                let rest = stmts.get(i + 2..).unwrap_or(&[]);
                lower_block_stmt(cg, &fused_stmt, rest, tail_ref, position)?;
                i += 2;
                continue;
            }
            let rest = stmts.get(i + 1..).unwrap_or(&[]);
            lower_block_stmt(cg, s, rest, tail_ref, position)?;
            i += 1;
        }
        let previous = cg.set_debug_position(position);
        let result = tail_ref.map_or_else(
            || Ok(Value::unit()),
            |e| {
                // Nothing in this block is read after its tail [GC-ARC-PERCEUS].
                crate::arc::begin_moves(cg, e, &std::collections::BTreeSet::new());
                let result = tail(cg, e);
                crate::arc::end_moves(cg);
                result
            },
        );
        cg.restore_debug_position(previous);
        result
    })
}

fn lower_block_stmt(
    cg: &mut Codegen,
    stmt: &Stmt,
    rest: &[Stmt],
    tail: Option<&Expr>,
    position: Option<Position>,
) -> Result<()> {
    crate::arc::begin_statement_moves(cg, stmt, rest, tail.map(|e| (e, position)));
    let lowered = crate::stmt::gen_local_stmt(cg, stmt);
    crate::arc::end_moves(cg);
    lowered?;
    // Last-use drops: names the continuation no longer references die
    // here, not at function end [GC-ARC-PERCEUS].
    crate::arc::release_dead_after(cg, rest, tail);
    Ok(())
}

fn split_fused_tail<'a>(
    cg: &Codegen,
    statements: &'a [Stmt],
    value: Option<&Expr>,
) -> (&'a [Stmt], Option<Expr>) {
    let Some((last, init)) = statements.split_last() else {
        return (statements, None);
    };
    let Some(tail_expr) = value else {
        return (statements, None);
    };
    let Some(fused) = fuse_let_into_match(cg, last, tail_expr) else {
        return (statements, None);
    };
    (init, Some(fused))
}

fn try_fuse_adjacent_stmt(
    cg: &Codegen,
    statements: &[Stmt],
    index: usize,
    tail: Option<&Expr>,
) -> Option<Stmt> {
    let first = statements.get(index)?;
    let Stmt::Let { name, .. } = first else {
        return None;
    };
    let next = statements.get(index + 1)?;
    let rest = statements.get(index + 2..).unwrap_or(&[]);
    let shadowed = matches!(next, Stmt::Let { name: out, .. } if out == name);
    if !shadowed && continuation_mentions(rest, tail, name) {
        return None;
    }
    match next {
        Stmt::Let {
            name: out,
            mutable,
            ty,
            value,
            doc,
            position,
        } => {
            let fused = fuse_let_into_match(cg, first, value)?;
            Some(Stmt::Let {
                name: out.clone(),
                mutable: *mutable,
                ty: ty.clone(),
                value: fused,
                doc: doc.clone(),
                position: *position,
            })
        }
        Stmt::Expr {
            value,
            doc,
            position,
        } => {
            let fused = fuse_let_into_match(cg, first, value)?;
            Some(Stmt::Expr {
                value: fused,
                doc: doc.clone(),
                position: *position,
            })
        }
        _ => None,
    }
}

fn fuse_let_into_match(cg: &Codegen, let_stmt: &Stmt, target: &Expr) -> Option<Expr> {
    let Stmt::Let {
        name,
        mutable: false,
        ty: None,
        value: rhs,
        ..
    } = let_stmt
    else {
        return None;
    };
    let Expr::Match { value, arms } = target else {
        return None;
    };
    let Expr::Identifier(id) = crate::tco::unwrap_block(value) else {
        return None;
    };
    (id == name && crate::pattern::can_fuse_let_result(cg, name, rhs, arms)).then(|| Expr::Match {
        value: Box::new(rhs.clone()),
        arms: arms.clone(),
    })
}

fn continuation_mentions(rest: &[Stmt], tail: Option<&Expr>, name: &str) -> bool {
    let mut free = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents_of_stmts(rest, tail, &mut free);
    free.contains(name)
}
