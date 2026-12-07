//! Storage of a Flutter `State`: module-level cells that outlive a `build`,
//! so a callback the widget tree carries away still reads and writes the
//! state it closed over on a later frame ([FLAVOR-DART-STATE]).
use super::lower_forms::positional_call;
use super::nullable;
use super::state::{op_decl, perform_op};
use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, MatchArm, Parameter, Pattern, Position, Stage, Stmt,
    TypeExpr,
};

const WORK: &str = "work";
const WIDGET: &str = "widget";
const NEXT: &str = "next";
const HELD: &str = "value";
const FITTED: &str = "__held";

/// Name of the handler-only runner `main` is wrapped in.
pub(super) fn scope_name(class_name: &str) -> String {
    format!("{class_name}_scope")
}

/// Name of the query that is `true` once, on the frame the state was created.
pub(super) fn fresh_name(class_name: &str) -> String {
    format!("{class_name}_takeFresh")
}

/// One `State` class's cells, effect and runners.
pub(super) struct StateCells<'a> {
    pub(super) class: &'a str,
    pub(super) effect: &'a str,
    pub(super) fields: &'a str,
    pub(super) widget: Option<&'a str>,
    pub(super) ticker: bool,
    pub(super) pos: Position,
    /// The lowerer's synthetic-site counter: inference publishes types by
    /// position, so every generated block and literal takes its own.
    pub(super) seq: std::cell::Cell<u32>,
}

fn ident(name: &str) -> Expr {
    Expr::Identifier(name.to_owned())
}

fn arm(operation: &str, params: &[&str], body: Expr, pos: Position) -> HandlerArm {
    HandlerArm {
        operation: operation.to_owned(),
        params: params.iter().map(|p| (*p).to_owned()).collect(),
        body,
        position: Some(pos),
    }
}

fn result_arm(name: &str, fields: &[&str], body: Expr) -> MatchArm {
    MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields: fields.iter().map(|f| (*f).to_owned()).collect(),
            sub_patterns: Vec::new(),
        },
        body,
    }
}

