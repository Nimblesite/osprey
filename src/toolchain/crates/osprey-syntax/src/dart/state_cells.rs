//! Storage of a Flutter `State`: its fields live in cells the `C_scope`
//! handler owns for as long as the entry runs, so they outlive a `build` and a
//! callback the widget tree carries away still reads and writes them on a
//! later frame. The widget a `State` is built for is not stored: `C_run`
//! answers `widget` for the build it runs. A host that returns between events
//! carries the cells across in a `C_Snapshot` ([FLAVOR-DART-STATE]).
use super::state::{op_decl, perform_op};
use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, Parameter, Position, Stage, Stmt, TypeExpr, TypeField,
    TypeVariant,
};

const WORK: &str = "work";
const WIDGET: &str = "widget";
const NEXT: &str = "next";
const FIELDS: &str = "fields";
/// `initState` has not run yet: true from creation until the first build takes it.
const FRESH: &str = "fresh";

/// Name of the handler-only runner the entry is wrapped in.
pub(super) fn scope_name(class_name: &str) -> String {
    format!("{class_name}_scope")
}

/// Name of the query that is `true` once, on the first build.
pub(super) fn fresh_name(class_name: &str) -> String {
    format!("{class_name}_takeFresh")
}

/// Name of the effect `C_run` answers `widget` through.
pub(super) fn widget_effect(class_name: &str) -> String {
    format!("{class_name}_Widget")
}

/// One `State` class's cells, effects and runners.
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

fn call(name: &str) -> Expr {
    Expr::Call {
        function: Box::new(ident(name)),
        arguments: Vec::new(),
        named_arguments: Vec::new(),
    }
}

