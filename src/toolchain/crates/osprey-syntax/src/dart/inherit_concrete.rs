//! [FLAVOR-DART-INHERIT-CONCRETE] A subclass of a concrete class whose
//! instance fields all start from their own initializers (Flutter's
//! `ChangeNotifier` is the model) inherits that class's instance fields and
//! methods by desugaring: before indexing and lowering, each field and method
//! the subclass does not redeclare is copied into it, so the subclass lowers
//! on its own with a member of its own for every inherited one, its fields and
//! receiver included (#706). A class applying a mixin with no `on` constraint
//! takes the mixin's members the same way (#707). The base keeps its members
//! for its own instances. A base with a constructor that takes or sets
//! anything, type parameters or a superclass of its own, and a subclass kept
//! in a `State` handler, are left as they were.
use super::ast::{DartClass, DartDecl, DartFile};
use super::library_parts::SyntaxFile;
use std::collections::BTreeMap;

/// Copy every inheritable member into the subclasses that do not redeclare it.
pub(super) fn copy_inherited_members(files: &mut [SyntaxFile]) {
    let bases = declared_once(files, is_inheritable);
    let mixins = declared_once(files, is_copyable_mixin);
    for (file, _) in files.iter_mut().flatten() {
        for class in classes_mut(file) {
            if super::state::state_base(class).is_some() {
                continue;
            }
            // Dart's precedence: own members, then the last mixin applied,
            // back to the first, then the superclass.
            for mixin in class.mixins.clone().iter().rev() {
                if let Some(source) = named(mixin, &mixins) {
                    inherit(class, source);
                }
            }
            if let Some(base) = base_of(class, &bases) {
                inherit(class, base);
            }
        }
    }
}

/// Every class declared once in the project that `keep` accepts.
fn declared_once(
    files: &[SyntaxFile],
    keep: fn(&DartClass) -> bool,
) -> BTreeMap<String, DartClass> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut bases = BTreeMap::new();
    for (file, _) in files.iter().flatten() {
        for decl in &file.decls {
            let DartDecl::Class(class) = decl else {
                continue;
            };
            *seen.entry(class.name.clone()).or_default() += 1;
            if keep(class) {
                drop(bases.insert(class.name.clone(), class.clone()));
            }
        }
    }
    bases.retain(|name, _| seen.get(name) == Some(&1));
    bases
}

/// A concrete class with nothing a copied member could not see from the
/// subclass: no type parameters, superclass or constructor beyond `C();`,
/// and every instance field set by its own initializer.
pub(super) fn is_inheritable(class: &DartClass) -> bool {
    !class.is_abstract
        && !class.is_sealed
        && !class.is_mixin
        && class.type_params.is_empty()
        && class.superclass.is_none()
        && class.constructors.iter().all(is_trivial)
        && class
            .fields
            .iter()
            .all(|field| field.is_static || field.init.is_some())
}

/// A mixin whose members a class applying it can carry (#707): no `on`
/// constraint or type parameters, every method with a body, and every
/// instance field set by its own initializer.
fn is_copyable_mixin(class: &DartClass) -> bool {
    class.is_mixin
        && class.constraints.is_empty()
        && class.type_params.is_empty()
        && class.methods.iter().all(|method| method.body.is_some())
        && class
            .fields
            .iter()
            .all(|field| field.is_static || field.init.is_some())
}

/// `C();` or `const C();`: a constructor that sets nothing.
fn is_trivial(ctor: &super::ast::DartCtor) -> bool {
    ctor.named.is_none()
        && !ctor.is_factory
        && ctor.params.is_empty()
        && ctor.body.is_none()
        && ctor.initializers.is_empty()
        && ctor.redirect.is_none()
}

/// The inheritable base `class` extends.
fn base_of<'b>(class: &DartClass, bases: &'b BTreeMap<String, DartClass>) -> Option<&'b DartClass> {
    named(class.superclass.as_ref()?, bases)
}

/// The class `ty` names among `classes`.
fn named<'b>(
    ty: &super::ast::DartType,
    classes: &'b BTreeMap<String, DartClass>,
) -> Option<&'b DartClass> {
    let super::ast::DartType::Named { name, .. } = ty else {
        return None;
    };
    classes.get(name)
}

/// Copy `base`'s instance fields and methods that `class` does not declare;
/// the fields go first, in the order Dart lays an instance out.
fn inherit(class: &mut DartClass, base: &DartClass) {
    let fields = base
        .fields
        .iter()
        .filter(|field| !field.is_static)
        .filter(|field| !class.fields.iter().any(|own| own.name == field.name))
        .cloned()
        .collect::<Vec<_>>();
    let own = std::mem::take(&mut class.fields);
    class.fields = fields.into_iter().chain(own).collect();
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