impl StateCells<'_> {
    fn site(&self) -> Position {
        self.seq.set(self.seq.get().saturating_add(1));
        Position {
            line: self.pos.line.max(1),
            column: 100_000_u32.saturating_add(self.seq.get()),
        }
    }

    fn block(&self, statements: Vec<Stmt>, value: Option<Expr>) -> Expr {
        Expr::Block {
            statements,
            value: value.map(Box::new),
            position: Some(self.site()),
        }
    }

    fn cell(&self, suffix: &str) -> String {
        format!("__{}_{suffix}", self.class)
    }

    fn set(&self, suffix: &str, value: Expr) -> Stmt {
        Stmt::Assignment {
            name: self.cell(suffix),
            value,
            position: Some(self.pos),
        }
    }

    fn flag(&self, suffix: &str) -> Stmt {
        Stmt::Let {
            name: self.cell(suffix),
            mutable: true,
            ty: None,
            value: Expr::Bool(false),
            doc: None,
            position: Some(self.site()),
        }
    }

    fn flags(&self) -> Vec<&'static str> {
        let mut flags = vec!["dirty", "disposed", "fresh"];
        if self.ticker {
            flags.push("ticker");
        }
        flags
    }

    /// The module-level cells: the mounted fields (none before the first
    /// mount) and the lifecycle flags.
    pub(super) fn globals(&self) -> Vec<Stmt> {
        let held = Stmt::Let {
            name: self.cell("cells"),
            mutable: true,
            ty: Some(TypeExpr {
                generic_params: vec![TypeExpr::named(self.fields)],
                ..TypeExpr::named("List")
            }),
            value: Expr::List(Vec::new(), Some(self.site())),
            doc: None,
            position: Some(self.site()),
        };
        std::iter::once(held)
            .chain(self.flags().into_iter().map(|f| self.flag(f)))
            .collect()
    }

    pub(super) fn effect_stmt(&self) -> Stmt {
        let mut operations = vec![
            op_decl("read", None, self.fields, self.pos),
            op_decl("write", Some(self.fields), "Unit", self.pos),
            op_decl("mount", self.widget, "Unit", self.pos),
            op_decl("takeFresh", None, "bool", self.pos),
            op_decl("markDirty", None, "Unit", self.pos),
            op_decl("isDirty", None, "bool", self.pos),
            op_decl("dispose", None, "Unit", self.pos),
            op_decl("isDisposed", None, "bool", self.pos),
        ];
        if self.ticker {
            operations.push(op_decl("createTicker", None, "bool", self.pos));
            operations.push(op_decl("tickerActive", None, "bool", self.pos));
        }
        Stmt::Effect {
            stage: Stage::Dynamic,
            name: self.effect.to_owned(),
            type_params: Vec::new(),
            operations,
            doc: None,
            position: Some(self.pos),
        }
    }

    fn first_cell(&self) -> Expr {
        positional_call(
            "listGet",
            vec![ident(&self.cell("cells")), Expr::Integer(0)],
        )
    }

    fn held(&self, present: Expr, absent: Expr) -> Expr {
        Expr::Match {
            value: Box::new(self.first_cell()),
            arms: vec![
                result_arm("Success", &[HELD], present),
                result_arm("Error", &[], absent),
            ],
        }
    }

    fn hold(&self, fields: Expr) -> Stmt {
        self.set("cells", Expr::List(vec![fields], Some(self.site())))
    }

    /// `mount`: the first one creates the fields, a later one only swaps in
    /// the rebuilt widget, as Flutter keeps a `State` across rebuilds. Both
    /// arms yield unit explicitly, so they agree on what they yield.
    fn mount_arm(&self) -> HandlerArm {
        let created = Expr::Call {
            function: Box::new(ident(&format!("{}_init", self.class))),
            arguments: self.widget.map(|_| ident(NEXT)).into_iter().collect(),
            named_arguments: Vec::new(),
        };
        let unit = || Some(self.block(Vec::new(), None));
        let create = self.block(
            vec![self.set("fresh", Expr::Bool(true)), self.hold(created)],
            unit(),
        );
        let fitted = Stmt::Let {
            name: FITTED.to_owned(),
            mutable: false,
            ty: None,
            value: nullable::fit_payload(ident(HELD), &TypeExpr::named(self.fields), self.site()),
            doc: None,
            position: Some(self.site()),
        };
        let rebuilt = Expr::Update {
            record: FITTED.to_owned(),
            fields: vec![FieldAssignment {
                name: WIDGET.to_owned(),
                value: ident(NEXT),
            }],
        };
        let keep = match self.widget {
            Some(_) => self.block(vec![fitted, self.hold(rebuilt)], unit()),
            None => self.block(Vec::new(), unit()),
        };
        let params: &[&str] = if self.widget.is_some() { &[NEXT] } else { &[] };
        arm("mount", params, self.held(keep, create), self.pos)
    }

    fn fresh_arm(&self) -> HandlerArm {
        let was = Stmt::Let {
            name: "__was".to_owned(),
            mutable: false,
            ty: None,
            value: ident(&self.cell("fresh")),
            doc: None,
            position: Some(self.site()),
        };
        let body = self.block(
            vec![was, self.set("fresh", Expr::Bool(false))],
            Some(ident("__was")),
        );
        arm("takeFresh", &[], body, self.pos)
    }

    fn arms(&self) -> Vec<HandlerArm> {
        let read = nullable::checked_value(
            self.first_cell(),
            "A State was read before it was mounted",
            Some((TypeExpr::named(self.fields), self.pos)),
        );
        let on = |cell: &str| self.block(vec![self.set(cell, Expr::Bool(true))], None);
        let mut dispose = vec![self.set("disposed", Expr::Bool(true))];
        if self.ticker {
            dispose.push(self.set("ticker", Expr::Bool(false)));
        }
        let mut arms = vec![
            arm("read", &[], read, self.pos),
            arm("write", &[NEXT], self.block(vec![self.hold(ident(NEXT))], None), self.pos),
            self.mount_arm(),
            self.fresh_arm(),
            arm("markDirty", &[], on("dirty"), self.pos),
            arm("isDirty", &[], ident(&self.cell("dirty")), self.pos),
            arm("dispose", &[], self.block(dispose, None), self.pos),
            arm("isDisposed", &[], ident(&self.cell("disposed")), self.pos),
        ];
        if self.ticker {
            let start = self.block(
                vec![self.set("ticker", Expr::Bool(true))],
                Some(Expr::Bool(true)),
            );
            arms.push(arm("createTicker", &[], start, self.pos));
            arms.push(arm("tickerActive", &[], ident(&self.cell("ticker")), self.pos));
        }
        arms
    }

    fn handled(&self, body: Expr, handler_pos: Position) -> Expr {
        Expr::Handler {
            stage: Stage::Dynamic,
            effect: self.effect.to_owned(),
            arms: self.arms(),
            return_clause: None,
            finally: None,
            body: Box::new(body),
            position: Some(handler_pos),
        }
    }

    fn runner(&self, name: String, parameters: Vec<Parameter>, body: Expr) -> Stmt {
        Stmt::Function {
            name,
            type_params: Vec::new(),
            parameters,
            return_type: None,
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(self.pos),
        }
    }

    fn work_param() -> Parameter {
        Parameter {
            name: WORK.to_owned(),
            ty: None,
            inline_constraint: false,
        }
    }

    fn call_work() -> Expr {
        Expr::Call {
            function: Box::new(ident(WORK)),
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        }
    }

    /// `C_scope(work)`: `work` under the handler alone. `main` runs inside
    /// it, so a callback fired between builds reaches the cells.
    pub(super) fn scope_fn(&self, handler_pos: Position) -> Stmt {
        self.runner(
            scope_name(self.class),
            vec![Self::work_param()],
            self.handled(Self::call_work(), handler_pos),
        )
    }

    /// `C_run(widget, work)`: mounts `widget`, then runs `work` under the handler.
    pub(super) fn run_fn(&self, handler_pos: Position, mount_pos: Position) -> Stmt {
        let widget = self.widget.map(|ty| Parameter {
            name: WIDGET.to_owned(),
            ty: Some(TypeExpr::named(ty)),
            inline_constraint: false,
        });
        let mount = Stmt::Expr {
            value: perform_op(
                self.effect,
                "mount",
                widget.iter().map(|_| ident(WIDGET)).collect(),
                mount_pos,
            ),
            doc: None,
            position: Some(self.pos),
        };
        let body = self.block(vec![mount], Some(Self::call_work()));
        self.runner(
            format!("{}_run", self.class),
            widget.into_iter().chain([Self::work_param()]).collect(),
            self.handled(body, handler_pos),
        )
    }
}
