//! Lowering of Flutter `State<T>` subclasses and `setState(VoidCallback)` onto
//! Osprey algebraic effects ([FLAVOR-DART-STATE]).
use super::ast::{DartArg, DartClass, DartExpr, DartType};
use super::collection_maps::literal_children;
use super::lower::Lowerer;
use osprey_ast::{
    EffectOperation, Expr, FieldAssignment, Parameter, Position, Stmt, TypeExpr, TypeField,
    TypeVariant,
};
use std::collections::BTreeSet;

/// Superclass shape for a `State` or `State<W>` subclass.
pub(super) enum StateBase {
    Untyped,
    Typed(String),
}

impl StateBase {
    pub(super) fn widget_type(&self) -> Option<&str> {
        match self {
            Self::Untyped => None,
            Self::Typed(name) => Some(name.as_str()),
        }
    }
}

/// Returns `Some(StateBase)` when `class` extends `State<T>`, `State`, or `ChangeNotifier`.
pub(super) fn state_base(class: &DartClass) -> Option<StateBase> {
    match class.superclass.as_ref()? {
        DartType::Named { name, args, .. } if name == "State" => {
            let widget = args.first().and_then(|arg| match arg {
                DartType::Named { name, .. } => Some(name.clone()),
                DartType::Function { .. } | DartType::Nullable(_) => None,
            });
            Some(widget.map_or(StateBase::Untyped, StateBase::Typed))
        }
        DartType::Named { name, .. } if name == "ChangeNotifier" && !takes_arguments(class) => {
            Some(StateBase::Untyped)
        }
        _ => None,
    }
}

/// Whether a constructor of `class` takes parameters. A `State` is built by
/// its widget and keeps every field in its effect handler, initialised from
/// the field's own initializer; a `ChangeNotifier` whose constructor fills
/// fields from arguments is an ordinary object instead, lowered like any
/// other subclass ([FLAVOR-DART-STATE]).
fn takes_arguments(class: &DartClass) -> bool {
    class
        .constructors
        .iter()
        .any(|ctor| !ctor.params.is_empty())
}

fn method_uses_this(method: &super::ast::DartFn) -> bool {
    match &method.body {
        Some(super::ast::DartFnBody::Expr(expr)) => expr_uses_this(expr),
        Some(super::ast::DartFnBody::Block(stmts, _)) => stmts.iter().any(stmt_uses_this),
        None => false,
    }
}

fn stmt_uses_this(stmt: &super::ast::DartStmt) -> bool {
    use super::ast::DartStmt;
    match stmt {
        DartStmt::Vars(vars) => vars
            .iter()
            .any(|v| v.init.as_ref().is_some_and(expr_uses_this)),
        DartStmt::Return(Some(e), _) | DartStmt::Expr(e, _) | DartStmt::Assign { value: e, .. } => {
            expr_uses_this(e)
        }
        DartStmt::MemberAssign { target, value, .. } => {
            expr_uses_this(target) || expr_uses_this(value)
        }
        DartStmt::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            expr_uses_this(cond)
                || then_branch.iter().any(stmt_uses_this)
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(stmt_uses_this))
        }
        DartStmt::Block(stmts, _) => stmts.iter().any(stmt_uses_this),
        _ => false,
    }
}

