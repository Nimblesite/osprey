//! Which parameters take their value instead of borrowing it: the ones a definition hands back, changed or not.

use super::{lists, loops, Def, Module, Op, Pattern, Term, Ty};

/// Each such parameter, by definition and place. A definition that hands a parameter to one of these takes it by value
/// too, so the set grows until nothing changes.
pub(super) fn parameters(module: &Module) -> Vec<(String, usize)> {
    let looping = module.defs.iter().flat_map(|def| {
        let places = loops::changing(def).unwrap_or_else(|| replaced(def));
        places.into_iter().filter_map(|place| {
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

/// The parameters that a walk along a list gives a value nobody else holds long enough to borrow it from.
fn replaced(def: &Def) -> Vec<usize> {
    let Some(walk) = lists::walk(def) else {
        return Vec::new();
    };
    let mut places: Vec<usize> = walk
        .changes(def)
        .into_iter()
        .filter(|(place, new)| {
            let param = def.params.get(*place).map(|(name, _)| name);
            !matches!(new, Term::Text(_))
                && !matches!((new, param), (Term::Name(rest), Some(param)) if is_rest(walk.step, param, rest))
        })
        .map(|(place, _)| place)
        .collect();
    places.sort_unstable();
    places.dedup();
    places
}

/// Whether `term` calls what is left of the list `param` by the name `rest`.
fn is_rest(term: &Term, param: &str, rest: &str) -> bool {
    let inside = |term: &Term| is_rest(term, param, rest);
    match term {
        Term::Match(value, arms) => arms.iter().any(|(pattern, arm)| {
            let taken = matches!(value.as_ref(), Term::Name(name) if name == param);
            let named = matches!(pattern, Pattern::Cons(_, left) if matches!(left.as_ref(), Pattern::Name(name) if name == rest));
            (taken && named) || inside(arm)
        }),
        Term::If(_, yes, no) => inside(yes) || inside(no),
        Term::Let(_, _, body) | Term::Binary(_, _, body) => inside(body),
        _ => false,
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
