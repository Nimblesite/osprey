//! [FLAVOR-DART-ARITH] A variable or static field declared `num` that is given a
//! whole number and never written again holds an `int`, and Dart shows it as one:
//! `const num k = 3; print(k)` prints `3`. A `num` is a double here, so such a
//! declaration is read as the `int` it is. A local that starts as a `double` is
//! read as one too.
use super::ast::{DartDecl, DartExpr, DartFile, DartStmt, DartType, DartVar};
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use std::collections::BTreeSet;

/// Give every `num` static that only ever holds a whole number the type
/// `int`, or `int?` for a `num?`; whether there was one. `written` names the
/// statics some code assigns, by class and field.
pub(super) fn settle(files: &mut [SyntaxFile], written: &BTreeSet<(String, String)>) -> bool {
    let mut settled = false;
    for (file, _) in files.iter_mut().flatten() {
        for (owner, name, ty, init) in statics(file) {
            if is_whole(init) && !written.contains(&(owner.to_owned(), name.to_owned())) {
                settled |= narrow(ty, "int");
            }
        }
    }
    settled
}

impl Lowerer<'_> {
    /// The local `var` at the type it is, when it is a `num` that starts as a
    /// number known to be an `int` or a `double` and `rest`, the code that can see
    /// it, never writes it.
    pub(super) fn settled_local(&self, var: &DartVar, rest: &[DartStmt]) -> Option<DartVar> {
        let held = self.number_type(var.init.as_ref()?)?;
        if super::static_cells::writes(rest, &var.name) {
            return None;
        }
        let mut settled = var.clone();
        narrow(settled.ty.as_mut()?, held).then_some(settled)
    }

    /// `int` or `double`, when `init` is a literal or a name that says which.
    fn number_type(&self, init: &DartExpr) -> Option<&'static str> {
        match init {
            DartExpr::Float(_) => Some("double"),
            DartExpr::Unary { op, operand } if op == "-" => self.number_type(operand),
            DartExpr::Ident(_) | DartExpr::Int(_) => match self.expression_type_hint(init)? {
                DartType::Named { name, .. } => ["int", "double"].into_iter().find(|n| *n == name),
                _ => None,
            },
            _ => None,
        }
    }
}

type Static<'a> = (&'a str, &'a str, &'a mut DartType, &'a DartExpr);

/// Every top-level variable and static field of `file` that is written with a
/// type and an initializer.
fn statics(file: &mut DartFile) -> Vec<Static<'_>> {
    let mut found = Vec::new();
    for decl in &mut file.decls {
        match decl {
            DartDecl::Var(var) => {
                if let (Some(ty), Some(init)) = (&mut var.ty, &var.init) {
                    found.push(("", var.name.as_str(), ty, init));
                }
            }
            DartDecl::Class(class) => {
                for field in class.fields.iter_mut().filter(|field| field.is_static) {
                    if let (Some(ty), Some(init)) = (&mut field.ty, &field.init) {
                        found.push((class.name.as_str(), field.name.as_str(), ty, init));
                    }
                }
            }
            _ => {}
        }
    }
    found
}

fn is_whole(init: &DartExpr) -> bool {
    match init {
        DartExpr::Int(_) => true,
        DartExpr::Unary { op, operand } => {
            op == "-" && matches!(operand.as_ref(), DartExpr::Int(_))
        }
        _ => false,
    }
}

/// Turn `num` into `held`; whether `ty` was one.
fn narrow(ty: &mut DartType, held: &str) -> bool {
    match ty {
        DartType::Nullable(inner) => narrow(inner, held),
        DartType::Named { name, .. } if name == "num" => {
            held.clone_into(name);
            true
        }
        _ => false,
    }
}
