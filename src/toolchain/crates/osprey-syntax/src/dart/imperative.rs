//! Dart statements that change locals or leave early inside a branch
//! ([FLAVOR-DART-IMPERATIVE]). Dart locals lower to single-assignment Osprey
//! bindings, so a branch that assigns an outer local, or returns from inside
//! a nested branch, becomes a join: the branch evaluates to an outcome record
//! of the locals it may assign, plus how it left (`$flow`) and what it
//! returned (`$ret`), and the code after it rebinds those locals from that
//! record.
use super::ast::{DartExpr, DartStmt};
use super::branch_effects::{declared_by, Effects};
use super::lower::Lowerer;
use super::lower_expr::{finish_block, unit_expr};
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, Position, Stmt};
use std::collections::{BTreeMap, BTreeSet};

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
    /// Carried locals that a local of the region's own hides, each with the
    /// binding that keeps its value.
    pub(super) hidden: BTreeMap<String, String>,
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
        let effects = Effects::of(branches);
        let carried: Vec<String> = effects
            .written()
            .into_iter()
            .filter(|name| self.bindings.contains_key(name))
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
            flow: effects.ret || effects.jump,
            ret: effects.ret,
            hidden: BTreeMap::new(),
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
        let shape = self.shape_inside(shape, &declared_by(stmts), &mut prefix, pos);
        let value = self.region_tail(stmts, &shape, &mut prefix, pos);
        self.bindings = saved;
        value
    }

    /// `shape` for code whose own locals are `declared`: one that hides a
    /// carried local leaves it as it is, so `out` keeps its value for the
    /// outcome.
    pub(super) fn shape_inside(
        &mut self,
        shape: &Shape,
        declared: &BTreeSet<String>,
        out: &mut Vec<Stmt>,
        pos: Position,
    ) -> Shape {
        let mut inside = shape.clone();
        for name in shape.carried.iter().filter(|name| declared.contains(*name)) {
            if inside.hidden.contains_key(name) {
                continue;
            }
            let ty = self.bindings.get(name).cloned().flatten();
            let ty = ty.filter(|_| !shape.carried_nullable.contains(name));
            let kept = self.carried_value(name, shape);
            let site = self.next_synth_pos(pos);
            let binding = format!("__dart#outer_{name}{}", self.synth_seq);
            out.push(super::lower_forms::let_stmt(&binding, kept, Some(site)));
            drop(self.bindings.insert(binding.clone(), ty));
            let _new = inside.hidden.insert(name.clone(), binding);
        }
        inside
    }

    /// The value the carried local `name` has here, as `shape`'s outcome
    /// holds it.
    fn carried_value(&mut self, name: &str, shape: &Shape) -> Expr {
        if let Some(binding) = shape.hidden.get(name) {
            return Expr::Identifier(binding.clone());
        }
        let value = self
            .lower_local_cell_read(name)
            .unwrap_or_else(|| Expr::Identifier(name.to_owned()));
        let filled = shape.carried_nullable.contains(name)
            && matches!(self.bindings.get(name), Some(Some(cur))
                if !matches!(cur, super::ast::DartType::Nullable(_)));
        if filled {
            return super::nullable::some_expr(value);
        }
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
        let saved = self.bindings.clone();
        let mut prefix = Vec::new();
        let arms = cases
            .iter()
            .map(|case| {
                let mut bound = BTreeSet::new();
                super::static_cells::collect_pattern_names(&case.pattern, &mut bound);
                let shape = self.shape_inside(shape, &bound, &mut prefix, pos);
                MatchArm {
                    pattern: self.lower_value_pattern(&case.pattern, scrutinee),
                    body: self.with_pattern_bindings(&case.pattern, |lowerer| {
                        lowerer.lower_region(&case.body, &shape, pos)
                    }),
                }
            })
            .collect();
        self.bindings = saved;
        let matched = Expr::Match {
            value: Box::new(value),
            arms,
        };
        finish_block(prefix, Some(matched), pos)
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
            .map(|name| FieldAssignment {
                name: name.clone(),
                value: self.carried_value(name, shape),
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
