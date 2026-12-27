//! Which parameters take their value instead of borrowing it: the ones a definition hands back, changed or not.

use super::{loops, Def, Module, Op, Term, Ty};

/// Each such parameter, by definition and place. A definition that hands a parameter to one of these takes it by value
/// too, so the set grows until nothing changes.
pub(super) fn parameters(module: &Module) -> Vec<(String, usize)> {
    let looping = module.defs.iter().flat_map(|def| {
        let places = loops::changing(def).unwrap_or_default().into_iter();
        places.filter_map(|place| {
            let (_, ty) = def.params.get(place)?;
            (!ty.copied()).then(|| (def.name.clone(), place))
        })
    });
    let mut found: Vec<(String, usize)> = looping.collect();
    loop {
        let before = found.len();
        for def in &module.defs {
            leaves(&def.body, &mut |leaf| returned(def, leaf, &mut found));
        }
        if found.len() == before {
            return found;
        }
    }
}

/// The terms that `term` may answer.
fn leaves<'a>(term: &'a Term, each: &mut impl FnMut(&'a Term)) {
    match term {
        Term::If(_, yes, no) => {
            leaves(yes, each);
            leaves(no, each);
        }
        Term::Let(_, _, body) => leaves(body, each),
        Term::Match(_, arms) => arms.iter().for_each(|(_, arm)| leaves(arm, each)),
        other => each(other),
    }
}

fn returned(def: &Def, leaf: &Term, found: &mut Vec<(String, usize)>) {
    match leaf {
        Term::Name(name) => {
            let place = def.params.iter().position(|(param, ty)| {
                param == name && !ty.copied() && !taken_apart(&def.body, name)
            });
            let new = place.map(|place| (def.name.clone(), place));
            found.extend(new.filter(|new| !found.contains(new)));
        }
        // A longer list is the list itself, a longer text is a new one.
        Term::Binary(Op::Append, left, _) if def.result != Ty::Text => returned(def, left, found),
        Term::Call(callee, arguments) => {
            for (place, argument) in arguments.iter().enumerate() {
                let handed = found
                    .iter()
                    .any(|(name, at)| name == callee && *at == place);
                // What a definition hands to itself changed is an accumulator.
                let changed = callee == &def.name && !matches!(argument, Term::Name(_));
                if handed || changed {
                    returned(def, argument, found);
                }
            }
        }
        _ => {}
    }
}

/// Whether `term` takes the value of `name` apart.
fn taken_apart(term: &Term, name: &str) -> bool {
    match term {
        Term::Match(value, arms) => {
            matches!(value.as_ref(), Term::Name(found) if found == name)
                || arms.iter().any(|(_, arm)| taken_apart(arm, name))
        }
        Term::If(_, yes, no) => taken_apart(yes, name) || taken_apart(no, name),
        Term::Let(_, value, body) => taken_apart(value, name) || taken_apart(body, name),
        _ => false,
    }
}
