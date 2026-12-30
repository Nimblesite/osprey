//! Explicit call substitutions by source site, shared between a program's types
//! and every specialized copy of them. Implements [TYPE-GENERICS-APPLY].
//!
//! Lowering a generic call specializes the program's types against that call's
//! bindings, and every application site's bindings must see them too. Copying
//! and rewriting every site's map on each call made a program's lowering grow
//! with its call sites times its generic calls. The sites stay shared instead,
//! and each specialization's bindings are queued and applied, in order, to the
//! one site a lookup reads.

use crate::mentions::{instantiated, reached, Mentions};
use crate::ty::{Type, VarId};
use std::collections::HashMap;
use std::sync::Arc;

/// One site's bindings: a type variable → the type the call applies to it.
pub(crate) type Bindings = HashMap<VarId, Type>;

/// Every application site's bindings, with the specializations still to apply.
#[derive(Debug, Clone, Default)]
pub struct SiteApplications {
    sites: Arc<HashMap<(u32, u32), Bindings>>,
    pending: Vec<Arc<Bindings>>,
    /// Every use of the program, for the variables of its `let`s.
    mentions: Arc<Mentions>,
}

impl SiteApplications {
    /// The bindings at `site`, with every specialization applied in order,
    /// and those of the `let`s that they settle. A type that only the uses of
    /// a `let` know is theirs when they agree, and is left out when they don't.
    #[must_use]
    pub fn get(&self, site: &(u32, u32)) -> Option<Bindings> {
        self.sites.get(site).map(|bindings| {
            let own = self
                .pending
                .iter()
                .fold(bindings.clone(), |current, applied| {
                    current
                        .into_iter()
                        .map(|(var, ty)| (var, crate::env::subst_vars(&ty, applied)))
                        .collect()
                });
            self.settled(&self.mentions.closed(own))
        })
    }

    /// `bindings` with the variables of the `let`s that they settle.
    pub(crate) fn settled(&self, bindings: &Bindings) -> Bindings {
        instantiated(bindings, &self.mentions)
    }

    /// `ty` with a type for each variable that no use of the program binds.
    pub(crate) fn unsaid(&self, ty: &Type) -> Type {
        self.mentions.unsaid(ty)
    }

    /// The same sites in a program whose uses are `mentions`.
    pub(crate) fn among(self, mentions: Mentions) -> Self {
        Self {
            mentions: Arc::new(mentions),
            ..self
        }
    }

    /// Records a site's bindings. Elaboration does this before any
    /// specialization, so an inserted site is read under the same queue as the rest.
    pub(crate) fn insert(&mut self, site: (u32, u32), bindings: Bindings) {
        drop(Arc::make_mut(&mut self.sites).insert(site, bindings));
    }

    /// The same sites, read under `bindings` after every earlier
    /// specialization: a call inside a call of the same function has its own.
    #[must_use]
    pub(crate) fn specialized(&self, bindings: &Bindings) -> Self {
        let reached = Arc::new(reached(bindings, &self.mentions));
        let outer = self.pending.iter().map(|outer| without(outer, &reached));
        let pending = outer.chain([Arc::clone(&reached)]).collect();
        Self {
            sites: Arc::clone(&self.sites),
            pending,
            mentions: Arc::clone(&self.mentions),
        }
    }
}

/// `outer` but for the variables that `inner` binds again.
fn without(outer: &Arc<Bindings>, inner: &Bindings) -> Arc<Bindings> {
    if outer.keys().any(|var| inner.contains_key(var)) {
        let kept = outer.iter().filter(|(var, _)| !inner.contains_key(var));
        Arc::new(kept.map(|(var, ty)| (*var, ty.clone())).collect())
    } else {
        Arc::clone(outer)
    }
}

impl FromIterator<((u32, u32), Bindings)> for SiteApplications {
    fn from_iter<I: IntoIterator<Item = ((u32, u32), Bindings)>>(sites: I) -> Self {
        Self {
            sites: Arc::new(sites.into_iter().collect()),
            pending: Vec::new(),
            mentions: Arc::default(),
        }
    }
}
