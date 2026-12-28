//! Clojure's own macros, each rewriting its form into simpler forms before
//! anything is lowered, as Clojure's compiler does.
//! Implements [FLAVOR-CLOJURE-MACROS].
use super::form::{Form, Shape};
use osprey_ast::Position;

/// What expanding a call of a macro gives: a form, or why it cannot be read.
pub(super) type Expansion = Result<Form, String>;

type Macro = fn(&[Form], &mut Names, Position) -> Expansion;

/// Fresh names no program can write, for the values a macro holds.
#[derive(Default)]
pub(super) struct Names(usize);

impl Names {
    pub(super) fn fresh(&mut self, base: &str) -> String {
        self.0 += 1;
        format!("{base}__{}", self.0)
    }

    fn symbol(&mut self, base: &str, pos: Position) -> Form {
        Form::symbol(&self.fresh(base), pos)
    }
}

/// The macro named `name`, if Clojure's core has it and this flavor does.
pub(super) fn find(name: &str) -> Option<Macro> {
    Some(match name {
        "when" => when,
        "when-not" => when_not,
        "if-not" => if_not,
        "if-let" => if_let,
        "when-let" => when_let,
        "if-some" => if_some,
        "when-some" => when_some,
        "when-first" => when_first,
        "cond" => cond,
        "condp" => condp,
        "case" => case,
        "and" => |args, names, pos| Ok(until(args, false, Shape::Bool(true), names, pos)),
        "or" => |args, names, pos| Ok(until(args, true, Shape::Nil, names, pos)),
        "->" => thread_first,
        "->>" => thread_last,
        "as->" => thread_as,
        "some->" => some_first,
        "some->>" => some_last,
        "cond->" => cond_first,
        "cond->>" => cond_last,
        "doto" => doto,
        "doseq" => doseq,
        "dotimes" => dotimes,
        "for" => comprehension,
        "assert" => assert,
        _ => return None,
    })
}

fn nil(pos: Position) -> Form {
    Form::new(Shape::Nil, pos)
}

pub(super) fn usage(form: &str) -> String {
    format!("Clojure cannot read this form. Write it as `{form}`.")
}

fn body(forms: &[Form], pos: Position) -> Form {
    match forms {
        [only] => only.clone(),
        _ => Form::call("do", forms.to_vec(), pos),
    }
}

fn branch(test: Form, yes: Form, no: Form, pos: Position) -> Form {
    Form::call("if", vec![test, yes, no], pos)
}

fn bind(name: Form, value: Form, result: Form, pos: Position) -> Form {
    Form::call(
        "let",
        vec![Form::vector(vec![name, value], pos), result],
        pos,
    )
}

fn when(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let [test, rest @ ..] = args else {
        return Err(usage("(when test body)"));
    };
    Ok(branch(test.clone(), body(rest, pos), nil(pos), pos))
}

fn when_not(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let [test, rest @ ..] = args else {
        return Err(usage("(when-not test body)"));
    };
    Ok(branch(test.clone(), nil(pos), body(rest, pos), pos))
}

fn if_not(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    match args {
        [test, no] => Ok(branch(test.clone(), nil(pos), no.clone(), pos)),
        [test, no, yes] => Ok(branch(test.clone(), yes.clone(), no.clone(), pos)),
        _ => Err(usage("(if-not test then else)")),
    }
}

/// `(if-let [name value] then else)`: `test` says whether the value passes.
fn if_bound(
    args: &[Form],
    names: &mut Names,
    pos: Position,
    test: impl FnOnce(Form) -> Form,
) -> Option<Form> {
    let (binding, then, otherwise) = match args {
        [binding, then] => (binding, then, nil(pos)),
        [binding, then, otherwise] => (binding, then, otherwise.clone()),
        _ => return None,
    };
    let [name, value] = binding.as_vector()? else {
        return None;
    };
    let held = names.symbol("held", pos);
    let yes = bind(name.clone(), held.clone(), then.clone(), pos);
    Some(bind(
        held.clone(),
        value.clone(),
        branch(test(held), yes, otherwise, pos),
        pos,
    ))
}

