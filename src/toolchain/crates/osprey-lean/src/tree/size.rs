//! Which types Rust can lay out. A field that is a tree stands in a `Box`, and a list keeps its items elsewhere; an
//! `Option` and a pair hold theirs in place, so a type that holds itself through those alone would have no end.

use super::{Module, Ty};
use crate::refusal::{Code, Refusal};

/// Refuse the first type of `module` that holds itself in place.
pub(super) fn check(module: &Module) -> Result<(), Refusal> {
    let (imported, _) = module.imported;
    for ty in module.types.iter().skip(imported) {
        let mut held = Vec::new();
        in_place(module, &ty.name, &mut held);
        if held.contains(&ty.name.as_str()) {
            let message = format!(
                "`{}` cannot be Rust: it holds itself in an `Option` or a pair, where no `Box` stands.",
                ty.name
            );
            return Err(Refusal::at(Code::UnsupportedType, (1, 0), message));
        }
    }
    Ok(())
}

/// The types that a value of the type `name` holds in place, at any depth.
fn in_place<'m>(module: &'m Module, name: &str, held: &mut Vec<&'m str>) {
    let constructors = module
        .inductive(name)
        .into_iter()
        .flat_map(|ty| &ty.constructors);
    for (_, field) in constructors.flat_map(|constructor| &constructor.fields) {
        // A field that is itself a tree stands in a `Box`.
        if !matches!(field, Ty::Named(_)) {
            parts(module, field, held);
        }
    }
}

fn parts<'m>(module: &'m Module, ty: &'m Ty, held: &mut Vec<&'m str>) {
    match ty {
        Ty::Option(item) => parts(module, item, held),
        Ty::Pair(first, second) => {
            parts(module, first, held);
            parts(module, second, held);
        }
        Ty::Named(name) if !held.contains(&name.as_str()) => {
            held.push(name);
            in_place(module, name, held);
        }
        _ => {}
    }
}
