//! A definition that ends each step by answering or by starting again: one loop.

use super::emit::Lines;
use super::types::{mentions, Cx, Scope};
use super::{lists, Def, Term, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

/// The parameters that change when `def` starts again, by place, when it is such a definition and no walk along a list.
pub(super) fn changing(def: &Def) -> Option<Vec<usize>> {
    let mut again = Vec::new();
    if !ends(&def.body, def, &mut again) || again.is_empty() {
        return None;
    }
    let walks = lists::walk(def)
        .is_some_and(|walk| again.iter().all(|call| walk.goes_on(def, call).is_some()));
    if walks {
        return None;
    }
    let starts = again.iter().filter_map(|call| arguments(def, call));
    let mut places: Vec<usize> = starts
        .flat_map(|given| changed(def, given).map(|(place, _)| place))
        .collect();
    places.sort_unstable();
    places.dedup();
    // Going down a tree ends with the tree, and what it goes down stays borrowed.
    let descends = |place: &usize| matches!(def.params.get(*place), Some((_, Ty::Named(_))));
    (!places.iter().any(descends)).then_some(places)
}

/// Whether each branch of `term` answers or starts `def` again. Those that start again go into `again`.
fn ends<'a>(term: &'a Term, def: &Def, again: &mut Vec<&'a Term>) -> bool {
    let plain = |term: &Term| !mentions(term, &def.name);
    match term {
        Term::If(test, yes, no) => plain(test) && ends(yes, def, again) && ends(no, def, again),
        Term::Let(_, value, body) => plain(value) && ends(body, def, again),
        Term::Match(value, arms) => {
            plain(value) && arms.iter().all(|(_, arm)| ends(arm, def, again))
        }
        Term::Call(name, given) if *name == def.name => {
            again.push(term);
            given.iter().all(plain)
        }
        answer => plain(answer),
    }
}

/// What `term` starts `def` again with.
fn arguments<'a>(def: &Def, term: &'a Term) -> Option<&'a [Term]> {
    match term {
        Term::Call(name, given) if *name == def.name => Some(given),
        _ => None,
    }
}

/// The arguments that are not the parameter itself.
pub(super) fn changed<'t>(
    def: &'t Def,
    given: &'t [Term],
) -> impl Iterator<Item = (usize, &'t Term)> {
    let params = given.iter().zip(&def.params).enumerate();
    params.filter_map(|(place, (argument, (name, _)))| {
        let same = matches!(argument, Term::Name(given) if given == name);
        (!same).then_some((place, argument))
    })
}

/// The loop that is the body of `cx.def`.
pub(super) fn body(cx: &Cx<'_>, scope: &Scope, out: &mut Lines) -> Result<(), Refusal> {
    out.push("loop {");
    cx.branches(scope, &cx.def.body, out, &mut |scope, term, out| {
        if let Some(given) = arguments(cx.def, term) {
            return next(cx, scope, changed(cx.def, given), out);
        }
        out.push(lists::leaving(&cx.own(scope, term, &cx.def.result)?));
        Ok(())
    })?;
    out.push("}");
    Ok(())
}

/// Go on: the parameters that change take their new values, all at once.
pub(super) fn next<'t>(
    cx: &Cx<'_>,
    scope: &Scope,
    changed: impl Iterator<Item = (usize, &'t Term)>,
    out: &mut Lines,
) -> Result<(), Refusal> {
    let changed: Vec<_> = changed.collect();
    let scope = &scope.beside(changed.iter().map(|(_, argument)| *argument));
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (place, argument) in changed {
        let Some((name, ty)) = cx.def.params.get(place) else {
            continue;
        };
        names.push(spelled(name));
        values.push(if cx.is_owned(&cx.def.name, place) {
            cx.own(scope, argument, ty)?
        } else {
            cx.borrow(scope, argument, ty)?
        });
    }
    match (names.as_slice(), values.as_slice()) {
        ([], _) => {}
        ([name], [value]) => out.push(format!("{name} = {value};")),
        _ => out.push(format!("({}) = ({});", names.join(", "), values.join(", "))),
    }
    Ok(())
}
