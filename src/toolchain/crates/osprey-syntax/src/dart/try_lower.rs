//! `try`, `catch`, `finally` and `rethrow` over Dart's shared throw effect
//! ([FLAVOR-DART-THROW]). A `throw` performs a `control` operation no handler
//! resumes, so a `try` is a dynamic handler of that effect around its body:
//! the `catch` arm runs in place of the rest of the body, with the thrown
//! value bound, and `finally` is an outer handler (`finally_lower`). Body and clauses are joined regions
//! ([FLAVOR-DART-IMPERATIVE]), so locals they assign and `return`, `break`
//! or `continue` inside them leave exactly as in Dart.
use super::ast::{DartCatch, DartExpr, DartStmt, DartTry, DartType};
use super::finally_lower::PENDING;
use super::imperative::Shape;
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use super::nullable::{raise_string, THROW_EFFECT};
use osprey_ast::{Expr, HandlerArm, Pattern, Position, Stage, Stmt};

/// What the `throw` carried, for `rethrow` ([`super::thrown`]).
const PAYLOAD: &str = "__dart#payload";
/// The thrown object itself.
const CAUGHT: &str = "__dart#caught";
/// A second name for an exception the program reads.
const READ: &str = "__dart#read";

impl Lowerer<'_> {
    /// `t` as its outcome under `shape`, or, with no shape, as the value of
    /// the function's tail: every path returns or throws, so no join and no
    /// unreachable fallback is needed outside the handler (#747).
    pub(super) fn lower_try(&mut self, t: &DartTry, shape: Option<&Shape>) -> Expr {
        self.raises_null_check = true;
        self.with_try_cells(t, shape, |this| this.handled_try(t, shape))
    }

    fn handled_try(&mut self, t: &DartTry, shape: Option<&Shape>) -> Expr {
        let body = self.lower_try_region(&t.body, shape, t.pos);
        let caught = if t.catches.is_empty() {
            body
        } else {
            let arm = self.catch_clauses(&t.catches, shape, t.pos);
            handler(arm, body, self.temp_pos(t.pos))
        };
        match &t.finally {
            Some(cleanup) => {
                let left = self.thrown_through(cleanup, shape, t.pos);
                handler(arm(PENDING, left), caught, self.temp_pos(t.pos))
            }
            None => caught,
        }
    }

    /// A tail `try` with no `finally` whose body and clauses all return or
    /// throw, lowered as the function's value ([FLAVOR-DART-THROW]).
    pub(super) fn exits_as_tail(t: &DartTry) -> bool {
        t.finally.is_none()
            && always_exits(&t.body)
            && t.catches.iter().all(|c| always_exits(&c.body))
    }

    fn lower_try_region(
        &mut self,
        stmts: &[DartStmt],
        shape: Option<&Shape>,
        pos: Position,
    ) -> Expr {
        match shape {
            Some(shape) => self.lower_region(stmts, shape, pos),
            None => self.lower_stmts_tail(stmts, pos),
        }
    }

    fn catch_clauses(
        &mut self,
        clauses: &[DartCatch],
        shape: Option<&Shape>,
        pos: Position,
    ) -> HandlerArm {
        let payload = || Expr::Identifier(PAYLOAD.to_owned());
        let mut fallback = raise_string(payload());
        for clause in clauses.iter().rev() {
            fallback = self.lower_catch_clause(clause, shape, fallback, pos);
        }
        let object = let_binding(CAUGHT, super::thrown::unwrapped(payload()), pos);
        arm(PAYLOAD, finish_block(vec![object], Some(fallback), pos))
    }

    fn lower_catch_clause(
        &mut self,
        clause: &DartCatch,
        shape: Option<&Shape>,
        fallback: Expr,
        pos: Position,
    ) -> Expr {
        let saved = self.bindings.clone();
        let mut prefix = Vec::new();
        let named = clause.exception.iter().chain(&clause.stack).cloned();
        let named = named.collect();
        let shape = shape.map(|shape| self.shape_inside(shape, &named, &mut prefix, pos));
        let hidden: Vec<&str> = clause
            .exception
            .iter()
            .chain(&clause.stack)
            .map(String::as_str)
            .collect();
        self.catch_up(&hidden, pos, &mut prefix);
        let binder = clause
            .exception
            .clone()
            .unwrap_or_else(|| CAUGHT.to_owned());
        let bound_ty = clause
            .on
            .as_ref()
            .filter(|ty| !catches_everything(ty))
            .cloned()
            .unwrap_or_else(|| erased_object(pos));
        self.drop_mirror(&binder);
        if clause.exception.is_some() {
            prefix.extend(self.remember_payload(
                &binder,
                &bound_ty,
                PAYLOAD,
                (&clause.body, clause.pos),
            ));
        }
        drop(self.bindings.insert(binder.clone(), Some(bound_ty)));
        if let Some(stack) = &clause.stack {
            self.drop_mirror(stack);
            drop(self.bindings.insert(stack.clone(), Some(string_type(pos))));
        }
        self.catching.push(PAYLOAD.to_owned());
        let body = self.lower_try_region(&clause.body, shape.as_ref(), pos);
        drop(self.catching.pop());
        self.bindings = saved;
        if clause.exception.is_some() {
            // At the clause: two may name their exceptions alike, at other types.
            let caught = Expr::Identifier(CAUGHT.to_owned());
            prefix.push(let_binding(&binder, caught, clause.pos));
            // The body may only read what the exception's `throw` carried.
            if super::static_cells::mentions(&clause.body, &binder) {
                let read = Expr::Identifier(binder);
                prefix.push(let_binding(READ, read, self.next_synth_pos(clause.pos)));
            }
        }
        if let Some(stack) = &clause.stack {
            prefix.push(let_binding(stack, Expr::Str(String::new()), pos));
        }
        let matched = finish_block(prefix, Some(body), pos);
        match clause.on.as_ref().filter(|ty| !catches_everything(ty)) {
            None => matched,
            Some(ty) => self.match_caught_type(ty, matched, fallback),
        }
    }

    /// `matched` when the exception is a `ty`, else `fallback`. The test comes
    /// first and apart, so no clause changes the type the next one tests.
    fn match_caught_type(&mut self, ty: &DartType, matched: Expr, fallback: Expr) -> Expr {
        let tagged = self.caught_tag_test(ty);
        let core = self.names_core_error(ty)
            && !matches!(ty, DartType::Named { name, .. } if name == "Exception");
        let shaped = core
            || super::lower_erased_test::scalar_name(ty).is_some()
            || matches!(ty, DartType::Named { name, .. }
            if self.project.is_some_and(|p| {
                p.classes.contains_key(name) || p.enum_members.contains_key(name)
            }));
        let typed = shaped.then(|| Pattern::TypeAnnotated {
            name: CAUGHT.to_owned(),
            ty: self.lower_type(ty),
        });
        let caught = || Expr::Identifier(CAUGHT.to_owned());
        let has_shape = typed.clone().map(|pattern| {
            super::lower_forms::match_or_default(
                caught(),
                pattern,
                Expr::Bool(true),
                Expr::Bool(false),
            )
        });
        let stored = self
            .project
            .map(|index| index.stored_members(ty))
            .filter(|stored| !stored.is_empty())
            .map(|stored| {
                let payload = Expr::Identifier(PAYLOAD.to_owned());
                super::thrown::is_stored(payload, stored, shaped)
            });
        let tagged = match (tagged, stored) {
            (Some(tag), Some(stored)) => {
                Some(crate::desugar::bool_match(stored, Expr::Bool(true), tag))
            }
            (tag, stored) => tag.or(stored),
        };
        let test = match (tagged, has_shape) {
            (Some(tag), Some(shape)) => crate::desugar::bool_match(tag, shape, Expr::Bool(false)),
            (Some(test), None) | (None, Some(test)) => test,
            // Nothing the program throws carries this type's name (#890).
            (None, None) => Expr::Bool(false),
        };
        let read = match typed {
            Some(pattern) => super::lower_forms::match_or_default(
                caught(),
                pattern,
                matched,
                raise_string(Expr::Identifier(PAYLOAD.to_owned())),
            ),
            None => matched,
        };
        crate::desugar::bool_match(test, read, fallback)
    }

    /// Whether the exception's class tag names a `ty`, which its fields alone
    /// cannot tell ([FLAVOR-DART-RUNTIME-TAG]).
    fn caught_tag_test(&mut self, ty: &DartType) -> Option<Expr> {
        if let Some(members) = self.project?.nominal_runtime_members(ty) {
            let caught = Expr::Identifier(CAUGHT.to_owned());
            return Some(super::runtime_tag::tag_match(caught, false, members, false));
        }
        let saved = self.bindings.clone();
        let object = erased_object(Position::default());
        drop(self.bindings.insert(CAUGHT.to_owned(), Some(object)));
        let test = self.lower_tagged_test(&DartExpr::Ident(CAUGHT.to_owned()), false, ty);
        self.bindings = saved;
        test
    }

    /// `rethrow;`: the innermost `catch`'s exception thrown again.
    pub(super) fn lower_rethrow(&mut self, pos: Position) -> Expr {
        match self.catching.last() {
            Some(binder) => {
                self.raises_null_check = true;
                raise_string(Expr::Identifier(binder.clone()))
            }
            None => self.unlowered("`rethrow` outside a `catch`", pos),
        }
    }
}

