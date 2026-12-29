//! [FLAVOR-DART-LOCAL-SLOTS] A closure a constructor keeps may run after the
//! block that made it, where that block's handler no longer answers, so a local
//! it writes cannot be an effect cell ([FLAVOR-DART-LOCAL-CELLS]). Such a local
//! is a one-field object of a class this pass adds to the file, kept in the same
//! program-long store as every Dart object with a field that changes (#870).
use super::ast::{
    DartClass, DartCtor, DartDecl, DartExpr, DartField, DartInterpPart, DartParam, DartStmt,
    DartType, DartVar, ParamFormal,
};
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use super::mutable_store::{accessor, alloc_fn_name, GET, SET};
use osprey_ast::{Expr, Position, Stmt};
use std::collections::BTreeMap;

const FIELD: &str = "value";

/// What holds the value of a [`LocalCell`].
#[derive(Debug, Clone)]
pub(super) enum Place {
    /// The effect cell `name`.
    Effect,
    /// The object `name` holds, of the slot class named here.
    Object(String),
    /// A `late` local: the function `name` reads it and `write` writes it
    /// ([FLAVOR-DART-LATE-LOCALS]).
    Late { write: String },
}

/// Where a local a closure writes lives.
#[derive(Debug, Clone)]
pub(super) struct LocalCell {
    /// The cell's effect, the binding that holds the slot object, or the function
    /// that reads a `late` local.
    pub(super) name: String,
    pub(super) ty: DartType,
    pub(super) place: Place,
    /// Whether the cell lives only as long as a `try` ([FLAVOR-DART-THROW]).
    pub(super) for_try: bool,
}

impl LocalCell {
    pub(super) fn read(&self, pos: Position) -> Expr {
        self.access("get", GET, Vec::new(), pos)
    }

    pub(super) fn write(&self, value: Expr, pos: Position) -> Expr {
        self.access("set", SET, vec![value], pos)
    }

    fn access(&self, operation: &str, kind: &str, arguments: Vec<Expr>, pos: Position) -> Expr {
        match &self.place {
            Place::Effect => super::state::perform_op(&self.name, operation, arguments, pos),
            Place::Late { write } => {
                let function = if arguments.is_empty() {
                    &self.name
                } else {
                    write
                };
                super::lower_forms::positional_call(function, arguments)
            }
            Place::Object(class) => Expr::MethodCall {
                target: Box::new(Expr::Identifier(self.name.clone())),
                method: accessor(class, kind, FIELD),
                arguments,
                named_arguments: Vec::new(),
            },
        }
    }
}

/// The binding that says the local `name` is a slot, typed by the binding that
/// holds the object. It leaves scope with its block, as every binding does.
fn marker(name: &str) -> String {
    format!("__dart#slot_of_{name}")
}

pub(super) fn plain_type(name: &str, pos: Position) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: Vec::new(),
        pos,
    }
}

