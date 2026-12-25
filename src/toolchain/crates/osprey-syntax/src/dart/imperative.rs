//! Dart statements that change locals or leave early inside a branch
//! ([FLAVOR-DART-IMPERATIVE]). Dart locals lower to single-assignment Osprey
//! bindings, so a branch that assigns an outer local, or returns from inside
//! a nested branch, becomes a join: the branch evaluates to an outcome record
//! of the locals it may assign, plus how it left (`$flow`) and what it
//! returned (`$ret`), and the code after it rebinds those locals from that
//! record.
use super::ast::{DartExpr, DartStmt};
use super::lower::Lowerer;
use super::lower_expr::{finish_block, unit_expr};
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, Position, Stmt};
use std::collections::BTreeSet;

const FLOW: &str = "$flow";
const RET: &str = "$ret";
const JOIN: &str = "$join";
/// The joined `$ret` while it is null: every continuation of a join that
/// can return runs only when it did not, so this binding types the null
/// outcomes built there as the function's own `T?`.
const NULL_RET: &str = "$nullRet";

/// How a region was left.
#[derive(Clone, Copy)]
pub(super) enum Flow {
    Normal,
    Break,
    Continue,
    Return,
}

impl Flow {
    /// The `$flow` value recording this exit.
    pub(super) fn code(self) -> Expr {
        Expr::Integer(match self {
            Self::Normal => 0,
            Self::Break => 1,
            Self::Continue => 2,
            Self::Return => 3,
        })
    }
}

/// What a region's outcome record carries.
#[derive(Clone, Default)]
pub(super) struct Shape {
    pub(super) carried: Vec<String>,
    /// Carried locals whose type before the branch/loop was `T?`.
    pub(super) carried_nullable: BTreeSet<String>,
    /// Whether the region can leave other than by falling through.
    pub(super) flow: bool,
    /// Whether the region can return from the enclosing function.
    pub(super) ret: bool,
}

/// Whether one of `branches` never reaches its end, so its statement needs a
/// join to go on from though it carries nothing.
fn throws_out(branches: &[&[DartStmt]]) -> bool {
    let mut exits = branches
        .iter()
        .map(|stmts| super::try_lower::always_exits(stmts));
    exits.any(|exits| exits)
}

