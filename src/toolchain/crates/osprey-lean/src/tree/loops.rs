//! A definition that ends each step by answering or by starting again: one loop.

use super::emit::{Arm, Lines};
use super::types::{mentions, Cx, Held, Scope};
use super::{lists, refused, Def, Pattern, Term, Ty};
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
            return next(cx, scope, given, changed(cx.def, given), out);
        }
        out.push(lists::leaving(&cx.own(scope, term, &cx.def.result)?));
        Ok(())
    })?;
    out.push("}");
    Ok(())
}

/// Go on with `given`: the parameters that change take their new values, all at once. One that stays the same is still
/// read in the next round, so none of the others may take its value.
pub(super) fn next<'t>(
    cx: &Cx<'_>,
    scope: &Scope,
    given: &[Term],
    changed: impl Iterator<Item = (usize, &'t Term)>,
    out: &mut Lines,
) -> Result<(), Refusal> {
    let scope = &scope.beside(given);
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (place, argument) in changed {
        let Some((name, ty)) = cx.def.params.get(place) else {
            continue;
        };
        if matches!(ty, Ty::Function(..)) {
            let why = format!("it goes on with another function for `{name}`");
            return Err(refused(cx.def, why));
        }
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

/// A list that a loop takes one item from in each round.
pub(super) struct Taken<'t> {
    list: &'t str,
    first: &'t Pattern,
    rest: &'t Pattern,
    empty: &'t Term,
    step: &'t Term,
}

impl Cx<'_> {
    /// The names of the first and the rest, when `value` is the list that each round of a loop takes one item from.
    pub(super) fn takes<'t>(
        &self,
        scope: &Scope,
        value: &'t Term,
        ty: &Ty,
        arms: &'t [(Pattern, Term)],
    ) -> Option<Taken<'t>> {
        let (Term::Name(list), [(Pattern::Empty, empty), (Pattern::Cons(first, rest), step)]) =
            (value, arms)
        else {
            return None;
        };
        let place = self.def.params.iter().position(|(name, _)| name == list)?;
        let changes = changing(self.def)?.contains(&place) && matches!(ty, Ty::List(_));
        let own = matches!(scope.find(list), Some((_, Held::Value)));
        let read = mentions(empty, list) || mentions(step, list);
        (changes && own && !read).then_some(Taken {
            list,
            first,
            rest,
            empty,
            step,
        })
    }

    /// `if` the list is empty the one arm, else its first item comes off and the other arm has both.
    pub(super) fn taking(
        &self,
        scope: &Scope,
        taken: &Taken<'_>,
        item: &Ty,
        out: &mut Lines,
        body: &mut Arm<'_>,
    ) -> Result<(), Refusal> {
        let list = spelled(taken.list);
        out.push(format!("if {list}.is_empty() {{"));
        body(scope, taken.empty, out)?;
        let after = out.otherwise();
        let (first, scope) = self.inner(scope, taken.first, item, Held::Value, taken.step)?;
        out.push(format!("let {first} = {list}.remove(0);"));
        let all = Ty::List(Box::new(item.clone()));
        let (rest, scope) = self.pattern(&scope, taken.rest, &all, Held::Value, taken.step)?;
        if rest != "_" {
            out.push(format!("let {rest} = {list};"));
        }
        body(&scope, taken.step, out)?;
        out.close(after);
        Ok(())
    }
}