fn expr_uses_this(expr: &DartExpr) -> bool {
    match expr {
        DartExpr::Ident(name) => name == "this",
        DartExpr::Call { callee, args, .. } => {
            expr_uses_this(callee) || args.iter().any(|a| expr_uses_this(&a.value))
        }
        DartExpr::Field { target, .. }
        | DartExpr::RuntimeType { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Throw(target) => expr_uses_this(target),
        DartExpr::Binary { left, right, .. } => expr_uses_this(left) || expr_uses_this(right),
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => expr_uses_this(cond) || expr_uses_this(then_expr) || expr_uses_this(else_expr),
        DartExpr::Cascade {
            target, section, ..
        } => expr_uses_this(target) || expr_uses_this(section),
        DartExpr::Lambda { body, .. } => match body.as_ref() {
            super::ast::DartFnBody::Expr(e) => expr_uses_this(e),
            super::ast::DartFnBody::Block(s, _) => s.iter().any(stmt_uses_this),
        },
        _ => literal_children(expr).into_iter().any(expr_uses_this),
    }
}

pub(super) fn effect_name(class_name: &str) -> String {
    format!("{class_name}_Effect")
}

fn fields_type_name(class_name: &str) -> String {
    format!("{class_name}_Fields")
}

pub(super) fn perform_op(effect: &str, operation: &str, args: Vec<Expr>, pos: Position) -> Expr {
    Expr::Perform {
        effect: effect.to_owned(),
        operation: operation.to_owned(),
        arguments: args,
        named_arguments: Vec::new(),
        position: Some(pos),
    }
}

pub(super) fn op_decl(
    name: &str,
    param_ty: Option<&str>,
    ret_ty: &str,
    pos: Position,
) -> EffectOperation {
    let params = param_ty.map_or_else(Vec::new, |p| vec![("next", p)]);
    super::mutable_store::op_decl(name, params, ret_ty, pos)
}

impl Lowerer<'_> {
    pub(super) fn next_perform_pos(&mut self, base: Position) -> Position {
        self.synth_seq = self.synth_seq.saturating_add(1);
        Position {
            line: base.line.max(1),
            column: 100_000_u32.saturating_add(self.synth_seq),
        }
    }

    /// Lower a `class FooState extends State<W>` into a fields record, typed
    /// framework effect, initializer, handler runner, and effectful methods.
    pub(super) fn lower_state_class(
        &mut self,
        class: &DartClass,
        widget_ty: Option<&str>,
    ) -> Vec<Stmt> {
        let fields_name = fields_type_name(&class.name);
        let eff_name = effect_name(&class.name);
        let handler_pos = self.next_perform_pos(class.pos);
        let dirty_pos = self.next_perform_pos(class.pos);
        let disposed_pos = self.next_perform_pos(class.pos);
        let has_ticker = has_ticker_mixin(class);
        let lowered_widget_ty: Option<String> = widget_ty.map(|wt| {
            if self.project.is_some_and(|p| {
                super::hierarchy::widget_subclass_kind(p, wt)
                    == Some(super::hierarchy::WidgetKind::Stateful)
            }) {
                format!("{wt}_Fields")
            } else {
                wt.to_owned()
            }
        });
        let widget_record_ty = lowered_widget_ty.as_deref();
        let is_listenable_notifier = widget_ty.is_none()
            && self
                .project
                .is_some_and(|p| p.vtable_bases.contains_key("Listenable"));
        let (variants, alias) = if is_listenable_notifier {
            (Vec::new(), Some(TypeExpr::named("Listenable")))
        } else {
            (
                vec![TypeVariant {
                    name: class.name.clone(),
                    fields: Vec::new(),
                }],
                None,
            )
        };
        let class_type_stmt = Stmt::Type {
            name: class.name.clone(),
            type_params: Vec::new(),
            variants,
            alias,
            validation_func: None,
            opaque: false,
            doc: self.doc_before(class.start),
            position: Some(class.pos),
        };
        let fresh_pos = self.next_perform_pos(class.pos);
        let run_pos = self.next_perform_pos(class.pos);
        let widget_pos = self.next_perform_pos(class.pos);
        let take_pos = self.next_perform_pos(class.pos);
        let give_pos = self.next_perform_pos(class.pos);
        let fields_type = self.state_fields_type(class, &fields_name);
        let init_fn = self.state_init_fn(class, &fields_name);
        let cells = super::state_cells::StateCells {
            class: &class.name,
            effect: &eff_name,
            fields: &fields_name,
            widget: widget_record_ty,
            ticker: has_ticker,
            pos: class.pos,
            seq: std::cell::Cell::new(self.synth_seq),
        };
        let mut out = vec![class_type_stmt, fields_type, cells.snapshot_type()];
        out.extend(cells.snapshot_fns(take_pos, give_pos));
        out.extend(cells.widget_stmts(widget_pos));
        out.extend([
            cells.effect_stmt(),
            init_fn,
            cells.scope_fn(handler_pos),
            cells.run_fn(run_pos),
            state_flag_fn(class, &eff_name, "takeFresh", fresh_pos),
            state_flag_fn(class, &eff_name, "isDirty", dirty_pos),
            state_flag_fn(class, &eff_name, "isDisposed", disposed_pos),
        ]);
        self.synth_seq = cells.seq.get();
        if is_listenable_notifier
            && let Some(project) = self.project
            && let Some(vbase) = project.vtable_bases.get("Listenable")
        {
            out.push(listenable_notifier_ctor_fn(class, project, vbase));
        }
        if has_ticker {
            for op in ["createTicker", "tickerActive"] {
                let p = self.next_perform_pos(class.pos);
                out.push(state_flag_fn(class, &eff_name, op, p));
            }
        }
        self.lower_state_methods(class, widget_ty, widget_record_ty, eff_name, &mut out);
        out
    }

    fn lower_state_methods(
        &mut self,
        class: &DartClass,
        widget_ty: Option<&str>,
        widget_record_ty: Option<&str>,
        eff_name: String,
        out: &mut Vec<Stmt>,
    ) {
        let mut field_names: BTreeSet<String> = super::lower_forms::instance_field_names(class)
            .into_iter()
            .collect();
        if widget_ty.is_some() {
            let _ = field_names.insert("widget".to_owned());
        }
        let prev_fields = std::mem::replace(&mut self.current_fields, field_names);
        let prev_effect = self.state_effect.replace(eff_name);
        let prev_types = self.install_field_types(&class.fields);
        if let Some(wt) = widget_ty {
            drop(self.field_types.insert(
                "widget".to_owned(),
                DartType::Named {
                    name: wt.to_owned(),
                    args: Vec::new(),
                    pos: class.pos,
                },
            ));
            if self
                .project
                .is_some_and(|p| p.classes.contains_key("BuildContext"))
            {
                drop(self.field_types.insert(
                    "context".to_owned(),
                    DartType::Named {
                        name: "BuildContext".to_owned(),
                        args: Vec::new(),
                        pos: class.pos,
                    },
                ));
            }
        }
        // The fields live in the effect handler, so no `==` dispatch reaches
        // an equality override ([FLAVOR-DART-EQUALITY]).
        for method in class
            .methods
            .iter()
            .filter(|method| method.name != super::equality_overrides::EQUALITY)
        {
            if let Some(mut stmt) = self.lower_function(method, None) {
                if let Stmt::Function {
                    name,
                    parameters,
                    body,
                    position,
                    ..
                } = &mut stmt
                {
                    if let (Some(wt), Some(wt_fields)) = (widget_ty, widget_record_ty)
                        && wt != wt_fields
                    {
                        for param in parameters.iter_mut() {
                            if param
                                .ty
                                .as_ref()
                                .is_some_and(|t| t.name == wt && t.generic_params.is_empty())
                            {
                                param.ty = Some(super::synthetic_named(wt_fields));
                            }
                        }
                    }
                    if method.is_static || self.multi_state_file {
                        *name = format!("{}_{name}", class.name);
                    }
                    if !method.is_static && method_uses_this(method) {
                        let inner = body.clone();
                        *body = Expr::Block {
                            statements: vec![Stmt::Let {
                                name: "this".to_owned(),
                                mutable: false,
                                ty: None,
                                value: Expr::TypeConstructor {
                                    name: class.name.clone(),
                                    type_args: Vec::new(),
                                    fields: Vec::new(),
                                },
                                doc: None,
                                position: *position,
                            }],
                            value: Some(Box::new(inner)),
                            position: *position,
                        };
                    }
                }
                out.push(stmt);
            }
        }
        self.state_effect = prev_effect;
        self.current_fields = prev_fields;
        self.field_types = prev_types;
    }

    fn state_fields_type(&self, class: &DartClass, fields_name: &str) -> Stmt {
        let mut fields = Vec::new();
        for f in class.fields.iter().filter(|f| !f.is_static) {
            let inferred =
                f.ty.clone()
                    .or_else(|| f.init.as_ref().and_then(|e| self.expression_type_hint(e)));
            fields.push(TypeField {
                name: f.name.clone(),
                ty: inferred
                    .as_ref()
                    .map_or_else(|| "any".to_owned(), |t| self.type_string(t)),
                constraint: None,
                effects: None,
            });
        }
        Stmt::Type {
            name: fields_name.to_owned(),
            type_params: Vec::new(),
            variants: vec![TypeVariant {
                name: fields_name.to_owned(),
                fields,
            }],
            alias: None,
            validation_func: None,
            opaque: false,
            doc: None,
            position: Some(class.pos),
        }
    }

    fn state_init_fn(&mut self, class: &DartClass, fields_name: &str) -> Stmt {
        let mut assigns = Vec::new();
        for f in class.fields.iter().filter(|f| !f.is_static) {
            let value = match &f.init {
                Some(expr) => self.lower_typed_value(expr, f.ty.as_ref()),
                None => self.default_state_field_expr(f.ty.as_ref()),
            };
            assigns.push(FieldAssignment {
                name: f.name.clone(),
                value,
            });
        }
        Stmt::Function {
            name: format!("{}_init", class.name),
            type_params: Vec::new(),
            parameters: Vec::new(),
            return_type: Some(super::synthetic_named(fields_name)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: Expr::TypeConstructor {
                name: fields_name.to_owned(),
                type_args: Vec::new(),
                fields: assigns,
            },
            doc: None,
            position: Some(class.pos),
        }
    }

    /// Lower a field read inside a `State` subclass method/closure via `perform Effect.read()`.
    pub(super) fn lower_state_read(&mut self, name: &str) -> Option<Expr> {
        let eff = self.state_effect.clone()?;
        if !self.current_fields.contains(name) {
            return None;
        }
        let pos = self.next_perform_pos(Position::default());
        // `widget` is the widget of the build that is running, not a stored field.
        if name == "widget"
            && let Some(class) = eff.strip_suffix("_Effect")
        {
            let effect = super::state_cells::widget_effect(class);
            return Some(perform_op(&effect, "get", Vec::new(), pos));
        }
        Some(Expr::FieldAccess {
            target: Box::new(perform_op(&eff, "read", Vec::new(), pos)),
            field: name.to_owned(),
        })
    }

    /// Lower a field assignment inside a `State` subclass method/closure via `read` + `write`.
    pub(super) fn lower_state_assign(
        &mut self,
        name: &str,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Stmt> {
        let eff = self.state_effect.clone()?;
        if !self.current_fields.contains(name) {
            return None;
        }
        let field_hint = self.field_types.get(name).cloned();
        let value_hint = self.expression_type_hint(value);
        let rhs = self.lower_expr(value);
        let new_val = match op {
            Some(bin_op) => super::lower_forms::apply_compound_op(
                bin_op,
                field_hint.as_ref(),
                value_hint.as_ref(),
                super::lower_forms::field_access_ident("__st", name),
                rhs,
                pos,
            ),
            None => rhs,
        };
        let calls = self.calls(value);
        let mut read = |name: &str| {
            let state = perform_op(&eff, "read", Vec::new(), self.next_perform_pos(pos));
            super::lower_forms::let_stmt(name, state, Some(self.temp_pos(pos)))
        };
        let mut statements = vec![read("__st")];
        // What the value calls may write other fields, which this write keeps.
        let new_val = if calls {
            let made = "__stMade";
            let state = read("__st");
            let at = Some(self.temp_pos(pos));
            statements.extend([super::lower_forms::let_stmt(made, new_val, at), state]);
            Expr::Identifier(made.to_owned())
        } else {
            new_val
        };
        let write_pos = self.next_perform_pos(pos);
        let updated = Expr::Update {
            record: "__st".to_owned(),
            fields: vec![FieldAssignment {
                name: name.to_owned(),
                value: new_val,
            }],
        };
        let write_expr = perform_op(&eff, "write", vec![updated], write_pos);
        Some(Stmt::Expr {
            value: Expr::Block {
                statements,
                value: Some(Box::new(write_expr)),
                position: Some(pos),
            },
            doc: None,
            position: Some(pos),
        })
    }

    /// Lower `setState(() { ... })` inside a `State` subclass into executing
    /// the callback and performing `markDirty()`.
    pub(super) fn lower_set_state(&mut self, args: &[DartArg], pos: Position) -> Option<Expr> {
        let eff = self.state_effect.clone()?;
        let callback = args.first().map(|a| self.lower_expr(&a.value))?;
        let call_stmt = Stmt::Expr {
            value: Expr::Call {
                function: Box::new(callback),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            },
            doc: None,
            position: Some(pos),
        };
        let dirty_pos = self.next_perform_pos(pos);
        let dirty = perform_op(&eff, "markDirty", Vec::new(), dirty_pos);
        Some(Expr::Block {
            statements: vec![call_stmt],
            value: Some(Box::new(dirty)),
            position: Some(pos),
        })
    }

    /// Lower `notifyListeners()` inside a `ChangeNotifier` subclass into `perform Effect.markDirty()`.
    pub(super) fn lower_notify_listeners(&mut self, pos: Position) -> Option<Expr> {
        let eff = self.state_effect.clone()?;
        let dirty_pos = self.next_perform_pos(pos);
        Some(perform_op(&eff, "markDirty", Vec::new(), dirty_pos))
    }

    /// Lower `super.dispose()` / `super.initState()` / `super.didUpdateWidget(...)`
    /// inside a `State` (including `SingleTickerProviderStateMixin`) or `ChangeNotifier` subclass.
    pub(super) fn lower_state_super_call(&mut self, method: &str, pos: Position) -> Option<Expr> {
        let eff = self.state_effect.clone()?;
        match method {
            "dispose" => {
                let dispose_pos = self.next_perform_pos(pos);
                Some(perform_op(&eff, "dispose", Vec::new(), dispose_pos))
            }
            "initState"
            | "build"
            | "didUpdateWidget"
            | "didChangeDependencies"
            | "reassemble"
            | "deactivate"
            | "activate" => Some(Expr::Block {
                statements: Vec::new(),
                value: None,
                position: Some(pos),
            }),
            _ => None,
        }
    }
}

fn has_ticker_mixin(class: &DartClass) -> bool {
    class.mixins.iter().any(|m| {
        matches!(
            m,
            DartType::Named { name, .. }
                if name == "SingleTickerProviderStateMixin" || name == "TickerProviderStateMixin"
        )
    })
}

/// `C_<op>()`: performs the state effect's flag operation `op` at the
/// unique `perform` site; the function itself sits at its class, so it is a
/// companion of the class's own documentation ([DOC-EXPORT-COMPANION]).
fn state_flag_fn(class: &DartClass, eff_name: &str, op: &str, perform: Position) -> Stmt {
    Stmt::Function {
        name: format!("{}_{op}", class.name),
        type_params: Vec::new(),
        parameters: Vec::new(),
        return_type: Some(super::synthetic_named("bool")),
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body: perform_op(eff_name, op, Vec::new(), perform),
        doc: None,
        position: Some(class.pos),
    }
}

fn listenable_notifier_ctor_fn(
    class: &DartClass,
    project: &super::hierarchy::ProjectIndex,
    vbase: &super::hierarchy::VtableBase,
) -> Stmt {
    let mut fields: Vec<FieldAssignment> = Vec::new();
    if vbase.nominal_runtime_type {
        fields.push(super::lower_runtime_type::runtime_type_assignment(
            &class.name,
        ));
    }
    for slot in project.family_slots("Listenable") {
        fields.push(FieldAssignment {
            name: slot.name(),
            value: slot.empty_value(),
        });
    }
    for method in &vbase.methods {
        let params: Vec<Parameter> = method
            .params
            .iter()
            .map(|p| Parameter {
                name: format!("_{}", p.name),
                ty: p
                    .ty
                    .as_ref()
                    .map(|t| super::synthetic_type(super::lower::dart_lower_type(t))),
                inline_constraint: false,
            })
            .collect();
        let unit = Expr::Block {
            statements: Vec::new(),
            value: None,
            position: Some(class.pos),
        };
        fields.push(FieldAssignment {
            name: method.name.clone(),
            value: Expr::Lambda {
                parameters: params,
                return_type: None,
                body: Box::new(unit),
                position: Some(class.pos),
            },
        });
    }
    super::lower_forms::plain_fn(
        format!("{}_new", class.name),
        Vec::new(),
        Vec::new(),
        Some(TypeExpr::named("Listenable")),
        Expr::TypeConstructor {
            name: "Listenable".to_owned(),
            type_args: Vec::new(),
            fields,
        },
        Some(class.pos),
    )
}

impl Lowerer<'_> {
    fn default_state_field_expr(&mut self, ty: Option<&DartType>) -> Expr {
        self.default_expr_for_type(ty, None, true, Expr::Integer(0))
    }
}
