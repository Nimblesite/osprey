//! Canonical names and declaration metadata used while assembling a project.

use osprey_ast::{
    Expr, ModuleKind, Position, SignatureAscription, SignatureItem, Stmt, Visibility,
};
use std::collections::{BTreeMap, BTreeSet};

/// Stable logical identity of a declaration.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SymbolKey {
    pub namespace: String,
    pub path: Vec<String>,
}

impl SymbolKey {
    pub(crate) fn new(namespace: impl Into<String>, path: Vec<String>) -> Self {
        Self {
            namespace: namespace.into(),
            path,
        }
    }

    pub(crate) fn child(&self, name: impl Into<String>) -> Self {
        let mut path = self.path.clone();
        path.push(name.into());
        Self::new(self.namespace.clone(), path)
    }

    pub(crate) fn parent_path(&self) -> &[String] {
        self.path
            .get(..self.path.len().saturating_sub(1))
            .unwrap_or_default()
    }

    pub(crate) fn source_name(&self) -> String {
        let decoded = osprey_ast::symbol::demangle(&self.namespace);
        let namespace = decoded.as_deref().unwrap_or(self.namespace.as_str());
        std::iter::once(namespace)
            .chain(self.path.iter().map(String::as_str))
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>()
            .join("::")
    }

    pub(crate) fn mangled(&self) -> String {
        osprey_ast::symbol::mangle(
            std::iter::once(self.namespace.as_str()).chain(self.path.iter().map(String::as_str)),
        )
    }
}

/// Declaration category needed for import/signature validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclKind {
    Function,
    Extern,
    Value,
    Type,
    Constructor,
    Effect,
    Module,
}

/// One declaration registered in the namespace graph.
#[derive(Debug, Clone)]
pub(crate) struct DeclInfo {
    pub source: usize,
    pub kind: DeclKind,
    pub visibility: Visibility,
    pub owner: Vec<String>,
    pub state_owner: bool,
    pub opaque: bool,
}

impl DeclInfo {
    pub(crate) fn visible_from(&self, same_namespace: bool, module: &[String]) -> bool {
        self.visibility == Visibility::Exported
            || (same_namespace && module.starts_with(&self.owner))
    }
}

/// Metadata for one closed module boundary.
#[derive(Debug, Clone)]
pub(crate) struct ModuleInfo {
    pub kind: ModuleKind,
    pub signature: Option<SignatureAscription>,
    pub exports: BTreeSet<String>,
    pub explicit_exports: BTreeSet<String>,
    pub state_cells: BTreeSet<String>,
    pub effects: BTreeSet<String>,
    pub source: usize,
    pub position: Option<Position>,
}

/// One immutable declaration eligible for compile-time inlining.
#[derive(Debug, Clone)]
pub(crate) struct ConstantInfo {
    pub value: Expr,
    pub source: usize,
    pub contribution: usize,
    pub module: Vec<String>,
    pub position: Option<Position>,
}

/// Collected declarations and explicit signatures for a project.
#[derive(Debug, Default)]
pub(crate) struct ProjectGraph {
    pub declarations: BTreeMap<SymbolKey, DeclInfo>,
    pub modules: BTreeMap<SymbolKey, ModuleInfo>,
    pub signatures: BTreeMap<SymbolKey, Vec<SignatureItem>>,
    pub constants: BTreeMap<SymbolKey, ConstantInfo>,
    pub annotations: BTreeMap<SymbolKey, SignatureItem>,
    pub namespaces: BTreeMap<String, BTreeSet<usize>>,
    pub implementations: BTreeMap<SymbolKey, Stmt>,
    /// The entry source and its host, whose file scopes may hold handler-owned cells
    /// ([MODULES-FILE-SCOPE-BINDING], [MODULES-HOST-SOURCE]).
    pub cell_sources: [Option<usize>; 2],
}

impl ProjectGraph {
    /// An empty graph of a project whose `cell_sources` may hold cells.
    pub(crate) fn holding(cell_sources: [Option<usize>; 2]) -> Self {
        Self {
            cell_sources,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangling_is_path_sensitive_and_identifier_safe() {
        // Implements [MODULES-ABI].
        let one = SymbolKey::new("billing/api", vec!["Tax".into(), "add".into()]);
        let two = SymbolKey::new("billing", vec!["api".into(), "Tax".into(), "add".into()]);
        assert_ne!(one.mangled(), two.mangled());
        assert!(one
            .mangled()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_'));
        assert_eq!(one.source_name(), "billing/api::Tax::add");
    }
}
