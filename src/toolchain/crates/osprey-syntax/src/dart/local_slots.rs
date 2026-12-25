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

/// Where a local a closure writes lives: an effect cell, or an object of the
/// slot class named here, which `name` then holds.
#[derive(Debug, Clone)]
pub(super) struct LocalCell {
    /// The cell's effect, or the binding that holds the slot object.
    pub(super) name: String,
    pub(super) ty: DartType,
    pub(super) slot: Option<String>,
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
        match &self.slot {
            None => super::state::perform_op(&self.name, operation, arguments, pos),
            Some(class) => Expr::MethodCall {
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

fn plain_type(name: &str, pos: Position) -> DartType {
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
    }

    /// Whether `var` became a slot object a closure can write from any dynamic
    /// extent, bound in `out`: the file has a class for its concrete type.
    pub(super) fn lower_local_slot(
        &mut self,
        var: &DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) -> bool {
        if !super::static_cells::closure_writes(rest, &var.name) {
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
        if self.is_open(&ty) {
            return false;
        }
        let Some(key) = slot_key(&ty) else {
            return false;
        };
        let Some(class) = self.slots.get(&key).cloned() else {
            drop(self.missing_slots.insert(key, (ty, var.pos)));
            return false;
        };
        if unset.is_some() {
            self.mark_unset(var);
        }
        let value = match var.init.as_ref() {
            Some(init) => self.lower_typed_value(init, Some(&ty)),
            None => self.ctor_default_for_type(Some(&ty), var.pos),
        };
        let position = self.slot_site(var.pos);
        let name = format!("__dart#{}_slot{}", var.name, self.synth_seq);
        out.push(Stmt::Let {
            name: name.clone(),
            mutable: false,
            ty: None,
            value: super::lower_forms::positional_call(&alloc_fn_name(&class), vec![value]),
            doc: None,
            position: Some(position),
        });
        self.unbind_local(&var.name);
        let holder = Some(plain_type(&class, var.pos));
        drop(self.bindings.insert(name.clone(), holder));
        let held = Some(plain_type(&name, var.pos));
        drop(self.bindings.insert(marker(&var.name), held));
        let cell = LocalCell {
            name: name.clone(),
            ty,
            slot: Some(class),
            for_try: false,
        };
        drop(self.slot_cells.insert(name, cell));
        true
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
        fields: vec![DartField {
            is_static: false,
            is_final: false,
            name: FIELD.to_owned(),
            ty: Some(ty.clone()),
            init: None,
            pos,
        }],
        constructors: vec![constructor],
        methods: Vec::new(),
        pos,
        start: 0,
    }
}

/// Non-binding child subexpressions of `expr`, shared by Dart AST walkers so
/// every compound expression variant is visited in one place.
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
        _ => {}
    }
    out
}