fn if_let(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    if_bound(args, names, pos, |held| held).ok_or_else(|| usage("(if-let [name value] then else)"))
}

fn if_some(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    if_bound(args, names, pos, |held| {
        Form::call("clojure.core/some?", vec![held], pos)
    })
    .ok_or_else(|| usage("(if-some [name value] then else)"))
}

fn when_let(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let [binding, rest @ ..] = args else {
        return Err(usage("(when-let [name value] body)"));
    };
    if_let(&[binding.clone(), body(rest, pos)], names, pos)
        .map_err(|_unnamed| usage("(when-let [name value] body)"))
}

fn when_some(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let [binding, rest @ ..] = args else {
        return Err(usage("(when-some [name value] body)"));
    };
    if_some(&[binding.clone(), body(rest, pos)], names, pos)
        .map_err(|_unnamed| usage("(when-some [name value] body)"))
}

fn when_first(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let wrong = || usage("(when-first [name values] body)");
    let [binding, rest @ ..] = args else {
        return Err(wrong());
    };
    let Some([name, values]) = binding.as_vector() else {
        return Err(wrong());
    };
    let held = names.symbol("held", pos);
    let first = Form::call("clojure.core/first", vec![held.clone()], pos);
    let yes = bind(name.clone(), first, body(rest, pos), pos);
    let seq = Form::call("clojure.core/seq", vec![values.clone()], pos);
    Ok(bind(
        held.clone(),
        seq,
        branch(held, yes, nil(pos), pos),
        pos,
    ))
}

fn cond(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    if args.len() % 2 == 1 {
        return Err(usage("(cond test value … :else value)"));
    }
    Ok(args.chunks(2).rev().fold(nil(pos), |otherwise, clause| {
        let [test, value] = clause else {
            return otherwise;
        };
        match &test.shape {
            Shape::Keyword(_) | Shape::Bool(true) => value.clone(),
            _ => branch(test.clone(), value.clone(), otherwise, test.pos),
        }
    }))
}

fn no_match(value: Form, pos: Position) -> Form {
    Form::call("osprey/no-match", vec![value], pos)
}

fn condp(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let [test, value, clauses @ ..] = args else {
        return Err(usage("(condp test value candidate result … default)"));
    };
    if clauses
        .iter()
        .any(|form| matches!(&form.shape, Shape::Keyword(name) if name == ">>"))
    {
        return Err(crate::unsupported("Clojure", "`:>>` in `condp`"));
    }
    let (call, held) = (names.symbol("test", pos), names.symbol("held", pos));
    let (pairs, last) = split_default(clauses);
    let otherwise = last.unwrap_or_else(|| no_match(held.clone(), pos));
    let chosen = pairs
        .iter()
        .rev()
        .fold(otherwise, |otherwise, (key, result)| {
            let asks = Form::list(vec![call.clone(), key.clone(), held.clone()], key.pos);
            branch(asks, result.clone(), otherwise, key.pos)
        });
    let inner = bind(held, value.clone(), chosen, pos);
    Ok(bind(call, test.clone(), inner, pos))
}

/// The candidate and result pairs of `clauses`, and the default after them.
fn split_default(clauses: &[Form]) -> (Vec<(Form, Form)>, Option<Form>) {
    let pairs = clauses
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (key.clone(), value.clone()))
        .collect();
    let last = (clauses.len() % 2 == 1).then(|| clauses.last().cloned());
    (pairs, last.flatten())
}

/// The constants one clause of a `case` takes: a list of them, or one.
fn constants(key: &Form) -> &[Form] {
    match &key.shape {
        Shape::List(constants) => constants,
        _ => std::slice::from_ref(key),
    }
}