fn work_param() -> Parameter {
    Parameter {
        name: WORK.to_owned(),
        ty: None,
        inline_constraint: false,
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

    fn local(&self, suffix: &str, ty: Option<TypeExpr>, value: Expr) -> Stmt {
        Stmt::Let {
            name: self.cell(suffix),
            mutable: true,
            ty,
            value,
            doc: None,
            position: Some(self.site()),
        }
    }

    fn flags(&self) -> Vec<&'static str> {
        let mut flags = vec!["dirty", "disposed", FRESH];
        if self.ticker {
            flags.push("ticker");
        }
        flags
    }

    fn snapshot_name(&self) -> String {
        format!("{}_Snapshot", self.class)
    }

    fn init(&self) -> Expr {
        call(&format!("{}_init", self.class))
    }

    /// The scope's cells: the fields from their initializers, and the
    /// lifecycle flags.
    fn cells(&self) -> Vec<Stmt> {
        let fields = self.local(
            FIELDS,
            Some(super::synthetic_named(self.fields)),
            self.init(),
        );
        let flags = self
            .flags()
            .into_iter()
            .map(|f| self.local(f, None, Expr::Bool(f == FRESH)));
        std::iter::once(fields).chain(flags).collect()
    }

    /// `C_Snapshot`: every cell's value, for a host to keep between events.
    pub(super) fn snapshot_type(&self) -> Stmt {
        let field = |name: &str, ty: &str| TypeField {
            name: name.to_owned(),
            ty: ty.to_owned(),
            constraint: None,
            effects: None,
        };
        let flags = self.flags().into_iter().map(|f| field(f, "bool"));
        Stmt::Type {
            name: self.snapshot_name(),
            type_params: Vec::new(),
            variants: vec![TypeVariant {
                name: self.snapshot_name(),
                fields: std::iter::once(field(FIELDS, self.fields))
                    .chain(flags)
                    .collect(),
            }],
            alias: None,
            validation_func: None,
            opaque: false,
            doc: None,
            position: Some(self.pos),
        }
    }

    fn snapshot_of(&self, fields: Expr, flag: impl Fn(&str) -> Expr) -> Expr {
        let held = FieldAssignment {
            name: FIELDS.to_owned(),
            value: fields,
        };
        let flags = self.flags().into_iter().map(|f| FieldAssignment {
            name: f.to_owned(),
            value: flag(f),
        });
        Expr::TypeConstructor {
            name: self.snapshot_name(),
            type_args: Vec::new(),
            fields: std::iter::once(held).chain(flags).collect(),
        }
    }

    fn function(
        &self,
        name: &str,
        parameters: Vec<Parameter>,
        ret: Option<&str>,
        body: Expr,
    ) -> Stmt {
        Stmt::Function {
            name: format!("{}_{name}", self.class),
            type_params: Vec::new(),
            parameters,
            return_type: ret.map(super::synthetic_named),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(self.pos),
        }
    }

    /// `C_empty()`, `C_snapshot()` and `C_restore(next)`: the snapshot of a
    /// state no build has touched, of the live cells, and its way back in.
    pub(super) fn snapshot_fns(&self, take_pos: Position, give_pos: Position) -> Vec<Stmt> {
        let snapshot = self.snapshot_name();
        let empty = self.snapshot_of(self.init(), |f| Expr::Bool(f == FRESH));
        let next = Parameter {
            name: NEXT.to_owned(),
            ty: Some(super::synthetic_named(&snapshot)),
            inline_constraint: false,
        };
        let take = perform_op(self.effect, "snapshot", Vec::new(), take_pos);
        let give = perform_op(self.effect, "restore", vec![ident(NEXT)], give_pos);
        vec![
            self.function("empty", Vec::new(), Some(&snapshot), empty),
            self.function("snapshot", Vec::new(), Some(&snapshot), take),
            self.function("restore", vec![next], Some("Unit"), give),
        ]
    }

    pub(super) fn effect_stmt(&self) -> Stmt {
        let snapshot = self.snapshot_name();
        let mut operations = vec![
            op_decl("read", None, self.fields, self.pos),
            op_decl("write", Some(self.fields), "Unit", self.pos),
            op_decl("takeFresh", None, "bool", self.pos),
            op_decl("markDirty", None, "Unit", self.pos),
            op_decl("isDirty", None, "bool", self.pos),
            op_decl("dispose", None, "Unit", self.pos),
            op_decl("isDisposed", None, "bool", self.pos),
            op_decl("snapshot", None, &snapshot, self.pos),
            op_decl("restore", Some(&snapshot), "Unit", self.pos),
        ];
        if self.ticker {
            operations.push(op_decl("createTicker", None, "bool", self.pos));
            operations.push(op_decl("tickerActive", None, "bool", self.pos));
        }
        self.effect_decl(self.effect, operations)
    }

    fn effect_decl(&self, name: &str, operations: Vec<osprey_ast::EffectOperation>) -> Stmt {
        Stmt::Effect {
            stage: Stage::Dynamic,
            name: name.to_owned(),
            type_params: Vec::new(),
            operations,
            doc: None,
            position: Some(self.pos),
        }
    }

    /// `takeFresh`: true once, then false, so `initState` runs on one build.
    fn fresh_arm(&self) -> HandlerArm {
        let was = Stmt::Let {
            name: "__was".to_owned(),
            mutable: false,
            ty: None,
            value: ident(&self.cell(FRESH)),
            doc: None,
            position: Some(self.site()),
        };
        let body = self.block(
            vec![was, self.set(FRESH, Expr::Bool(false))],
            Some(ident("__was")),
        );
        arm("takeFresh", &[], body, self.pos)
    }

    fn snapshot_arms(&self) -> [HandlerArm; 2] {
        let live = self.snapshot_of(ident(&self.cell(FIELDS)), |f| ident(&self.cell(f)));
        let from = |name: &str| Expr::FieldAccess {
            target: Box::new(ident(NEXT)),
            field: name.to_owned(),
        };
        let writes = std::iter::once(FIELDS)
            .chain(self.flags())
            .map(|f| self.set(f, from(f)))
            .collect();
        [
            arm("snapshot", &[], live, self.pos),
            arm("restore", &[NEXT], self.block(writes, None), self.pos),
        ]
    }

    fn arms(&self) -> Vec<HandlerArm> {
        let on = |cell: &str| self.block(vec![self.set(cell, Expr::Bool(true))], None);
        let write = self.block(vec![self.set(FIELDS, ident(NEXT))], None);
        let mut dispose = vec![self.set("disposed", Expr::Bool(true))];
        if self.ticker {
            dispose.push(self.set("ticker", Expr::Bool(false)));
        }
        let mut arms = vec![
            arm("read", &[], ident(&self.cell(FIELDS)), self.pos),
            arm("write", &[NEXT], write, self.pos),
            self.fresh_arm(),
            arm("markDirty", &[], on("dirty"), self.pos),
            arm("isDirty", &[], ident(&self.cell("dirty")), self.pos),
            arm("dispose", &[], self.block(dispose, None), self.pos),
            arm("isDisposed", &[], ident(&self.cell("disposed")), self.pos),
        ];
        arms.extend(self.snapshot_arms());
        if self.ticker {
            let start = self.block(
                vec![self.set("ticker", Expr::Bool(true))],
                Some(Expr::Bool(true)),
            );
            arms.push(arm("createTicker", &[], start, self.pos));
            arms.push(arm(
                "tickerActive",
                &[],
                ident(&self.cell("ticker")),
                self.pos,
            ));
        }
        arms
    }

    fn scoped(&self, handler_pos: Position) -> Expr {
        let handled = Expr::Handler {
            stage: Stage::Dynamic,
            effect: self.effect.to_owned(),
            arms: self.arms(),
            return_clause: None,
            finally: None,
            body: Box::new(call(WORK)),
            position: Some(handler_pos),
        };
        self.block(self.cells(), Some(handled))
    }

    /// `C_scope(work)`: `work` under the handler that owns the cells. The
    /// entry runs inside it, so a callback fired between builds reaches them.
    pub(super) fn scope_fn(&self, handler_pos: Position) -> Stmt {
        let name = scope_name(self.class);
        let name = name
            .strip_prefix(&format!("{}_", self.class))
            .unwrap_or(&name);
        self.function(name, vec![work_param()], None, self.scoped(handler_pos))
    }

    /// The effect a typed `State` reads `widget` through, and its query.
    pub(super) fn widget_stmts(&self, get_pos: Position) -> Vec<Stmt> {
        let Some(widget) = self.widget else {
            return Vec::new();
        };
        let effect = widget_effect(self.class);
        let get = perform_op(&effect, "get", Vec::new(), get_pos);
        vec![
            self.effect_decl(&effect, vec![op_decl("get", None, widget, self.pos)]),
            self.function("widget", Vec::new(), Some(widget), get),
        ]
    }

    /// `C_run(widget, work)`: `work` with `widget` answering the state's
    /// `widget`, as the build it runs is for that widget. A `ChangeNotifier`
    /// has no widget: its `C_run(work)` is a scope of its own with fresh cells.
    pub(super) fn run_fn(&self, handler_pos: Position) -> Stmt {
        let Some(widget) = self.widget else {
            return self.function("run", vec![work_param()], None, self.scoped(handler_pos));
        };
        let parameter = Parameter {
            name: WIDGET.to_owned(),
            ty: Some(super::synthetic_named(widget)),
            inline_constraint: false,
        };
        let body = Expr::Handler {
            stage: Stage::Dynamic,
            effect: widget_effect(self.class),
            arms: vec![arm("get", &[], ident(WIDGET), self.pos)],
            return_clause: None,
            finally: None,
            body: Box::new(call(WORK)),
            position: Some(handler_pos),
        };
        self.function("run", vec![parameter, work_param()], None, body)
    }
}