impl Lowerer<'_> {
    /// Where the local `name` lives, when it is a cell or a slot in scope.
    pub(super) fn local_cell(&self, name: &str) -> Option<&LocalCell> {
        if self.bindings.contains_key(name) {
            return None;
        }
        match self.bindings.get(&marker(name)) {
            Some(Some(DartType::Named { name: slot, .. })) => self.slot_cells.get(slot),
            _ => self.local_cells.get(name),
        }
    }

    /// The site of a slot declared at `pos`: `pos` itself, where a diagnostic
    /// about its value belongs, unless another slot already has it.
    fn slot_site(&mut self, pos: Position) -> Position {
        if self.slot_sites.insert((pos.line, pos.column)) {
            return pos;
        }
        self.next_synth_pos(pos)
    }

    /// Whether `name` is a parameter or a local in scope, wherever it lives.
    pub(super) fn is_local(&self, name: &str) -> bool {
        self.bindings.contains_key(name) || self.local_cell(name).is_some()
    }

    /// Forget the plain local or slot `name`, for a new one that shadows it.
    pub(super) fn unbind_local(&mut self, name: &str) {
        drop(self.bindings.remove(name));
        drop(self.bindings.remove(&marker(name)));
        self.drop_mirror(name);
    }

    /// `name` is the slot object `holder` names.
    pub(super) fn bind_slot(&mut self, name: &str, holder: Option<DartType>) {
        drop(self.bindings.insert(marker(name), holder));
    }

    /// The class of a slot of type `ty`. A type this file has no class for yet
    /// is noted, and the file lowered again with one.
    pub(super) fn slot_class(&mut self, ty: &DartType, pos: Position) -> Option<String> {
        if self.is_open(ty) {
            return None;
        }
        let key = slot_key(ty)?;
        let class = self.slots.get(&key).cloned();
        if class.is_none() {
            drop(self.missing_slots.insert(key, (ty.clone(), pos)));
        }
        class
    }

    /// Whether `var` became a slot object a closure can write from any dynamic
    /// extent, bound in `out`: the file has a class for its concrete type.
    pub(super) fn lower_local_slot(
        &mut self,
        var: &DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) -> bool {
        if !super::static_cells::closure_shares(rest, &var.name) {
            return false;
        }
        let unset = super::definite_assignment::starts_null(var);
        let var = unset.as_ref().unwrap_or(var);
        let Some(ty) = var
            .ty
            .clone()
            .or_else(|| var.init.as_ref().and_then(|e| self.expression_type_hint(e)))
        else {
            return false;
        };
        let Some(class) = self.slot_class(&ty, var.pos) else {
            return false;
        };
        if unset.is_some() {
            self.mark_unset(var);
        }
        let value = match var.init.as_ref() {
            Some(init) => self.lower_typed_value(init, Some(&ty)),
            None => self.ctor_default_for_type(Some(&ty), var.pos),
        };
        let holder = self.allocate_slot(&var.name, (&class, ty), value, var.pos, out);
        self.unbind_local(&var.name);
        self.bind_slot(&var.name, Some(plain_type(&holder, var.pos)));
        true
    }

    /// A slot object of `class` that holds `value`, bound in `out` for the
    /// local `local`. Answers its name.
    pub(super) fn allocate_slot(
        &mut self,
        local: &str,
        (class, ty): (&str, DartType),
        value: Expr,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> String {
        let position = self.slot_site(pos);
        let name = format!("__dart#{local}_slot{}", self.synth_seq);
        let made = super::lower_forms::positional_call(&alloc_fn_name(class), vec![value]);
        out.push(super::lower_forms::let_stmt(&name, made, Some(position)));
        let holder = Some(plain_type(class, pos));
        drop(self.bindings.insert(name.clone(), holder));
        let cell = LocalCell {
            name: name.clone(),
            ty,
            place: Place::Object(class.to_owned()),
            for_try: false,
        };
        drop(self.slot_cells.insert(name.clone(), cell));
        name
    }
}

/// The slot classes of one file, by the key of the type each holds.
pub(super) type SlotClasses = BTreeMap<String, String>;

/// The types of a file's slot locals, each by its [`slot_key`].
pub(super) type SlotTypes = BTreeMap<String, (DartType, Position)>;

/// Give each file a class for every slot type its lowering found missing.
/// Whether there was one: the project then has to be lowered again.
pub(super) fn add_slot_classes(
    files: &mut [SyntaxFile],
    outputs: &mut [Option<super::lower::LowerOutput>],
) -> bool {
    let mut added = false;
    for (number, (file, output)) in files.iter_mut().zip(outputs).enumerate() {
        let (Some((file, _)), Some(output)) = (file, output) else {
            continue;
        };
        for (key, (ty, pos)) in std::mem::take(&mut output.missing_slots) {
            let name = format!("LocalSlot{number}_{key}");
            file.decls
                .push(DartDecl::Class(slot_class(&name, &ty, pos)));
            drop(file.slots.insert(key, name));
            added = true;
        }
    }
    added
}

/// A name for `ty` fit for an identifier; `None` for a function type.
pub(super) fn slot_key(ty: &DartType) -> Option<String> {
    match ty {
        DartType::Named { name, args, .. } if !name.contains('.') => {
            let args: Option<Vec<_>> = args.iter().map(slot_key).collect();
            Some(
                args?
                    .iter()
                    .fold(name.clone(), |key, arg| format!("{key}_of_{arg}")),
            )
        }
        DartType::Nullable(inner) => Some(format!("maybe_{}", slot_key(inner)?)),
        _ => None,
    }
}

pub(super) fn names_type(ty: &DartType, wanted: &str) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            name == wanted || args.iter().any(|arg| names_type(arg, wanted))
        }
        DartType::Nullable(inner) => names_type(inner, wanted),
        DartType::Function { params, ret, .. } => {
            params.iter().any(|param| names_type(param, wanted)) || names_type(ret, wanted)
        }
    }
}

