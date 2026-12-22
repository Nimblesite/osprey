//! [FLAVOR-DART-KEPT-CELLS] Dart's top-level variables and static fields live as long as the
//! program, so a host that enters Dart code many times (`dartRun`, as a page's dispatcher does on
//! each event) sees what the entries before it wrote. A cell's handler keeps its slot only while it
//! runs, so each cell also has a `Kept` effect, a `load` and a `save`: the entry source, the one
//! source whose file-scope cells outlive a call ([MODULES-FILE-SCOPE-BINDING]), keeps every slot in
//! a cell of its own, and its `dartRun` loads them all before the work and saves them after it.
use super::lower_forms::{param, plain_fn, positional_call};
use super::mutable_store::op_decl;
use osprey_ast::{
    Expr, HandlerArm, ImportMember, ImportSelection, Position, Stage, Stmt, TypeExpr,
};

/// The suffix of a cell's runner; the rest of its name is the cell's effect.
const RUNNER: &str = "_run";
/// The binder `dartRun` holds the work's answer in while it saves.
const ANSWER: &str = "__dart#answer";

fn kept(cell: &str) -> String {
    format!("{cell}_Kept")
}

fn load(cell: &str) -> String {
    format!("{cell}_load")
}

fn save(cell: &str) -> String {
    format!("{cell}_save")
}

fn slot(cell: &str) -> String {
    format!("__dart$kept${cell}")
}

fn expr_stmt(value: Expr, pos: Position) -> Stmt {
    Stmt::Expr {
        value,
        doc: None,
        position: Some(pos),
    }
}

/// The cell `cell`'s `Kept` effect, which hands its slot (`slot`, the type `Option<T>`) to the
/// entry, and the `load` and `save` that move the slot in and out of its handler. The checker keys a
/// `perform` by its position, so each of the three performs has its own in `performs`.
pub(super) fn kept_decls(
    cell: &str,
    slot: &str,
    slot_ty: Option<TypeExpr>,
    pos: Position,
    performs: [Position; 3],
) -> [Stmt; 3] {
    let [set_pos, get_pos, keep_pos] = performs;
    let effect = Stmt::Effect {
        stage: Stage::Dynamic,
        name: kept(cell),
        type_params: Vec::new(),
        operations: vec![op_decl("keep", vec![("value", slot)], "Unit", pos)],
        doc: None,
        position: Some(pos),
    };
    let value = vec![Expr::Identifier("value".to_owned())];
    let set = super::state::perform_op(cell, "set", value, set_pos);
    let loaded = plain_fn(
        load(cell),
        Vec::new(),
        vec![param("value", slot_ty)],
        Some(TypeExpr::named("Unit")),
        set,
        Some(pos),
    );
    let current = super::state::perform_op(cell, "get", Vec::new(), get_pos);
    let handed = super::state::perform_op(&kept(cell), "keep", vec![current], keep_pos);
    let saved = plain_fn(
        save(cell),
        Vec::new(),
        Vec::new(),
        Some(TypeExpr::named("Unit")),
        handed,
        Some(pos),
    );
    [effect, loaded, saved]
}

/// The cells among the entry's runners, each with the import that names its runner, if any.
fn cells(runners: &[(Option<Stmt>, String)]) -> Vec<(Option<&Stmt>, &str)> {
    runners
        .iter()
        .filter_map(|(import, runner)| {
            let cell = runner.strip_suffix(RUNNER)?;
            cell.ends_with("_Cell").then_some((import.as_ref(), cell))
        })
        .collect()
}

/// `import` naming `member` in place of the runner it names.
fn naming(import: &Stmt, member: String) -> Option<Stmt> {
    let Stmt::Import(decl) = import else {
        return None;
    };
    let mut decl = decl.clone();
    decl.selection = ImportSelection::Members(vec![ImportMember {
        name: member,
        alias: None,
    }]);
    Some(Stmt::Import(decl))
}

/// What the entry declares for its cells: the imports of each `Kept`, `load` and `save` declared in
/// a module, and one file-scope cell per slot, empty until a save fills it.
pub(super) fn entry_decls(runners: &[(Option<Stmt>, String)], pos: Position) -> Vec<Stmt> {
    let mut decls = Vec::new();
    for (import, cell) in cells(runners) {
        if let Some(import) = import {
            decls.extend(
                [kept(cell), load(cell), save(cell)]
                    .into_iter()
                    .filter_map(|m| naming(import, m)),
            );
        }
        decls.push(Stmt::Let {
            name: slot(cell),
            mutable: true,
            ty: None,
            value: super::nullable::null_expr(),
            doc: None,
            position: Some(pos),
        });
    }
    decls
}

/// The work `dartRun` runs inside every runner: load each kept slot, run the work, save each slot,
/// and answer what the work answered.
pub(super) fn loaded_work(runners: &[(Option<Stmt>, String)], pos: Position) -> Expr {
    let cells = cells(runners);
    let loads = cells.iter().map(|(_, cell)| {
        expr_stmt(
            positional_call(&load(cell), vec![Expr::Identifier(slot(cell))]),
            pos,
        )
    });
    let answer =
        super::lower_forms::let_stmt(ANSWER, positional_call("work", Vec::new()), Some(pos));
    let saves = cells
        .iter()
        .map(|(_, cell)| expr_stmt(positional_call(&save(cell), Vec::new()), pos));
    Expr::Block {
        statements: loads.chain([answer]).chain(saves).collect(),
        value: Some(Box::new(Expr::Identifier(ANSWER.to_owned()))),
        position: Some(pos),
    }
}

/// The first column of the entry's `Kept` handlers, past every other synthetic column.
const HANDLER_COLUMN: u32 = 900_000;

/// `body` under a handler per cell whose arm keeps the slot a save hands it in the entry's cell.
/// The checker keys a handler by its position, so each has its own column.
pub(super) fn keeping(runners: &[(Option<Stmt>, String)], body: Expr, pos: Position) -> Expr {
    let columns = HANDLER_COLUMN..;
    cells(runners)
        .into_iter()
        .zip(columns)
        .fold(body, |body, ((_, cell), column)| {
            let pos = Position { column, ..pos };
            let assign = Stmt::Assignment {
                name: slot(cell),
                value: Expr::Identifier("value".to_owned()),
                position: Some(pos),
            };
            Expr::Handler {
                stage: Stage::Dynamic,
                effect: kept(cell),
                arms: vec![HandlerArm {
                    operation: "keep".to_owned(),
                    params: vec!["value".to_owned()],
                    body: Expr::Block {
                        statements: vec![assign],
                        value: Some(Box::new(super::lower_expr::unit_expr())),
                        position: Some(pos),
                    },
                    position: Some(pos),
                }],
                return_clause: None,
                finally: None,
                body: Box::new(body),
                position: Some(pos),
            }
        })
}
