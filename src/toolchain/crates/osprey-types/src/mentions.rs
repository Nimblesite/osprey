//! What the uses of a program's bindings say about each other's variables.
//!
//! Implements [TYPE-GENERICS-APPLY].

use crate::site_applications::Bindings;
use crate::ty::{Type, VarId};
use std::collections::{HashMap, HashSet};

/// One variable that a use binds, and the type it binds it to.
#[derive(Debug)]
struct Origin {
    var: VarId,
    ty: Type,
    /// Whether `var` belongs to a `let`.
    of_let: bool,
    /// Whether the use is what the `let` of the variable in `ty` names:
    /// `identity` in `let alias = identity`.
    named: bool,
}

/// Every origin binding, filed under each variable its type mentions. Growing
/// a site's bindings can only rewrite the origin bindings that mention one of
/// them, so composing through this index visits those alone instead of every
/// binding of every site.
#[derive(Debug, Default)]
pub(crate) struct Mentions {
    origins: HashMap<VarId, Vec<Origin>>,
    /// The different types the uses of a `let` bind each of its variables to.
    uses: HashMap<VarId, Vec<Type>>,
    /// Every variable that some use binds.
    bound: HashSet<VarId>,
}

impl Mentions {
    /// The index of `origins`, where the variables in `lets` belong to `let`
    /// bindings, each with the address of its initializer.
    pub(crate) fn of(origins: &HashMap<usize, Bindings>, lets: &HashMap<VarId, usize>) -> Self {
        let mut index = Mentions {
            origins: HashMap::new(),
            uses: HashMap::new(),
            bound: origins.values().flat_map(HashMap::keys).copied().collect(),
        };
        for (site, bindings) in origins {
            for (var, ty) in bindings {
                index.add(*site, *var, ty, lets);
            }
        }
        index
    }

    fn add(&mut self, site: usize, var: VarId, ty: &Type, lets: &HashMap<VarId, usize>) {
        let of_let = lets.contains_key(&var);
        for v in crate::ty::vars_of(ty) {
            self.origins.entry(v).or_default().push(Origin {
                var,
                ty: ty.clone(),
                of_let,
                named: lets.get(&v) == Some(&site),
            });
        }
        let uses = self.uses.entry(var).or_default();
        if of_let && !uses.contains(ty) {
            uses.push(ty.clone());
        }
    }

    /// `bindings` without a variable of a `let`: `let f = picked()` leaves open
    /// what `f` takes, and its uses say it. One type for all of them is the type
    /// of the value; with several, the call that made it has none to be given.
    pub(crate) fn closed(&self, mut bindings: Bindings) -> Bindings {
        for ty in bindings.values_mut() {
            *ty = self.of_value(ty);
        }
        bindings.retain(|_, ty| !crate::ty::vars_of(ty).iter().any(|var| self.disputed(*var)));
        bindings
    }

    /// `ty` with `Unit` for each variable that no use anywhere binds: the
    /// element of a channel that nothing is sent on may be any type.
    pub(crate) fn unsaid(&self, ty: &Type) -> Type {
        let vars = crate::ty::vars_of(ty).into_iter();
        let open = vars.filter(|var| !self.bound.contains(var));
        crate::env::subst_vars(ty, &open.map(|var| (var, Type::unit())).collect())
    }

    /// Whether two uses of a `let` bind its variable `var` to different types.
    fn disputed(&self, var: VarId) -> bool {
        let uses = self.of_let(var);
        let same = |one, other| self.fits(one, other) || self.fits(other, one);
        uses.iter()
            .any(|one| !uses.iter().all(|other| same(one, other)))
    }

    /// `ty` as the type of a `let`, with what all of its uses say. The value and
    /// everything that reads it need the same one: a call through another type
    /// reads a `float` as the bits of an `int`, and never releases a text.
    pub(crate) fn of_value(&self, ty: &Type) -> Type {
        crate::env::subst_vars(ty, &self.agreed(ty))
    }

    /// Each `let` variable in `ty` that every use binds to one type.
    fn agreed(&self, ty: &Type) -> Bindings {
        let vars = crate::ty::vars_of(ty).into_iter();
        let typed = |var| Some((var, self.single(var)?.clone()));
        vars.filter_map(typed).collect()
    }

    /// The one type that every use of a `let` binds its variable `var` to.
    fn single(&self, var: VarId) -> Option<&Type> {
        let uses = self.of_let(var);
        let ty = uses.iter().find(|ty| !crate::has_type_var(ty))?;
        uses.iter().all(|used| self.fits(used, ty)).then_some(ty)
    }

    /// The types that the uses of a `let` bind its variable `var` to; none for
    /// a variable of anything else.
    fn of_let(&self, var: VarId) -> &[Type] {
        self.uses.get(&var).map_or(&[], Vec::as_slice)
    }

