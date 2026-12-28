//! The fewest annotations that give every generated definition its Lean type
//! ([MATH-CODE-EMIT-ELEGANT]).
//!
//! Osprey's checker decides what an unannotated parameter becomes, and it is
//! the only authority on that: arithmetic between two open values defaults to
//! `int`, and `floatDiv` is open over `int` too. So nothing here predicts the
//! checker. The module is emitted, the checker infers it, and the first
//! parameter of each definition whose inferred type does not keep its Lean
//! type ([`holds`]) is annotated; that repeats until every parameter matches.
//! A result must be its Lean type outright: a definition whose result stays
//! open keeps a `name : type` header.

use osprey_lean::{Lean, Refusal, Signature, Written};

/// The annotations of every definition of `lean`, in order.
///
/// # Errors
/// A source that Osprey cannot hold.
pub(crate) fn settled(lean: &Lean) -> Result<Vec<Written>, Refusal> {
    let defs = lean.signatures();
    let mut written = vec![Written::default(); defs.len()];
    // Each round annotates one more parameter or adds a header, so it ends; text
    // the checker cannot read is left as it stands for the build to report.
    while let Some(inferred) = inferred(&lean.osprey(&written)?, lean, &defs) {
        if !refine(&defs, &inferred, &mut written) {
            break;
        }
    }
    Ok(written)
}

/// Each definition's inferred parameter and result types, as Osprey spells them.
type Inferred = Vec<Option<(Vec<String>, String)>>;

fn inferred(text: &str, lean: &Lean, defs: &[Signature]) -> Option<Inferred> {
    let parsed = osprey_syntax::parse_program_with_flavor(text, osprey_syntax::Flavor::Ml);
    if !parsed.errors.is_empty() {
        return None;
    }
    // The published types say `number` where a value stays generic over numbers;
    // a module the full check refuses is read from inference alone.
    let types = osprey_types::check_and_publish(&parsed.program).map_or_else(
        |_| osprey_types::infer_program(&parsed.program),
        |checked| checked.types().clone(),
    );
    Some(
        defs.iter()
            .map(|def| {
                let key = keys(lean, &def.name)
                    .into_iter()
                    .find(|key| types.param_types(key).is_some())?;
                let params = types.param_types(&key)?;
                let result = types.return_type(&key)?;
                Some((
                    params.iter().map(ToString::to_string).collect(),
                    result.to_string(),
                ))
            })
            .collect(),
    )
}

/// Every name the checker may file a module's definition under: assembled
/// projects mangle module members, a lone source keeps their written path.
fn keys(lean: &Lean, name: &str) -> Vec<String> {
    let mut path: Vec<&str> = lean.namespace().into_iter().collect();
    path.extend([lean.name(), name]);
    vec![
        osprey_ast::symbol::mangle(path.iter().copied()),
        osprey_ast::symbol::mangle([lean.name(), name]),
        path.join("::"),
        format!("{}::{name}", lean.name()),
        name.to_owned(),
    ]
}

/// Add the next annotation each definition needs; whether anything was added.
fn refine(defs: &[Signature], inferred: &Inferred, written: &mut [Written]) -> bool {
    let mut changed = false;
    for ((def, found), write) in defs.iter().zip(inferred).zip(written.iter_mut()) {
        if write.header {
            continue;
        }
        let next = found
            .as_ref()
            .and_then(|(params, _)| first_open(def, params, write));
        if let Some(index) = next {
            let _ = write.annotated.insert(index);
            changed = true;
            continue;
        }
        // A constant is not a function the checker files; its value is written from
        // floats, so it is already its type. Any other definition the checker leaves
        // unfiled, or whose result stays open, keeps its whole signature as a header.
        let open = found
            .as_ref()
            .map_or(!def.params.is_empty(), |(_, result)| {
                !concrete(def.result, result)
            });
        if open {
            write.header = true;
            changed = true;
        }
    }
    changed
}

/// The first parameter whose inferred type is not its Lean type and is not yet annotated.
fn first_open(def: &Signature, params: &[String], write: &Written) -> Option<usize> {
    def.params
        .iter()
        .zip(params)
        .enumerate()
        .find(|(index, (ty, found))| !write.annotated.contains(index) && !holds(ty, found))
        .map(|(index, _)| index)
}

/// Whether an inferred result is the Lean type: a result open over every type
/// would let a definition that Lean types as `Bool` return anything.
fn concrete(lean: &str, inferred: &str) -> bool {
    inferred == lean || (lean == "float" && inferred == "number")
}

/// Whether an inferred parameter type keeps the Lean type's meaning: the Lean type itself, or
/// `number` for a Float, which keeps every float a caller passes. A parameter left open (a type
/// variable) is not proven: the checker defaults such a value to `int` at a call that passes an
/// open value, so it is annotated.
fn holds(lean: &str, inferred: &str) -> bool {
    concrete(lean, inferred)
}