fn case(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let [value, clauses @ ..] = args else {
        return Err(usage("(case value constant result … default)"));
    };
    let held = names.symbol("held", pos);
    let (pairs, last) = split_default(clauses);
    let mut seen: Vec<&Shape> = Vec::new();
    for constant in pairs.iter().flat_map(|(key, _)| constants(key)) {
        if seen.contains(&&constant.shape) {
            return Err(
                "Two clauses of this `case` have the same constant. Remove one of them.".into(),
            );
        }
        seen.push(&constant.shape);
    }
    let otherwise = last.unwrap_or_else(|| no_match(held.clone(), pos));
    let is = |constant: &Form| {
        let quoted = Form::call("quote", vec![constant.clone()], constant.pos);
        Form::call("clojure.core/=", vec![held.clone(), quoted], constant.pos)
    };
    let chosen = pairs
        .iter()
        .rev()
        .fold(otherwise, |otherwise, (key, result)| {
            let test = Form::call(
                "clojure.core/or",
                constants(key).iter().map(is).collect(),
                key.pos,
            );
            branch(test, result.clone(), otherwise, key.pos)
        });
    Ok(bind(held, value.clone(), chosen, pos))
}

/// `and` stops at the first value that is false, `or` at the first that is
/// true. Without a value, each answers `none`.
fn until(args: &[Form], stop: bool, none: Shape, names: &mut Names, pos: Position) -> Form {
    let Some((last, before)) = args.split_last() else {
        return Form::new(none, pos);
    };
    before.iter().rev().fold(last.clone(), |rest, form| {
        let held = names.symbol("held", pos);
        let (yes, no) = if stop {
            (held.clone(), rest)
        } else {
            (rest, held.clone())
        };
        bind(held.clone(), form.clone(), branch(held, yes, no, pos), pos)
    })
}

/// `value` put into the call `step`, first or last.
fn threaded(value: Form, step: &Form, first: bool) -> Form {
    match &step.shape {
        Shape::List(items) if !items.is_empty() => {
            let mut items = items.clone();
            let place = if first { 1 } else { items.len() };
            items.insert(place, value);
            Form::list(items, step.pos)
        }
        _ => Form::list(vec![step.clone(), value], step.pos),
    }
}

fn thread(args: &[Form], first: bool) -> Expansion {
    let Some((value, steps)) = args.split_first() else {
        return Err(usage("(-> value steps…)"));
    };
    Ok(steps
        .iter()
        .fold(value.clone(), |value, step| threaded(value, step, first)))
}

fn thread_first(args: &[Form], _: &mut Names, _: Position) -> Expansion {
    thread(args, true)
}

fn thread_last(args: &[Form], _: &mut Names, _: Position) -> Expansion {
    thread(args, false)
}

fn thread_as(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let [value, name, steps @ ..] = args else {
        return Err(usage("(as-> value name steps…)"));
    };
    let mut bindings = vec![name.clone(), value.clone()];
    for step in steps {
        bindings.extend([name.clone(), step.clone()]);
    }
    Ok(Form::call(
        "let",
        vec![Form::vector(bindings, pos), name.clone()],
        pos,
    ))
}

fn some_threaded(args: &[Form], names: &mut Names, pos: Position, first: bool) -> Expansion {
    let Some((value, steps)) = args.split_first() else {
        return Err(usage("(some-> value steps…)"));
    };
    Ok(steps.iter().fold(value.clone(), |value, step| {
        let held = names.symbol("held", pos);
        let missing = Form::call("clojure.core/nil?", vec![held.clone()], pos);
        let next = threaded(held.clone(), step, first);
        bind(held, value, branch(missing, nil(pos), next, pos), pos)
    }))
}

fn some_first(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    some_threaded(args, names, pos, true)
}

fn some_last(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    some_threaded(args, names, pos, false)
}

fn cond_threaded(args: &[Form], names: &mut Names, pos: Position, first: bool) -> Expansion {
    let Some((value, clauses)) = args.split_first().filter(|(_, rest)| rest.len() % 2 == 0) else {
        return Err(usage("(cond-> value test step …)"));
    };
    Ok(clauses.chunks(2).fold(value.clone(), |value, clause| {
        let [test, step] = clause else { return value };
        let held = names.symbol("held", pos);
        let next = threaded(held.clone(), step, first);
        let chosen = branch(test.clone(), next, held.clone(), pos);
        bind(held, value, chosen, pos)
    }))
}