impl Lowerer<'_> {
    /// The outcome shape of `branches` at this point: the in-scope locals they
    /// assign and how they can leave.
    pub(super) fn branch_shape(&self, branches: &[&[DartStmt]]) -> Shape {
        let mut assigned = BTreeSet::new();
        let mut declared = BTreeSet::new();
        let mut exits = Exits::default();
        for branch in branches {
            scan(branch, &mut assigned, &mut declared, &mut exits, false);
        }
        assigned.append(&mut exits.in_place);
        let carried: Vec<String> = assigned
            .into_iter()
            .filter(|name| self.bindings.contains_key(name) && !declared.contains(name))
            .collect();
        let carried_nullable: BTreeSet<String> = carried
            .iter()
            .filter(|name| {
                matches!(
                    self.bindings.get(*name),
                    Some(Some(super::ast::DartType::Nullable(_)))
                )
            })
            .cloned()
            .collect();
        Shape {
            carried,
            carried_nullable,
            flow: exits.ret || exits.jump,
            ret: exits.ret,
        }
    }

    /// `stmts` evaluated to their outcome record under `shape`.
    pub(super) fn lower_region(
        &mut self,
        stmts: &[DartStmt],
        shape: &Shape,
        pos: Position,
    ) -> Expr {
        let saved = self.bindings.clone();
        let mut prefix = Vec::new();
        let value = self.region_tail(stmts, shape, &mut prefix, pos);
        self.bindings = saved;
        value
    }

    fn flush_pending(
        &mut self,
        prev_pending: Option<Vec<Stmt>>,
        prefix: &mut Vec<Stmt>,
        start: usize,
    ) {
        let pending = std::mem::replace(&mut self.pending_stmts, prev_pending).unwrap_or_default();
        if !pending.is_empty() {
            let at = start.min(prefix.len());
            drop(prefix.splice(at..at, pending));
        }
    }

    fn region_tail(
        &mut self,
        stmts: &[DartStmt],
        shape: &Shape,
        prefix: &mut Vec<Stmt>,
        pos: Position,
    ) -> Expr {
        for (index, stmt) in stmts.iter().enumerate() {
            let rest = stmts.get(index + 1..).unwrap_or(&[]);
            let start = prefix.len();
            let prev_pending = self.pending_stmts.replace(Vec::new());
            if let Some(exit) = self.region_exit(stmt, shape) {
                self.flush_pending(prev_pending, prefix, start);
                return finish_block(std::mem::take(prefix), Some(exit), pos);
            }
            if let DartStmt::If {
                cond,
                then_branch,
                else_branch: None,
                pos: ipos,
            } = stmt
                && !rest.is_empty()
                && super::try_lower::always_exits(then_branch)
            {
                let promoted =
                    self.lower_promoting_if(cond, then_branch, rest, *ipos, |this, branch| {
                        this.lower_region(branch, shape, *ipos)
                    });
                let value = promoted.unwrap_or_else(|| {
                    let condition = self.lower_expr(cond);
                    let then = self.lower_region(then_branch, shape, *ipos);
                    let otherwise = self.lower_region(rest, shape, *ipos);
                    crate::desugar::bool_match(condition, then, otherwise)
                });
                self.flush_pending(prev_pending, prefix, start);
                return finish_block(std::mem::take(prefix), Some(value), *ipos);
            }
            if let DartStmt::Block(inner, _) = stmt
                && !inner.iter().any(|s| matches!(s, DartStmt::Vars(_)))
            {
                self.pending_stmts = prev_pending;
                let joined = [inner.as_slice(), rest].concat();
                return self.region_tail(&joined, shape, prefix, pos);
            }
            if let Some(inner) = self.push_join(stmt, prefix) {
                self.flush_pending(prev_pending, prefix, start);
                let after = self.region_tail(rest, shape, &mut Vec::new(), pos);
                let value = self.propagate(&inner, shape, after);
                return finish_block(std::mem::take(prefix), Some(value), pos);
            }
            if let Some(done) = self.lower_one_stmt(stmt, false, rest, prefix) {
                self.flush_pending(prev_pending, prefix, start);
                let construct = "a statement that ends its block inside a joined branch";
                drop(done);
                return self.unlowered(construct, pos);
            }
            self.flush_pending(prev_pending, prefix, start);
        }
        let normal = self.outcome(shape, Flow::Normal.code(), None);
        finish_block(std::mem::take(prefix), Some(normal), pos)
    }

    /// The outcome of a `return`, `break` or `continue` statement.
    fn region_exit(&mut self, stmt: &DartStmt, shape: &Shape) -> Option<Expr> {
        let (flow, value) = match stmt {
            DartStmt::Return(value, _) => {
                let value = value
                    .as_ref()
                    .map_or_else(unit_expr, |v| self.lower_returned(v));
                (Flow::Return, Some(super::nullable::some_expr(value)))
            }
            DartStmt::Rethrow(pos) => return Some(self.lower_rethrow(*pos)),
            // A `throw` ends its region: its generic `raise` takes the
            // region's outcome type rather than leaving an untyped fallthrough.
            DartStmt::Expr(thrown @ DartExpr::Throw(_), _) => return Some(self.lower_expr(thrown)),
            DartStmt::Break(_) => (Flow::Break, None),
            DartStmt::Continue(_) => (Flow::Continue, None),
            _ => return None,
        };
        Some(self.outcome(shape, flow.code(), value))
    }

    /// Lowers an `if`, `switch` or loop that needs a join into `let $join =
    /// …` and the rebinding of the locals it carries, returning its shape;
    /// `None` when `stmt` needs no join.
    pub(super) fn push_join(&mut self, stmt: &DartStmt, prefix: &mut Vec<Stmt>) -> Option<Shape> {
        let line = match stmt {
            DartStmt::If { pos, .. } | DartStmt::Switch { pos, .. } => *pos,
            _ => Position::default(),
        };
        let mut filled = None;
        let (shape, value) = match stmt {
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                pos,
            } => {
                let branches = [
                    then_branch.as_slice(),
                    else_branch.as_deref().unwrap_or(&[]),
                ];
                let mut shape = self.branch_shape(&branches);
                filled = self.null_filled(cond, branches[0], branches[1]);
                if let Some((name, _)) = &filled {
                    let _was_nullable = shape.carried_nullable.remove(name);
                }
                if shape.carried.is_empty() && !shape.flow && !throws_out(&branches) {
                    return None;
                }
                let promoted =
                    self.lower_promoting_if(cond, branches[0], branches[1], *pos, |this, stmts| {
                        this.lower_region(stmts, &shape, *pos)
                    });
                let value = promoted.unwrap_or_else(|| {
                    let condition = self.lower_expr(cond);
                    let then = self.lower_region(branches[0], &shape, *pos);
                    let otherwise = self.lower_region(branches[1], &shape, *pos);
                    crate::desugar::bool_match(condition, then, otherwise)
                });
                (shape, value)
            }
            DartStmt::Switch {
                scrutinee,
                cases,
                pos,
            } => {
                let bodies: Vec<&[DartStmt]> = cases.iter().map(|c| c.body.as_slice()).collect();
                let shape = self.branch_shape(&bodies);
                if shape.carried.is_empty() && !shape.flow && !throws_out(&bodies) {
                    return None;
                }
                (
                    shape.clone(),
                    self.lower_switch_region(scrutinee, cases, &shape, *pos),
                )
            }
            DartStmt::Loop(loop_stmt) => self.lower_loop(loop_stmt),
            DartStmt::ForIn(each) => self.lower_for_each(each),
            DartStmt::Try(t) => {
                let mut branches = vec![t.body.as_slice()];
                branches.extend(t.catches.iter().map(|c| c.body.as_slice()));
                let shape = self.branch_shape(&branches);
                let value = self.lower_try(t, Some(&shape));
                (shape, value)
            }
            _ => return None,
        };
        prefix.push(self.join_let(JOIN, value, line));
        for name in &shape.carried {
            prefix.push(let_stmt(name, field(JOIN, name)));
        }
        if let DartStmt::Try(t) = stmt {
            self.push_finally(t, prefix);
        }
        if let Some((name, ty)) = filled {
            drop(self.bindings.insert(name, Some(ty)));
        }
        if shape.ret {
            prefix.push(self.join_let(NULL_RET, field(JOIN, RET), line));
            drop(self.bindings.insert(NULL_RET.to_owned(), None));
        }
        Some(shape)
    }

    /// A join binding at its own synthetic site: the checker keys a `let`'s
    /// type by position, so a nested `$join` sharing its parent's site lost
    /// its record type and a field it returned read back at the wrong width
    /// (#713).
    pub(super) fn join_let(&mut self, name: &str, value: Expr, line: Position) -> Stmt {
        let site = self.temp_pos(line);
        super::lower_forms::let_stmt(name, value, Some(site))
    }

    /// Whether a function-level `if` or `switch` needs no join: it assigns no
    /// outer local, and either never returns or is a one-armed `if` whose
    /// `then` branch always exits (handled by `lower_if_stmt`'s `rest_is_else`).
    fn plain_at_function_level(&self, stmt: &DartStmt) -> bool {
        let shape = match stmt {
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                let s = self.branch_shape(&[then_branch, else_branch.as_deref().unwrap_or(&[])]);
                if !s.carried.is_empty() {
                    return false;
                }
                return !s.ret
                    || (else_branch.is_none() && super::try_lower::always_exits(then_branch));
            }
            DartStmt::Switch { cases, .. } => {
                let bodies: Vec<&[DartStmt]> = cases.iter().map(|c| c.body.as_slice()).collect();
                self.branch_shape(&bodies)
            }
            _ => return false,
        };
        shape.carried.is_empty() && !shape.ret
    }

    fn lower_switch_region(
        &mut self,
        scrutinee: &DartExpr,
        cases: &[super::ast::DartSwitchCase],
        shape: &Shape,
        pos: Position,
    ) -> Expr {
        let value = self.lower_expr(scrutinee);
        let arms = cases
            .iter()
            .map(|case| MatchArm {
                pattern: self.lower_value_pattern(&case.pattern, scrutinee),
                body: self.with_pattern_bindings(&case.pattern, |lowerer| {
                    lowerer.lower_region(&case.body, shape, pos)
                }),
            })
            .collect();
        Expr::Match {
            value: Box::new(value),
            arms,
        }
    }

    /// A joined statement in a function body: the code after it runs unless
    /// the statement returned.
    pub(super) fn lower_joined_stmt(
        &mut self,
        stmt: &DartStmt,
        is_last: bool,
        rest: &[DartStmt],
        out_stmts: &mut Vec<Stmt>,
        pos: Position,
    ) -> Joined {
        if !matches!(stmt, DartStmt::Loop(_)) && self.plain_at_function_level(stmt) {
            return Joined::Plain;
        }
        let Some(shape) = self.push_join(stmt, out_stmts) else {
            return Joined::Plain;
        };
        if !shape.ret {
            if is_last {
                let unit = Some(unit_expr());
                return Joined::Done(finish_block(std::mem::take(out_stmts), unit, pos));
            }
            return Joined::Continues;
        }
        let after = if rest.is_empty() && super::try_lower::always_exits(std::slice::from_ref(stmt))
        {
            super::nullable::raise_error("unreachable: every path returned")
        } else {
            self.lower_block(rest, pos)
        };
        let value = super::nullable::or_default(field(JOIN, RET), after, false);
        Joined::Done(finish_block(std::mem::take(out_stmts), Some(value), pos))
    }
}

