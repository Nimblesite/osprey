//! [FLAVOR-DART-LOCAL-SLOTS] A closure a constructor keeps may run after the
//! block that made it, where that block's handler no longer answers, so a local
//! it writes cannot be an effect cell ([FLAVOR-DART-LOCAL-CELLS]). Such a local
//! is a one-field object of a class this pass adds to the file, kept in the same
//! program-long store as every Dart object with a field that changes (#870).
use super::ast::{
    DartClass, DartCtor, DartDecl, DartField, DartFile, DartFn, DartParam, DartStmt, DartType,
    DartVar, ParamFormal,
};
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use super::mutable_store::{accessor, alloc_fn_name, GET, SET};
use osprey_ast::{Expr, Position, Stmt};
use std::collections::{BTreeMap, BTreeSet};

const FIELD: &str = "value";

/// Where a local a closure writes lives: an effect cell, or an object of the
/// slot class named here, which `name` then holds.
#[derive(Debug, Clone)]
pub(super) struct LocalCell {
    /// The cell's effect, or the binding that holds the slot object.
    pub(super) name: String,
    pub(super) ty: DartType,
    pub(super) slot: Option<String>,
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

    /// Forget the plain local or slot `name`, for a new one that shadows it.
    pub(super) fn unbind_local(&mut self, name: &str) {
        drop(self.bindings.remove(name));
        drop(self.bindings.remove(&marker(name)));
    }

    /// Whether `var` became an object a kept closure can write whenever it
    /// runs, bound in `out`: the file has a class for it.
    pub(super) fn lower_local_slot(
        &mut self,
        var: &DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) -> bool {
        if !super::static_cells::kept_closure_writes(rest, &var.name) {
            return false;
        }
        let unset = super::definite_assignment::starts_null(var);
        let var = unset.as_ref().unwrap_or(var);
        let Some((class, ty)) = class_of(&self.slots, var) else {
            return false;
        };
        let class = class.to_owned();
        if unset.is_some() {
            self.mark_unset(var);
        }
        let value = match var.init.as_ref() {
            Some(init) => self.lower_typed_value(init, Some(&ty)),
            None => self.ctor_default_for_type(Some(&ty), var.pos),
        };
        let position = self.next_synth_pos(var.pos);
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
        let slot = Some(class);
        let cell = LocalCell {
            name: name.clone(),
            ty,
            slot,
        };
        drop(self.slot_cells.insert(name, cell));
        true
    }
}

/// The slot classes of one file, by the key of the type each holds.
pub(super) type SlotClasses = BTreeMap<String, String>;

/// Give each file a class for every type its slots hold.
pub(super) fn add_slot_classes(files: &mut [SyntaxFile]) {
    for (number, file) in files.iter_mut().enumerate() {
        let Some((file, _)) = file else { continue };
        let generic = type_parameters(file);
        let mut types = BTreeMap::new();
        for var in super::static_cells::kept_closure_locals(file) {
            let var = super::definite_assignment::starts_null(&var).unwrap_or(var);
            if let Some(ty) = super::hierarchy::top_var_inferred_type(&var)
                && let Some(key) = slot_key(&ty)
                && !generic.iter().any(|name| names_type(&ty, name))
            {
                drop(types.insert(key, (ty, var.pos)));
            }
        }
        for (key, (ty, pos)) in types {
            let name = format!("LocalSlot{number}_{key}");
            file.decls
                .push(DartDecl::Class(slot_class(&name, &ty, pos)));
            drop(file.slots.insert(key, name));
        }
    }
}

/// The slot class for `var`, when a constructor keeps a closure that writes it.
fn class_of<'a>(slots: &'a SlotClasses, var: &DartVar) -> Option<(&'a str, DartType)> {
    let ty = super::hierarchy::top_var_inferred_type(var)?;
    Some((slots.get(&slot_key(&ty)?)?.as_str(), ty))
}

/// A name for `ty` fit for an identifier; `None` for a function type.
fn slot_key(ty: &DartType) -> Option<String> {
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

fn names_type(ty: &DartType, wanted: &str) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            name == wanted || args.iter().any(|arg| names_type(arg, wanted))
        }
        DartType::Nullable(inner) => names_type(inner, wanted),
        DartType::Function { .. } => false,
    }
}

/// Every type parameter the file declares: a slot class has none of its own.
fn type_parameters(file: &DartFile) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for decl in &file.decls {
        match decl {
            DartDecl::Class(class) => {
                found.extend(class.type_params.iter().cloned());
                found.extend(class.methods.iter().flat_map(|m| m.type_params.clone()));
            }
            DartDecl::Function(DartFn { type_params, .. }) => {
                found.extend(type_params.iter().cloned());
            }
            _ => {}
        }
    }
    found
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
