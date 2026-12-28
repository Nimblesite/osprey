//! The names a tree source may bind. The target tells the rest of a list, an unchanged parameter and a built-in by
//! their names, so one name means one thing: a name bound twice, or taken from what the Rust writes itself, is refused.

use super::{refused, Def, Module, Pattern, Term};
use crate::refusal::Refusal;
use crate::rust_names::{spelled, unusable};

/// The names the generated Rust binds by itself.
const WRITTEN: &[&str] = &["out", "longer"];

/// What `value.method` and a call mean before any definition does.
const BUILT_IN: &[&str] = &["contains", "decimal", "isEmpty", "lookup", "toString"];

/// Refuse the first definition of `module` that binds a name which already means something.
pub(super) fn check(module: &Module) -> Result<(), Refusal> {
    let (_, imported) = module.imported;
    for (place, def) in module.defs.iter().enumerate().skip(imported) {
        let earlier = module.defs.iter().take(place);
        if BUILT_IN.contains(&def.name.as_str())
            || earlier.clone().any(|other| other.name == def.name)
        {
            return Err(taken(def, &def.name));
        }
        let mut scope: Vec<String> = module.defs.iter().map(|def| spelled(&def.name)).collect();
        scope.extend(WRITTEN.iter().chain(BUILT_IN).map(|name| spelled(name)));
        let _own = usable(def, &def.name)?;
        for (name, _) in &def.params {
            bind(def, &mut scope, name)?;
        }
        term(def, &scope, &def.body)?;
    }
    Ok(())
}

fn taken(def: &Def, name: &str) -> Refusal {
    refused(
        def,
        format_args!("`{name}` already means something here; choose another name"),
    )
}

/// Refuse a name that Rust cannot spell or keeps for itself.
fn usable(def: &Def, name: &str) -> Result<String, Refusal> {
    let rust = spelled(name);
    match unusable(&rust) {
        Some((_, why)) => Err(refused(
            def,
            format_args!("`{name}` would be `{rust}`, and {why}"),
        )),
        None => Ok(rust),
    }
}

fn bind(def: &Def, scope: &mut Vec<String>, name: &str) -> Result<(), Refusal> {
    let rust = usable(def, name)?;
    if scope.contains(&rust) {
        return Err(taken(def, name));
    }
    scope.push(rust);
    Ok(())
}

/// Every name that `term` binds, against those of `scope`.
fn term(def: &Def, scope: &[String], found: &Term) -> Result<(), Refusal> {
    let all = |terms: &[Term]| terms.iter().try_for_each(|found| term(def, scope, found));
    match found {
        Term::Name(_) | Term::Text(_) | Term::Word(_) | Term::Bool(_) => Ok(()),
        Term::Make(_, terms) | Term::Call(_, terms) | Term::List(terms) => all(terms),
        Term::Not(inner) => term(def, scope, inner),
        Term::Pair(first, second) | Term::Binary(_, first, second) => {
            term(def, scope, first)?;
            term(def, scope, second)
        }
        Term::If(test, yes, no) => [test, yes, no]
            .into_iter()
            .try_for_each(|found| term(def, scope, found)),
        Term::Let(name, value, body) => {
            term(def, scope, value)?;
            let mut inner = scope.to_vec();
            bind(def, &mut inner, name)?;
            term(def, &inner, body)
        }
        Term::Function(names, body) => {
            let mut inner = scope.to_vec();
            names.iter().try_for_each(|name| match name.as_str() {
                "_" => Ok(()),
                name => bind(def, &mut inner, name),
            })?;
            term(def, &inner, body)
        }
        Term::Match(value, arms) => {
            term(def, scope, value)?;
            arms.iter().try_for_each(|(shape, body)| {
                let mut inner = scope.to_vec();
                pattern(def, &mut inner, shape)?;
                term(def, &inner, body)
            })
        }
    }
}

fn pattern(def: &Def, scope: &mut Vec<String>, shape: &Pattern) -> Result<(), Refusal> {
    match shape {
        Pattern::Name(name) => bind(def, scope, name),
        Pattern::Make(_, parts) => parts.iter().try_for_each(|part| pattern(def, scope, part)),
        Pattern::Cons(first, second) | Pattern::Pair(first, second) => {
            pattern(def, scope, first)?;
            pattern(def, scope, second)
        }
        Pattern::Any | Pattern::Word(_) | Pattern::Text(_) | Pattern::Bool(_) | Pattern::Empty => {
            Ok(())
        }
    }
}
