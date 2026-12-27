//! A definition that walks one list: one loop, or the iterator that says the same.

use super::emit::Lines;
use super::types::{binder, mentions, Cx, Held, Scope};
use super::{refused, Op, Pattern, Term, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

/// A definition of the shape `match list with | [] => empty | first :: rest => step`.
pub(super) struct Walk<'a> {
    list: &'a str,
    place: usize,
    empty: &'a Term,
    first: &'a Pattern,
    rest: &'a str,
    step: &'a Term,
}

/// `cx.def` as a walk, when its body is one and it goes on with the rest of the list.
pub(super) fn walk<'a>(cx: &Cx<'a>) -> Option<Walk<'a>> {
    let Term::Match(value, arms) = &cx.def.body else {
        return None;
    };
    let (Term::Name(list), [(Pattern::Empty, empty), (Pattern::Cons(first, rest), step)]) =
        (value.as_ref(), arms.as_slice())
    else {
        return None;
    };
    let Pattern::Name(rest) = rest.as_ref() else {
        return None;
    };
    let place = cx.def.params.iter().position(|(name, _)| name == list)?;
    mentions(step, &cx.def.name).then_some(Walk {
        list,
        place,
        empty,
        first,
        rest,
        step,
    })
}

impl Walk<'_> {
    /// Whether `term` goes on with the rest of the list, and with what for the other parameters.
    fn goes_on<'t>(&self, cx: &Cx<'_>, term: &'t Term) -> Option<&'t [Term]> {
        match term {
            Term::Call(name, arguments) if *name == cx.def.name => {
                let rest = arguments.get(self.place)?;
                matches!(rest, Term::Name(name) if name == self.rest).then_some(arguments)
            }
            _ => None,
        }
    }

    /// The parameters that `arguments` changes, by place.
    fn changed<'t>(
        &'t self,
        cx: &'t Cx<'_>,
        arguments: &'t [Term],
    ) -> impl Iterator<Item = (usize, &'t Term)> {
        let same = |place: usize, argument: &Term| {
            let param = cx.def.params.get(place).map(|(name, _)| name);
            matches!(argument, Term::Name(name) if Some(name) == param)
        };
        let all = arguments.iter().enumerate();
        all.filter(move |(place, argument)| *place != self.place && !same(*place, argument))
    }

    fn item(&self, cx: &Cx<'_>) -> Option<Ty> {
        match &cx.def.params.get(self.place)?.1 {
            Ty::List(item) => Some(item.as_ref().clone()),
            _ => None,
        }
    }

    /// The Rust pattern of one item and the names it binds.
    fn bind(&self, cx: &Cx<'_>, scope: &Scope) -> Result<(String, Scope), Refusal> {
        let item = self
            .item(cx)
            .ok_or_else(|| refused(cx.def, "`[]` takes apart what is no list"))?;
        let Some(name) = binder(self.first, self.step) else {
            return cx.pattern(scope, self.first, &item, Held::Part, self.step);
        };
        let scope = match self.first {
            Pattern::Name(first) => scope.with(first, item, Held::Part),
            _ => scope.clone(),
        };
        Ok((name, scope))
    }
}

/// The body of `cx.def`, which is `walk`.
pub(super) fn body(
    cx: &Cx<'_>,
    walk: &Walk<'_>,
    scope: &Scope,
    out: &mut Lines,
) -> Result<(), Refusal> {
    if let Some(line) = iterator(cx, walk, scope)? {
        out.push(line);
        return Ok(());
    }
    let (item, inner) = walk.bind(cx, scope)?;
    let builds = builds(cx, walk, walk.step);
    if builds {
        out.push(format!("let mut out = {}::new();", container(cx)));
    }
    out.push(format!("for {item} in {} {{", spelled(walk.list)));
    step(cx, walk, &inner, walk.step, out)?;
    out.push("}");
    let none = matches!(walk.empty, Term::List(items) if items.is_empty())
        || matches!(walk.empty, Term::Text(text) if text.is_empty());
    if builds && none {
        out.push("out");
        return Ok(());
    }
    let end = cx.own(scope, walk.empty, &cx.def.result)?;
    if builds {
        out.push(add(cx, &end));
        out.push("out");
    } else {
        out.push(end);
    }
    Ok(())
}