fn cond_first(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    cond_threaded(args, names, pos, true)
}

fn cond_last(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    cond_threaded(args, names, pos, false)
}

fn doto(args: &[Form], names: &mut Names, pos: Position) -> Expansion {
    let Some((value, steps)) = args.split_first() else {
        return Err(usage("(doto value steps…)"));
    };
    let held = names.symbol("held", pos);
    let mut forms: Vec<_> = steps
        .iter()
        .map(|step| threaded(held.clone(), step, true))
        .collect();
    forms.push(held.clone());
    Ok(bind(held, value.clone(), body(&forms, pos), pos))
}

/// The message ends with the test as it is written, as Clojure's does.
fn assert(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let literal = |words: &str| Form::new(Shape::Text(words.into()), pos);
    let (test, message) = match args {
        [test] => (test, vec![literal("Assert failed: ")]),
        [test, message] => (
            test,
            vec![literal("Assert failed: "), message.clone(), literal("\n")],
        ),
        _ => return Err(usage("(assert test message)")),
    };
    let quoted = Form::call("quote", vec![test.clone()], pos);
    let written = Form::call("clojure.core/pr-str", vec![quoted], pos);
    let message = message.into_iter().chain([written]).collect();
    let message = Form::call("clojure.core/str", message, pos);
    let fails = Form::call("osprey/fail-with", vec![message], pos);
    Ok(branch(test.clone(), nil(pos), fails, pos))
}

fn function(name: Form, inner: Form, pos: Position) -> Form {
    Form::call("fn", vec![Form::vector(vec![name], pos), inner], pos)
}

/// The bindings and modifiers of `doseq` and `for`, innermost last, around
/// `inner`. `none` is the result where a `:when` says no, and `each` calls a
/// function on every item.
fn over(clauses: &[Form], inner: Form, each: &str, none: &Form) -> Expansion {
    let [name, value, rest @ ..] = clauses else {
        return Ok(inner);
    };
    let nested = over(rest, inner, each, none)?;
    Ok(match &name.shape {
        Shape::Keyword(word) if word == "when" => {
            branch(value.clone(), nested, none.clone(), name.pos)
        }
        Shape::Keyword(word) if word == "let" => {
            Form::call("let", vec![value.clone(), nested], name.pos)
        }
        Shape::Keyword(word) => {
            return Err(crate::unsupported("Clojure", &format!("`:{word}` here")));
        }
        _ => Form::call(
            each,
            vec![function(name.clone(), nested, name.pos), value.clone()],
            name.pos,
        ),
    })
}

fn clauses<'a>(form: Option<&'a Form>, wanted: &str) -> Result<&'a [Form], String> {
    form.and_then(Form::as_vector)
        .filter(|items| !items.is_empty() && items.len() % 2 == 0)
        .filter(|items| {
            !matches!(
                items.first().map(|form| &form.shape),
                Some(Shape::Keyword(_))
            )
        })
        .ok_or_else(|| usage(wanted))
}

fn doseq(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let bindings = clauses(args.first(), "(doseq [name values] body)")?;
    let inner = body(args.get(1..).unwrap_or_default(), pos);
    over(bindings, inner, "clojure.core/run!", &nil(pos))
}

fn dotimes(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let bindings = clauses(args.first(), "(dotimes [name count] body)")?;
    let [name, count] = bindings else {
        return Err(usage("(dotimes [name count] body)"));
    };
    let inner = body(args.get(1..).unwrap_or_default(), pos);
    let range = Form::call("clojure.core/range", vec![count.clone()], pos);
    Ok(Form::call(
        "clojure.core/run!",
        vec![function(name.clone(), inner, pos), range],
        pos,
    ))
}

fn comprehension(args: &[Form], _: &mut Names, pos: Position) -> Expansion {
    let bindings = clauses(args.first(), "(for [name values] body)")?;
    let [_, inner] = args else {
        return Err(usage("(for [name values] body)"));
    };
    let one = Form::vector(vec![inner.clone()], pos);
    over(bindings, one, "clojure.core/mapcat", &nil(pos))
}
