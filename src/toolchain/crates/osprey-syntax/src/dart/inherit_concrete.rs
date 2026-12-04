//! [FLAVOR-DART-INHERIT-CONCRETE] A subclass of a concrete, field-less class
//! (Flutter's `ChangeNotifier` is the model) inherits that class's instance
//! methods by desugaring: before indexing and lowering, each method the
//! subclass does not override is copied into it, so the subclass lowers on
//! its own with a member of its own for every inherited one, its fields and
//! receiver included. The base keeps its methods for its own instances. A
//! base with instance fields, type parameters or a superclass of its own, and
//! a subclass kept in a `State` handler, are left as they were.
use super::ast::{DartClass, DartDecl, DartFile};
use super::library_parts::SyntaxFile;
use std::collections::BTreeMap;

/// Copy every inheritable method into the subclasses that do not override it.
pub(super) fn copy_inherited_methods(files: &mut [SyntaxFile]) {
    let bases = inheritable_bases(files);
    for (file, _) in files.iter_mut().flatten() {
        for class in classes_mut(file) {
            if let Some(base) = base_of(class, &bases) {
                inherit(class, base);
            }
        }
    }
}

/// Every concrete class declared once in the project whose methods a
/// subclass can carry: no instance fields, type parameters or superclass.
fn inheritable_bases(files: &[SyntaxFile]) -> BTreeMap<String, DartClass> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut bases = BTreeMap::new();
    for (file, _) in files.iter().flatten() {
        for decl in &file.decls {
            let DartDecl::Class(class) = decl else {
                continue;
            };
            *seen.entry(class.name.clone()).or_default() += 1;
            if is_inheritable(class) {
                let _ = bases.insert(class.name.clone(), class.clone());
            }
        }
    }
    bases.retain(|name, _| seen.get(name) == Some(&1));
    bases
}

/// A concrete class with nothing a copied method could not see from the
/// subclass: no instance fields, type parameters or superclass.
pub(super) fn is_inheritable(class: &DartClass) -> bool {
    !class.is_abstract
        && !class.is_sealed
        && !class.is_mixin
        && class.type_params.is_empty()
        && class.superclass.is_none()
        && class.fields.iter().all(|field| field.is_static)
}

/// The inheritable base `class` extends, unless `class` keeps its fields in a
/// `State` handler ([FLAVOR-DART-STATE]).
fn base_of<'b>(class: &DartClass, bases: &'b BTreeMap<String, DartClass>) -> Option<&'b DartClass> {
    if super::state::state_base(class).is_some() {
        return None;
    }
    let super::ast::DartType::Named { name, .. } = class.superclass.as_ref()? else {
        return None;
    };
    bases.get(name)
}

/// Copy `base`'s instance methods that `class` does not declare.
fn inherit(class: &mut DartClass, base: &DartClass) {
    let inherited: Vec<_> = base
        .methods
        .iter()
        .filter(|method| !method.is_static)
        .filter(|method| !class.methods.iter().any(|own| own.name == method.name))
        .cloned()
        .collect();
    class.methods.extend(inherited);
}

fn classes_mut(file: &mut DartFile) -> impl Iterator<Item = &mut DartClass> {
    file.decls.iter_mut().filter_map(|decl| match decl {
        DartDecl::Class(class) => Some(class),
        _ => None,
    })
}
