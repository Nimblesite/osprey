//! [FLAVOR-DART-LATE-LOCALS] `late var x = f();` runs `f` at the first read of
//! `x`, and never when nothing reads it or a write comes first (#908). The local
//! becomes what a program without `late` would write: a value that may be
//! missing, a local function every read calls and one every write calls.
//!
//! ```dart
//! T? held;
//! T read() { if (held == null) { held = f(); } return held!; }
//! void write(T value) { held = value; }
//! ```
//!
//! A `T` that takes `null` has none to spare, so there a `bool` says whether `x` has
//! a value. The functions are the closures that share `held`, so it lives where
//! any local a closure writes does ([FLAVOR-DART-LOCAL-CELLS],
//! [FLAVOR-DART-LOCAL-SLOTS]).
use super::ast::{DartExpr, DartFnBody, DartParam, DartStmt, DartType, DartVar, ParamFormal};
use super::built::{binary, helper, ident, not};
use super::local_slots::{plain_type, LocalCell, Place};
use super::lower::Lowerer;
use super::nullable::takes_null;
use osprey_ast::Position;

/// What the parameter of the function that writes is called.
const NEXT: &str = "__dart#late_next";

/// The names a late local is lowered under.
struct Names {
    held: String,
    ready: String,
    read: String,
    write: String,
}

impl Names {
    fn of(local: &str, serial: u32) -> Names {
        let name = |part: &str| format!("__dart#{local}_{part}{serial}");
        Names {
            held: name("held"),
            ready: name("ready"),
            read: name("read"),
            write: name("write"),
        }
    }
}

/// Whether nobody can tell when `init` runs: it calls nothing and reads nothing.
pub(super) fn runs_unseen(init: &DartExpr) -> bool {
    match init {
        DartExpr::Int(_)
        | DartExpr::Float(_)
        | DartExpr::Bool(_)
        | DartExpr::Null
        | DartExpr::Str(_)
        | DartExpr::Lambda { .. } => true,
        DartExpr::List(items, ..) => items.iter().all(runs_unseen),
        DartExpr::Unary { operand, .. } => runs_unseen(operand),
        _ => false,
    }
}

/// Whether what `var` is given depends on when it is first read.
pub(super) fn waits(var: &DartVar) -> bool {
    let nullable = || var.ty.as_ref().is_some_and(takes_null);
    let waits = |init| !runs_unseen(init);
    var.late && var.init.as_ref().map_or_else(nullable, waits)
}

impl Lowerer<'_> {
    /// The declarations a `late` local whose first read does something stands for.
    /// From here to the end of its block `var` is read and written through the
    /// last two. `None` keeps it as any other local.
    pub(super) fn late_declarations(&mut self, var: &DartVar) -> Option<Vec<DartVar>> {
        if !waits(var) {
            return None;
        }
        let hinted = || var.init.as_ref().and_then(|e| self.expression_type_hint(e));
        let Some(ty) = var.ty.clone().or_else(hinted) else {
            return self.refuse_late(var, "whose type is not written");
        };
        if self.holds_functions(ty.non_nullable()) {
            return self.refuse_late(var, "that holds a function");
        }
        let names = Names::of(&var.name, self.late_serial(var.pos));
        let block = self.late_block(var, &ty, &names);
        self.unbind_local(&var.name);
        self.bind_slot(&var.name, Some(plain_type(&names.read, var.pos)));
        let cell = LocalCell {
            name: names.read.clone(),
            ty,
            place: Place::Late { write: names.write },
            for_try: false,
        };
        drop(self.slot_cells.insert(names.read, cell));
        Some(block)
    }

    fn refuse_late(&mut self, var: &DartVar, which: &str) -> Option<Vec<DartVar>> {
        let construct = format!(
            "a `late` local {which}, `{}`, with an initializer that runs at its first read,",
            var.name
        );
        drop(self.unlowered(&construct, var.pos));
        None
    }

    fn late_serial(&mut self, pos: Position) -> u32 {
        let _site = self.next_synth_pos(pos);
        self.synth_seq
    }

    /// The declarations `var`, of type `ty`, stands for.
    fn late_block(&mut self, var: &DartVar, ty: &DartType, names: &Names) -> Vec<DartVar> {
        let pos = var.pos;
        let flagged = takes_null(ty);
        let maybe = if flagged {
            ty.clone()
        } else {
            DartType::Nullable(Box::new(ty.clone()))
        };
        let mut block = vec![declared(&names.held, Some(maybe), DartExpr::Null, var)];
        let mut given = vec![assign(&names.held, ident(NEXT), pos)];
        let (missing, held) = if flagged {
            let bool_type = Some(plain_type("bool", pos));
            block.push(declared(
                &names.ready,
                bool_type,
                DartExpr::Bool(false),
                var,
            ));
            given.push(assign(&names.ready, DartExpr::Bool(true), pos));
            (not(ident(&names.ready)), ident(&names.held))
        } else {
            let held = ident(&names.held);
            let missing = binary("==", held.clone(), DartExpr::Null);
            (missing, DartExpr::NullCheck(Box::new(held), pos))
        };
        let fill = match &var.init {
            Some(init) => {
                let mut fill = vec![assign(&names.held, init.clone(), pos)];
                fill.extend(given.get(1).cloned());
                fill
            }
            None => vec![DartStmt::Expr(unset(&var.name), pos)],
        };
        let read = vec![
            DartStmt::If {
                cond: missing,
                then_branch: fill,
                else_branch: None,
                pos,
            },
            DartStmt::Return(Some(held), pos),
        ];
        block.push(self.late_function(&names.read, None, ty.clone(), read, var));
        let nothing = plain_type("void", pos);
        block.push(self.late_function(&names.write, Some(ty), nothing, given, var));
        block
    }

    /// The local function `ret name(param next) { body }`.
    fn late_function(
        &mut self,
        name: &str,
        param: Option<&DartType>,
        ret: DartType,
        body: Vec<DartStmt>,
        var: &DartVar,
    ) -> DartVar {
        let params = param.map(|ty| DartParam {
            name: NEXT.to_owned(),
            ty: Some(ty.clone()),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        });
        let pos = self.next_synth_pos(var.pos);
        let ty = DartType::Function {
            params: param.into_iter().cloned().collect(),
            ret: Box::new(ret),
            pos,
        };
        let made = DartExpr::Lambda {
            params: params.into_iter().collect(),
            body: Box::new(DartFnBody::Block(body, pos)),
            pos,
        };
        declared(name, Some(ty), made, var)
    }
}

/// `throw` of what Dart throws for a read of the local `name` before it has a value.
fn unset(name: &str) -> DartExpr {
    let message = super::definite_assignment::unset_message(name);
    DartExpr::Throw(Box::new(helper("LateError", vec![DartExpr::Str(message)])))
}

fn declared(name: &str, ty: Option<DartType>, init: DartExpr, var: &DartVar) -> DartVar {
    DartVar {
        name: name.to_owned(),
        ty,
        init: Some(init),
        late: false,
        pos: var.pos,
        start: var.start,
    }
}

fn assign(name: &str, value: DartExpr, pos: Position) -> DartStmt {
    DartStmt::Assign {
        name: name.to_owned(),
        op: None,
        value,
        pos,
    }
}