fn let_binding(name: &str, value: Expr, pos: Position) -> Stmt {
    super::lower_forms::let_stmt(name, value, Some(pos))
}

fn string_type(pos: Position) -> DartType {
    super::lower_context::named_dart_type("String", pos)
}

fn erased_object(pos: Position) -> DartType {
    super::lower_context::named_dart_type("Object", pos)
}

fn catches_everything(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. }
        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic"))
}

/// Whether every path through `stmts` returns or throws, by Dart's own
/// definite-completion rules, so code after them is unreachable.
pub(super) fn always_exits(stmts: &[DartStmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        DartStmt::Return(..) | DartStmt::Rethrow(_) | DartStmt::Expr(DartExpr::Throw(_), _) => true,
        DartStmt::Block(inner, _) => always_exits(inner),
        DartStmt::If {
            then_branch,
            else_branch: Some(otherwise),
            ..
        } => always_exits(then_branch) && always_exits(otherwise),
        DartStmt::Try(t) => {
            t.finally.as_deref().is_some_and(always_exits)
                || (always_exits(&t.body) && t.catches.iter().all(|c| always_exits(&c.body)))
        }
        _ => false,
    })
}

fn handler(arm: HandlerArm, body: Expr, position: Position) -> Expr {
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: THROW_EFFECT.to_owned(),
        arms: vec![arm],
        return_clause: None,
        finally: None,
        body: Box::new(body),
        position: Some(position),
    }
}

fn arm(binder: &str, body: Expr) -> HandlerArm {
    HandlerArm {
        operation: "raise".to_owned(),
        params: vec![binder.to_owned()],
        body,
        position: None,
    }
}

pub(super) fn discard(value: Expr) -> Stmt {
    Stmt::Expr {
        value,
        doc: None,
        position: None,
    }
}
