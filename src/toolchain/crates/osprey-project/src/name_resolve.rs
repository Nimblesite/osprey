//! Logical path lookup with lexical precedence and boundary checks.
//! Implements [MODULES-RESOLUTION] and [MODULES-EXPORTS].

use crate::collect_support::Diagnostics;
use crate::model::SymbolKey;
use crate::resolve::{Context, Locals, Resolver};
use osprey_ast::Position;

impl Resolver<'_> {
    pub(crate) fn resolve_bare(
        &mut self,
        name: &str,
        context: &Context,
        position: Option<Position>,
    ) -> Option<SymbolKey> {
        let scope = self.scopes.get(context.contribution);
        for depth in (0..=context.module.len()).rev() {
            let mut path = context.module.get(..depth).unwrap_or_default().to_vec();
            path.push(name.to_string());
            let key = SymbolKey::new(context.namespace.clone(), path);
            if self.symbol_visible(&key, context) {
                return Some(self.tracked(key, context));
            }
        }
        if scope.is_some_and(|scope| scope.is_ambiguous(name)) {
            self.error(
                context.source,
                position,
                format!("ambiguous imported name `{name}`"),
            );
            return None;
        }
        let key = scope.and_then(|scope| scope.member(name)).cloned()?;
        let _ = self
            .used_imports
            .insert((context.contribution, name.to_string()));
        Some(self.tracked(key, context))
    }

    pub(crate) fn resolve_path(
        &mut self,
        segments: &[String],
        context: &Context,
        position: Option<Position>,
    ) -> Option<SymbolKey> {
        let Some(first) = segments.first() else {
            self.error(context.source, position, "empty symbol path");
            return None;
        };
        for (key, binding) in self.path_candidates(first, segments, context) {
            if !self.graph.declarations.contains_key(&key) {
                continue;
            }
            if let Some(hidden) = self.hidden_boundary(&key, context) {
                self.error(
                    context.source,
                    position,
                    format!(
                    "Module `{}` is private, so code outside its parent module cannot reach into it. Use its items from inside that parent module.",
                    hidden.source_name()
                ),
                );
                return None;
            }
            if self.symbol_visible(&key, context) {
                if let Some(binding) = binding {
                    let _ = self.used_imports.insert((context.contribution, binding));
                }
                return Some(self.tracked(key, context));
            }
            self.error(
                context.source,
                position,
                format!(
                    "`{}` is private to its module. Mark it `export` there, or use it only inside that module.",
                    key.source_name()
                ),
            );
            return None;
        }
        self.error(
            context.source,
            position,
            format!(
                "`{}` is not defined. Check its spelling, or declare or import it.",
                segments.join("::")
            ),
        );
        None
    }

    pub(crate) fn resolve_value_key(&mut self, name: &str, context: &Context) -> Option<SymbolKey> {
        if name.contains("::") {
            let segments = name.split("::").map(str::to_string).collect::<Vec<_>>();
            self.resolve_path(&segments, context, None)
        } else {
            self.resolve_bare(name, context, None)
        }
    }

    /// Rewrite `name` to its link name. A path that fails to resolve was
    /// already reported by [`Self::resolve_path`], so it stays as written.
    pub(crate) fn rewrite_value_name(&mut self, name: &mut String, context: &Context) {
        let key = self.resolve_value_key(name, context);
        self.link_resolved(name, key.as_ref());
    }

    pub(crate) fn link_resolved(&mut self, name: &mut String, key: Option<&SymbolKey>) {
        if let Some(key) = key {
            *name = self.link_name(key, false);
        }
    }

    pub(crate) fn rewrite_effect_name(
        &mut self,
        name: &mut String,
        context: &Context,
        locals: &mut Locals,
    ) {
        // A local capability (`let db = instance Store`) names a value, not
        // a declaration, so module resolution leaves it alone
        // ([EFFECTS-INSTANCE]).
        if locals.values.contains(name.as_str()) {
            return;
        }
        let arguments = osprey_ast::effect_name::instantiation(name).map(str::to_owned);
        let mut head = osprey_ast::effect_name::base(name).to_owned();
        self.rewrite_value_name(&mut head, context);
        *name = match arguments {
            Some(arguments) => {
                let arguments = self.rewrite_type_text(&arguments, context, locals);
                format!("{head}<{arguments}>")
            }
            None => head,
        };
    }

    fn path_candidates(
        &self,
        first: &str,
        segments: &[String],
        context: &Context,
    ) -> Vec<(SymbolKey, Option<String>)> {
        let tail = segments.get(1..).unwrap_or_default();
        let scope = self.scopes.get(context.contribution);
        let mut candidates = Vec::new();
        for depth in (0..=context.module.len()).rev() {
            let mut path = context.module.get(..depth).unwrap_or_default().to_vec();
            path.extend_from_slice(segments);
            candidates.push((SymbolKey::new(context.namespace.clone(), path), None));
        }
        if let Some(base) = scope.and_then(|scope| scope.alias(first)) {
            candidates.push((extend_key(base, tail), Some(first.to_string())));
        }
        if let Some(base) = scope.and_then(|scope| scope.member(first)) {
            candidates.push((extend_key(base, tail), Some(first.to_string())));
        }
        if self.graph.namespaces.contains_key(first) {
            candidates.push((SymbolKey::new(first, tail.to_vec()), None));
        }
        candidates
    }

    fn symbol_visible(&self, key: &SymbolKey, context: &Context) -> bool {
        self.graph.declarations.get(key).is_some_and(|declaration| {
            declaration.visible_from(key.namespace == context.namespace, &context.module)
        })
    }

    fn hidden_boundary(&self, key: &SymbolKey, context: &Context) -> Option<SymbolKey> {
        (1..key.path.len()).find_map(|length| {
            let path = key.path.get(..length).unwrap_or_default().to_vec();
            let boundary = SymbolKey::new(key.namespace.clone(), path);
            self.graph
                .modules
                .get(&boundary)
                .and_then(|_| (!self.symbol_visible(&boundary, context)).then_some(boundary))
        })
    }
}

fn extend_key(base: &SymbolKey, tail: &[String]) -> SymbolKey {
    let mut path = base.path.clone();
    path.extend_from_slice(tail);
    SymbolKey::new(base.namespace.clone(), path)
}