fn container(cx: &Cx<'_>) -> &'static str {
    if cx.def.result == Ty::Text {
        "String"
    } else if cx.def.result.named_values().is_some() {
        "BTreeMap"
    } else {
        "Vec"
    }
}

/// `more` put behind what `out` holds.
fn add(cx: &Cx<'_>, more: &str) -> String {
    if cx.def.result == Ty::Text {
        format!("out.push_str(&{more});")
    } else {
        format!("out.extend({more});")
    }
}

/// Whether some branch of `term` puts something before the answer for the rest.
fn builds(cx: &Cx<'_>, walk: &Walk<'_>, term: &Term) -> bool {
    match term {
        Term::Binary(Op::Cons | Op::Append, _, rest) => {
            walk.goes_on(cx, rest).is_some() || builds(cx, walk, rest)
        }
        Term::If(_, yes, no) => builds(cx, walk, yes) || builds(cx, walk, no),
        Term::Let(_, _, body) => builds(cx, walk, body),
        Term::Match(_, arms) => arms.iter().any(|(_, arm)| builds(cx, walk, arm)),
        _ => false,
    }
}

/// `map`, `flat_map`, `any` or `all`, when the step is one of them.
fn iterator(cx: &Cx<'_>, walk: &Walk<'_>, scope: &Scope) -> Result<Option<String>, Refusal> {
    let Term::Binary(op, one, rest) = walk.step else {
        return Ok(None);
    };
    let plain = walk
        .goes_on(cx, rest)
        .is_some_and(|arguments| walk.changed(cx, arguments).next().is_none());
    if !plain || mentions(one, &cx.def.name) || mentions(one, walk.rest) {
        return Ok(None);
    }
    let text = cx.def.result == Ty::Text;
    let (call, ty, end) = match (op, walk.empty) {
        (Op::Cons, Term::List(none)) if none.is_empty() => {
            let Some(item) = item_of(&cx.def.result) else {
                return Ok(None);
            };
            ("map", item, ".collect()")
        }
        (Op::Append, Term::Text(none)) if none.is_empty() && text => {
            ("map", Ty::Text, ".collect()")
        }
        (Op::Append, Term::List(none)) if none.is_empty() => {
            ("flat_map", cx.def.result.clone(), ".collect()")
        }
        (Op::Or, Term::Bool(false)) => ("any", Ty::Bool, ""),
        (Op::And, Term::Bool(true)) => ("all", Ty::Bool, ""),
        _ => return Ok(None),
    };
    let (item, inner) = walk.bind(cx, scope)?;
    let value = cx.own(&inner, one, &ty)?;
    let list = spelled(walk.list);
    Ok(Some(format!("{list}.iter().{call}(|{item}| {value}){end}")))
}

fn item_of(list: &Ty) -> Option<Ty> {
    match list {
        Ty::List(item) => Some(item.as_ref().clone()),
        _ => None,
    }
}

/// The statements for one item: every branch goes on with the next item or answers.
fn step(
    cx: &Cx<'_>,
    walk: &Walk<'_>,
    scope: &Scope,
    term: &Term,
    out: &mut Lines,
) -> Result<(), Refusal> {
    if let Some(arguments) = walk.goes_on(cx, term) {
        return next(cx, walk, scope, arguments, out);
    }
    match term {
        Term::If(test, yes, no) => {
            out.push(format!("if {} {{", cx.own(scope, test, &Ty::Bool)?));
            step(cx, walk, scope, yes, out)?;
            out.push("} else {");
            step(cx, walk, scope, no, out)?;
            out.push("}");
            Ok(())
        }
        Term::Let(name, value, body) => {
            let (line, scope) = cx.bound(scope, name, value)?;
            out.push(line);
            step(cx, walk, &scope, body, out)
        }
        Term::Match(value, arms) => cx.arms(scope, value, arms, out, &mut |scope, arm, out| {
            step(cx, walk, scope, arm, out)
        }),
        Term::Binary(op, one, rest) if mentions(rest, walk.rest) => {
            match op {
                Op::Cons => {
                    let item = item_of(&cx.def.result)
                        .ok_or_else(|| refused(cx.def, "`::` answers what is no list"))?;
                    let one = cx.own(scope, one, &item)?;
                    let named = cx.def.result.named_values().is_some();
                    out.push(if named {
                        format!("out.extend([{one}]);")
                    } else {
                        format!("out.push({one});")
                    });
                }
                Op::Append => out.push(add(cx, &cx.own(scope, one, &cx.def.result)?)),
                Op::Or => out.push(leave(&cx.own(scope, one, &Ty::Bool)?, true)),
                Op::And => {
                    let one = cx.own(scope, one, &Ty::Bool)?;
                    out.push(leave(&format!("!({one})"), false));
                }
                Op::Eq | Op::Ne => {
                    return Err(refused(
                        cx.def,
                        "it compares the answer for the rest of a list",
                    ))
                }
            }
            step(cx, walk, scope, rest, out)
        }
        answer if mentions(answer, walk.rest) => Err(refused(
            cx.def,
            "it does more with the rest of the list than go on with it",
        )),
        answer => {
            let end = cx.own(scope, answer, &cx.def.result)?;
            if builds(cx, walk, walk.step) {
                out.push(add(cx, &end));
                out.push("return out;");
            } else {
                out.push(format!("return {end};"));
            }
            Ok(())
        }
    }
}

fn leave(test: &str, answer: bool) -> String {
    format!("if {test} {{\nreturn {answer};\n}}")
}

/// Go on with the next item: the parameters that change take their new values, all at once.
fn next(
    cx: &Cx<'_>,
    walk: &Walk<'_>,
    scope: &Scope,
    arguments: &[Term],
    out: &mut Lines,
) -> Result<(), Refusal> {
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (place, argument) in walk.changed(cx, arguments) {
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

/// The parameters of `cx.def` that its loop changes.
pub(super) fn changing(cx: &Cx<'_>, walk: &Walk<'_>) -> Vec<usize> {
    let mut places = Vec::new();
    calls(walk.step, &mut |term| {
        if let Some(arguments) = walk.goes_on(cx, term) {
            places.extend(walk.changed(cx, arguments).map(|(place, _)| place));
        }
    });
    places
}

fn calls<'a>(term: &'a Term, each: &mut impl FnMut(&'a Term)) {
    match term {
        Term::If(_, yes, no) => [yes, no].into_iter().for_each(|term| calls(term, each)),
        Term::Let(_, _, body) | Term::Binary(_, _, body) => calls(body, each),
        Term::Match(_, arms) => arms.iter().for_each(|(_, arm)| calls(arm, each)),
        other => each(other),
    }
}