/// `class Name { T value; Name(this.value); }`.
fn slot_class(name: &str, ty: &DartType, pos: Position) -> DartClass {
    let constructor = DartCtor {
        named: None,
        is_factory: false,
        params: vec![DartParam {
            name: FIELD.to_owned(),
            ty: None,
            is_named: false,
            is_optional: false,
            formal: ParamFormal::This,
            default: None,
        }],
        body: None,
        initializers: Vec::new(),
        redirect: None,
        pos,
    };
    let field = DartField {
        is_static: false,
        is_final: false,
        is_late: false,
        name: FIELD.to_owned(),
        ty: Some(ty.clone()),
        init: None,
        pos,
    };
    plain_class(name, vec![field], vec![constructor], pos)
}

/// `class Name { fields constructors }`, on its own.
pub(super) fn plain_class(
    name: &str,
    fields: Vec<DartField>,
    constructors: Vec<DartCtor>,
    pos: Position,
) -> DartClass {
    DartClass {
        is_sealed: false,
        is_abstract: false,
        name: name.to_owned(),
        type_params: Vec::new(),
        superclass: None,
        mixins: Vec::new(),
        interfaces: Vec::new(),
        is_mixin: false,
        constraints: Vec::new(),
        fields,
        constructors,
        methods: Vec::new(),
        pos,
        start: 0,
    }
}

/// The subexpressions of `expr`, shared by Dart AST walkers so every compound
/// expression is visited in one place. A closure has none: its body runs when
/// it is called. An arm of a `switch`, the rest of `?.` and the item of a
/// collection `for` come without the names they bind.
pub(super) fn direct_children(expr: &DartExpr) -> Vec<&DartExpr> {
    let mut out = super::collection_maps::literal_children(expr);
    if !out.is_empty() {
        return out;
    }
    match expr {
        DartExpr::Call { callee, args, .. } => {
            out.push(callee);
            out.extend(args.iter().map(|a| &a.value));
        }
        DartExpr::Binary { left, right, .. }
        | DartExpr::Index {
            target: left,
            index: right,
            ..
        }
        | DartExpr::Cascade {
            target: left,
            section: right,
            ..
        }
        | DartExpr::Assign {
            target: left,
            value: right,
            ..
        } => {
            out.push(left);
            out.push(right);
        }
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            out.extend([cond.as_ref(), then_expr.as_ref(), else_expr.as_ref()]);
        }
        DartExpr::Field { target, .. }
        | DartExpr::RuntimeType { target, .. }
        | DartExpr::ConstructorTearOff { target, .. }
        | DartExpr::Instantiation { target, .. }
        | DartExpr::Spread { value: target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Throw(target)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. } => out.push(target),
        DartExpr::Interpolated(parts) => out.extend(parts.iter().filter_map(|p| match p {
            DartInterpPart::Expr(inner) => Some(inner),
            DartInterpPart::Text(_) => None,
        })),
        DartExpr::CollectionIf {
            condition,
            then_item,
            else_item,
            ..
        } => {
            out.push(condition);
            out.push(then_item);
            out.extend(else_item.as_deref());
        }
        DartExpr::SwitchExpr {
            scrutinee, arms, ..
        } => {
            out.push(scrutinee);
            for arm in arms {
                out.extend(arm.guard.iter().chain([&arm.body]));
            }
        }
        DartExpr::NullAware { target, rest, .. } => out.extend([target.as_ref(), rest.as_ref()]),
        DartExpr::CollectionFor { iterable, item, .. } => {
            out.extend([iterable.as_ref(), item.as_ref()]);
        }
        DartExpr::CollectionForLoop { parts, item, .. } => {
            let init = parts.init.as_deref().map(super::branch_effects::own_values);
            out.extend(init.into_iter().flatten());
            out.extend(parts.condition.as_deref().into_iter().chain(&parts.updates));
            out.push(item);
        }
        DartExpr::DotShorthand { .. }
        | DartExpr::Int(_)
        | DartExpr::Float(_)
        | DartExpr::Bool(_)
        | DartExpr::Null
        | DartExpr::Str(_)
        | DartExpr::Ident(_)
        | DartExpr::Unlowered { .. }
        | DartExpr::Lambda { .. }
        | DartExpr::CascadeReceiver(_)
        | DartExpr::List(..)
        | DartExpr::Record(_)
        | DartExpr::NamedRecord(_)
        | DartExpr::Map(..)
        | DartExpr::MapElements(..)
        | DartExpr::MapEntry { .. } => {}
    }
    out
}
