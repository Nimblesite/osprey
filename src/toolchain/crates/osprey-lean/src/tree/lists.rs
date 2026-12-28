//! A definition that walks one list: one loop, or the iterator that says the same.

use super::emit::Lines;
use super::types::{binder, mentions, Cx, Held, Scope};
use super::{loops, refused, Def, Op, Pattern, Term, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

/// A definition of the shape `match list with | [] => empty | first :: rest => step`.
pub(super) struct Walk<'a> {
    list: &'a str,
    pub(super) place: usize,
    pub(super) empty: &'a Term,
    pub(super) first: &'a Pattern,
    rest: &'a str,
    pub(super) step: &'a Term,
}

/// `def` as a walk, when its body is one and it goes on with the rest of the list.
pub(super) fn walk(def: &Def) -> Option<Walk<'_>> {
    let Term::Match(value, arms) = &def.body else {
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
    let place = def.params.iter().position(|(name, _)| name == list)?;
    mentions(step, &def.name).then_some(Walk {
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
    pub(super) fn goes_on<'t>(&self, def: &Def, term: &'t Term) -> Option<&'t [Term]> {
        match term {
            Term::Call(name, arguments) if *name == def.name => {
                let rest = arguments.get(self.place)?;
                matches!(rest, Term::Name(name) if name == self.rest).then_some(arguments)
            }
            _ => None,
        }
    }

    /// The parameters that `arguments` changes, by place.
    fn changed<'t>(
        &'t self,
        def: &'t Def,
        arguments: &'t [Term],
    ) -> impl Iterator<Item = (usize, &'t Term)> {
        loops::changed(def, arguments).filter(|(place, _)| *place != self.place)
    }

    /// Every new value that the walk along `def` gives a parameter, by place.
    pub(super) fn changes<'t>(&'t self, def: &'t Def) -> Vec<(usize, &'t Term)> {
        let mut all = Vec::new();
        calls(self.step, &mut |term| {
            if let Some(arguments) = self.goes_on(def, term) {
                all.extend(self.changed(def, arguments));
            }
        });
        all
    }

    fn item(&self, cx: &Cx<'_>) -> Option<Ty> {
        cx.def.params.get(self.place)?.1.item()
    }

    /// `item`, or only its value when the walk goes along a map and never reads a name, and which of the two it is.
    fn values(&self, cx: &Cx<'_>, item: String) -> (String, bool) {
        let map = matches!(cx.def.params.get(self.place), Some((_, Ty::Map(_))));
        let value = item
            .strip_prefix("(_, ")
            .and_then(|rest| rest.strip_suffix(')'));
        match value.filter(|_| map) {
            Some(value) => (value.to_owned(), true),
            None => (item, false),
        }
    }

    /// The Rust pattern of one item and the names it binds.
    fn bind(&self, cx: &Cx<'_>, scope: &Scope) -> Result<(String, Scope), Refusal> {
        let item = self
            .item(cx)
            .ok_or_else(|| refused(cx.def, "`[]` takes apart what is no list"))?;
        let Some(name) = binder(self.first, self.step) else {
            return cx.inner(scope, self.first, &item, Held::Part, self.step);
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
    // Lean's list is what is left of it at each step, and the loop's is the whole of it.
    if mentions(walk.step, walk.list) || mentions(walk.empty, walk.list) {
        let why = format!(
            "it reads the whole of `{}` while it walks along it",
            walk.list
        );
        return Err(refused(cx.def, why));
    }
    let builds = builds(walk, walk.step);
    if let Some(line) = iterator(cx, walk, scope)? {
        out.push(line);
        return Ok(());
    }
    let (item, inner) = walk.bind(cx, scope)?;
    if builds {
        out.push(format!("let mut out = {}::new();", container(cx)));
    }
    let (item, values) = walk.values(cx, item);
    let list = spelled(walk.list);
    let each_of = if values { ".values()" } else { "" };
    out.push(format!("for {item} in {list}{each_of} {{"));
    step(cx, walk, &inner, walk.step, out)?;
    out.push("}");
    if builds && nothing(walk.empty) {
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

/// Whether `term` is `[]` or `""`, whichever way it goes.
pub(super) fn nothing(term: &Term) -> bool {
    match term {
        Term::List(items) => items.is_empty(),
        Term::Text(text) => text.is_empty(),
        Term::Binary(Op::Append, left, right) => nothing(left) && nothing(right),
        Term::If(_, yes, no) => nothing(yes) && nothing(no),
        Term::Let(_, _, body) => nothing(body),
        Term::Match(_, arms) => arms.iter().all(|(_, arm)| nothing(arm)),
        _ => false,
    }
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

/// Whether [`step`] puts something in `out` on some way through `term`: before the answer for the rest of the list,
/// however deep inside an `if`, a `match` or a `let` that answer stands.
fn builds(walk: &Walk<'_>, term: &Term) -> bool {
    match term {
        Term::Binary(op, _, rest) if mentions(rest, walk.rest) => {
            matches!(op, Op::Cons | Op::Append) || builds(walk, rest)
        }
        Term::If(_, yes, no) => builds(walk, yes) || builds(walk, no),
        Term::Let(_, _, body) => builds(walk, body),
        Term::Match(_, arms) => arms.iter().any(|(_, arm)| builds(walk, arm)),
        _ => false,
    }
}

/// `map`, `flat_map`, `any` or `all`, when the step is one of them.
fn iterator(cx: &Cx<'_>, walk: &Walk<'_>, scope: &Scope) -> Result<Option<String>, Refusal> {
    let Term::Binary(op, one, rest) = walk.step else {
        return Ok(None);
    };
    let plain = walk
        .goes_on(cx.def, rest)
        .is_some_and(|arguments| walk.changed(cx.def, arguments).next().is_none());
    if !plain || mentions(one, &cx.def.name) || mentions(one, walk.rest) {
        return Ok(None);
    }
    let text = cx.def.result == Ty::Text;
    let (call, ty, end) = match (op, walk.empty) {
        (Op::Cons, Term::List(none)) if none.is_empty() => {
            let Some(item) = cx.def.result.item() else {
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
    let (item, values) = walk.values(cx, item);
    let each_of = if values { "values" } else { "iter" };
    let list = spelled(walk.list);
    let whole = format!("({item})");
    let each = match value.strip_suffix(&whole) {
        Some(function) if function.chars().all(|c| c.is_alphanumeric() || c == '_') => {
            function.to_owned()
        }
        _ => format!("|{item}| {value}"),
    };
    Ok(Some(format!("{list}.{each_of}().{call}({each}){end}")))
}

/// The statements for one item: every branch goes on with the next item or answers.
fn step(
    cx: &Cx<'_>,
    walk: &Walk<'_>,
    scope: &Scope,
    term: &Term,
    out: &mut Lines,
) -> Result<(), Refusal> {
    cx.branches(scope, term, out, &mut |scope, term, out| match term {
        Term::Call(..) if walk.goes_on(cx.def, term).is_some() => {
            let arguments = walk.goes_on(cx.def, term).unwrap_or_default();
            loops::next(cx, scope, arguments, walk.changed(cx.def, arguments), out)
        }
        Term::Binary(op, one, rest) if mentions(rest, walk.rest) => {
            let scope = &scope.beside([one.as_ref(), rest.as_ref()]);
            out.push(before(cx, scope, *op, one)?);
            step(cx, walk, scope, rest, out)
        }
        answer if mentions(answer, walk.rest) => Err(refused(
            cx.def,
            "it does more with the rest of the list than go on with it",
        )),
        answer if builds(walk, walk.step) => {
            if !nothing(answer) {
                out.push(add(cx, &cx.own(scope, answer, &cx.def.result)?));
            }
            out.push("return out;");
            Ok(())
        }
        answer => {
            out.push(leaving(&cx.own(scope, answer, &cx.def.result)?));
            Ok(())
        }
    })
}

/// What `one op` does before the answer for the rest of the list.
fn before(cx: &Cx<'_>, scope: &Scope, op: Op, one: &Term) -> Result<String, Refusal> {
    match op {
        Op::Cons => {
            let item = cx
                .def
                .result
                .item()
                .ok_or_else(|| refused(cx.def, "`::` answers what is no list"))?;
            let one = cx.own(scope, one, &item)?;
            Ok(if cx.def.result.named_values().is_some() {
                format!("out.extend([{one}]);")
            } else {
                format!("out.push({one});")
            })
        }
        // Nothing before the rest is nothing to do.
        Op::Append if nothing(one) => Ok(String::new()),
        Op::Append => Ok(add(cx, &cx.own(scope, one, &cx.def.result)?)),
        Op::Or => Ok(leave(&cx.own(scope, one, &Ty::Bool)?, true)),
        Op::And => {
            let one = cx.own(scope, one, &Ty::Bool)?;
            Ok(leave(&format!("!({one})"), false))
        }
        Op::Eq | Op::Ne => Err(refused(
            cx.def,
            "it compares the answer for the rest of a list",
        )),
    }
}

/// `return answer;`
pub(super) fn leaving(answer: &str) -> String {
    format!("return {answer};")
}

fn leave(test: &str, answer: bool) -> String {
    format!("if {test} {{\nreturn {answer};\n}}")
}

fn calls<'a>(term: &'a Term, each: &mut impl FnMut(&'a Term)) {
    match term {
        Term::If(_, yes, no) => [yes, no].into_iter().for_each(|term| calls(term, each)),
        Term::Let(_, _, body) | Term::Binary(_, _, body) => calls(body, each),
        Term::Match(_, arms) => arms.iter().for_each(|(_, arm)| calls(arm, each)),
        other => each(other),
    }
}