    /// Whether `ty` is what every use of a `let` binds its variable `var` to
    /// under `result`. A lambda called at `string` and at `int` in one instance
    /// of its function has no single type, also where only the `string` comes
    /// from that instance ([TYPE-GENERICS-FN]). A function's own variable is
    /// bound by one call at a time, so its other calls say nothing.
    fn agree(&self, var: VarId, ty: &Type, result: &Bindings) -> bool {
        self.uses.get(&var).is_none_or(|uses| {
            uses.iter()
                .all(|other| self.fits(&crate::env::subst_vars(other, result), ty))
        })
    }

    /// Whether `used` is `ty`, but for variables that nothing binds: the
    /// element of an empty list that nobody fills is of every type.
    fn fits(&self, used: &Type, ty: &Type) -> bool {
        match (used, ty) {
            (Type::Var(open), _) if !self.bound.contains(open) => true,
            (Type::Con { name, args }, Type::Con { name: n, args: a }) => {
                name == n && self.all_fit(args, a)
            }
            (Type::Fun { params, ret }, Type::Fun { params: p, ret: r }) => {
                self.all_fit(params, p) && self.fits(ret, r)
            }
            // A declared record is also written by its name alone.
            (Type::Con { name, args }, Type::Record { name: n, .. })
            | (Type::Record { name: n, .. }, Type::Con { name, args }) => {
                args.is_empty() && name == n
            }
            _ => used == ty,
        }
    }

    fn all_fit(&self, used: &[Type], tys: &[Type]) -> bool {
        used.len() == tys.len() && used.iter().zip(tys).all(|(used, ty)| self.fits(used, ty))
    }
}

/// Compose origins through let aliases and generic wrapper parameters.
/// A source variable with competing replacements remains unspecialized.
pub(crate) fn expanded(bindings: &Bindings, mentions: &Mentions) -> Bindings {
    composed(bindings, mentions, |_| true)
}

/// What one call binds in the body it instantiates. A function that the body
/// calls has variables of its own, which that call binds: bound here as well,
/// the first call decided the type of every other one (#995). Only a call of
/// `alias` in `let alias = identity` goes straight to `identity`, and binds its
/// variables too. The uses of a `let` can agree only once every variable in
/// them has its type, so this reads the call's bindings in the instance that
/// makes it.
pub(crate) fn instantiated(bindings: &Bindings, mentions: &Mentions) -> Bindings {
    let callee = composed(bindings, mentions, |origin| origin.named);
    decided(&callee, mentions, |origin| origin.of_let)
}

/// What one call binds in every site that its instance reaches: its own
/// variables and those of its `let`s. A function that it names or calls gets
/// its types at that site.
pub(crate) fn reached(bindings: &Bindings, mentions: &Mentions) -> Bindings {
    decided(bindings, mentions, |origin| origin.of_let)
}

/// `bindings` with every variable that they decide. One with no single type
/// stays open, whatever an outer instance binds it to.
fn decided(
    bindings: &Bindings,
    mentions: &Mentions,
    follows: impl Fn(&Origin) -> bool,
) -> Bindings {
    let mut result = composed(bindings, mentions, &follows);
    let undecided = replacements(&result, mentions, &follows);
    result.extend(undecided.into_keys().map(|var| (var, Type::Var(var))));
    result
}

fn composed(
    bindings: &Bindings,
    mentions: &Mentions,
    follows: impl Fn(&Origin) -> bool,
) -> Bindings {
    let mut result = bindings.clone();
    loop {
        let candidates = replacements(&result, mentions, &follows);
        let before = result.len();
        result.extend(
            candidates
                .into_iter()
                .filter_map(|(var, ty)| ty.map(|ty| (var, ty))),
        );
        if before == result.len() {
            return result;
        }
    }
}

/// What `result` rewrites each still-unbound origin variable to, or `None`
/// when two origins disagree. An origin binding mentioning none of `result`'s
/// variables is unchanged by it, so only the indexed ones are tried.
fn replacements(
    result: &Bindings,
    mentions: &Mentions,
    follows: &impl Fn(&Origin) -> bool,
) -> HashMap<VarId, Option<Type>> {
    let mut candidates: HashMap<VarId, Option<Type>> = HashMap::new();
    let origins = result.keys().filter_map(|key| mentions.origins.get(key));
    for origin in origins.flatten().filter(|origin| follows(origin)) {
        let Some(ty) = replacement(origin, result) else {
            continue;
        };
        let _ = candidates
            .entry(origin.var)
            .and_modify(|known| *known = known.take().filter(|known| *known == ty))
            .or_insert_with(|| mentions.agree(origin.var, &ty, result).then_some(ty));
    }
    candidates
}

/// The type that `result` gives the variable of `origin`, unless it has one or
/// `result` says nothing of it.
fn replacement(origin: &Origin, result: &Bindings) -> Option<Type> {
    if result.contains_key(&origin.var) {
        return None;
    }
    let ty = crate::env::subst_vars(&origin.ty, result);
    (ty != origin.ty).then_some(ty)
}