/// What lowering a statement as a join did.
pub(super) enum Joined {
    /// The statement needs no join.
    Plain,
    /// Joined; the statements after it lower as usual.
    Continues,
    /// Joined, and this value ends the block.
    Done(Expr),
}

/// The code after a joined statement inside a region: `after` when the
/// statement fell through, else its exit passed on.
impl Lowerer<'_> {
    fn propagate(&mut self, inner: &Shape, outer: &Shape, after: Expr) -> Expr {
        if !inner.flow {
            return after;
        }
        let ret = inner.ret.then(|| field(JOIN, RET));
        let passed = self.outcome(outer, field(JOIN, FLOW), ret);
        Expr::Match {
            value: Box::new(field(JOIN, FLOW)),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Literal(Box::new(Flow::Normal.code())),
                    body: after,
                },
                MatchArm {
                    pattern: Pattern::Wildcard,
                    body: passed,
                },
            ],
        }
    }

    /// `{carried…, $flow, $ret}` with each carried local's current value;
    /// `ret` defaults to null.
    pub(super) fn outcome(&mut self, shape: &Shape, flow: Expr, ret: Option<Expr>) -> Expr {
        let mut fields: Vec<FieldAssignment> = shape
            .carried
            .iter()
            .map(|name| {
                let mut value = self
                    .lower_local_cell_read(name)
                    .unwrap_or_else(|| Expr::Identifier(name.clone()));
                if shape.carried_nullable.contains(name)
                    && let Some(Some(cur)) = self.bindings.get(name)
                    && !matches!(cur, super::ast::DartType::Nullable(_))
                {
                    value = super::nullable::some_expr(value);
                }
                FieldAssignment {
                    name: name.clone(),
                    value,
                }
            })
            .collect();
        if shape.carried.is_empty() && !shape.flow && !shape.ret {
            return unit_expr();
        }
        if shape.flow {
            fields.push(FieldAssignment {
                name: FLOW.to_owned(),
                value: flow,
            });
        }
        if shape.ret {
            fields.push(FieldAssignment {
                name: RET.to_owned(),
                value: ret.unwrap_or_else(|| self.null_ret()),
            });
        }
        Expr::Object(fields)
    }

    /// A null `$ret`, typed by the enclosing join's when one is in scope.
    fn null_ret(&self) -> Expr {
        if self.bindings.contains_key(NULL_RET) {
            Expr::Identifier(NULL_RET.to_owned())
        } else {
            super::nullable::null_expr()
        }
    }
}

pub(super) fn field(record: &str, name: &str) -> Expr {
    super::lower_forms::field_access_ident(record, name)
}

pub(super) fn let_stmt(name: &str, value: Expr) -> Stmt {
    super::lower_forms::let_stmt(name, value, None)
}

#[derive(Default)]
struct Exits {
    ret: bool,
    jump: bool,
    /// Locals written in place (`xs.add(e)`, `xs[i] = v`): a region carries
    /// them out, but they keep a Dart type promotion (#730).
    in_place: BTreeSet<String>,
}

/// Whether `stmts` assign the local `name` anywhere, nested blocks included.
pub(super) fn assigns(stmts: &[DartStmt], name: &str) -> bool {
    let (mut assigned, mut declared) = (BTreeSet::new(), BTreeSet::new());
    scan(
        stmts,
        &mut assigned,
        &mut declared,
        &mut Exits::default(),
        false,
    );
    assigned.contains(name)
}

/// Collects the locals `stmts` assign and declare, and how they can leave;
/// `in_loop` marks statements inside a nested loop, whose jumps stay there.
fn scan(
    stmts: &[DartStmt],
    assigned: &mut BTreeSet<String>,
    declared: &mut BTreeSet<String>,
    exits: &mut Exits,
    in_loop: bool,
) {
    for stmt in stmts {
        if let Some(name) = super::collection_writes::mutated_in_place(stmt) {
            let _ = exits.in_place.insert(name.to_owned());
        }
        match stmt {
            DartStmt::Assign { name, .. } => {
                let _ = assigned.insert(name.clone());
            }
            DartStmt::Vars(vars) => declared.extend(vars.iter().map(|v| v.name.clone())),
            DartStmt::Return(..) => exits.ret = true,
            DartStmt::Break(_) | DartStmt::Continue(_) => exits.jump |= !in_loop,
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                scan(then_branch, assigned, declared, exits, in_loop);
                scan(
                    else_branch.as_deref().unwrap_or(&[]),
                    assigned,
                    declared,
                    exits,
                    in_loop,
                );
            }
            DartStmt::Block(inner, _) => scan(inner, assigned, declared, exits, in_loop),
            DartStmt::Switch { cases, .. } => {
                for case in cases {
                    scan(&case.body, assigned, declared, exits, in_loop);
                }
            }
            DartStmt::ForIn(inner) => scan(&inner.body, assigned, declared, exits, true),
            DartStmt::Try(t) => {
                scan(&t.body, assigned, declared, exits, in_loop);
                for clause in &t.catches {
                    scan(&clause.body, assigned, declared, exits, in_loop);
                }
                scan(
                    t.finally.as_deref().unwrap_or(&[]),
                    assigned,
                    declared,
                    exits,
                    in_loop,
                );
            }
            DartStmt::Loop(inner) => {
                scan(&inner.init, assigned, declared, exits, true);
                scan(&inner.body, assigned, declared, exits, true);
                assigned.extend(inner.updates.iter().filter_map(assigned_name));
            }
            _ => {}
        }
    }
}

/// The local a loop update such as `i++` or `i = i + 2` assigns.
pub(super) fn assigned_name(update: &DartExpr) -> Option<String> {
    match update {
        DartExpr::Assign { target, .. } => match target.as_ref() {
            DartExpr::Ident(name) => Some(name.clone()),
            _ => None,
        },
        _ => None,
    }
}
