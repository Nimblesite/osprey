//! Non-fatal project advice and the resolved state ownership inventory.
//! Implements [MODULES-STYLE] and [MODULES-STATE-INVENTORY].

use crate::contribution::Contribution;
use crate::model::ProjectGraph;
use crate::{ProjectConfig, SourceMetadata};
use osprey_ast::{ModuleKind, Position};
use std::collections::{BTreeMap, BTreeSet};

/// The deepest module nesting before `module-deep-hierarchy` advises flattening.
const MAX_MODULE_DEPTH: usize = 3;

/// A compiler warning in the assembled program's source-position space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectWarning {
    /// Stable rule shared by the CLI and language server.
    pub rule: &'static str,
    /// Source-level explanation; never changes program acceptance.
    pub message: String,
    /// Declaration that owns this warning, before local-file mapping.
    pub position: Position,
}

/// One resolved state owner, including owners behind private module boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateBoundary {
    /// Fully qualified source name of the owner.
    pub name: String,
    /// Declaration position in the assembled program.
    pub position: Position,
    /// Number of private cells, without revealing names or initializers.
    pub private_cells: usize,
    /// Publicly exported effects owned by this module.
    pub effects: Vec<String>,
}

impl StateBoundary {
    /// Identical ownership explanation for diagnostics and generated docs.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "`{}` is a state module. {} {}",
            self.name,
            self.holds(),
            self.reach()
        )
    }

    fn holds(&self) -> String {
        match self.private_cells {
            0 => "It holds no values of its own.".to_string(),
            n => format!(
                "It holds {n} {} that only its own code can read or change, and every place that installs it gets a fresh copy.",
                if n == 1 { "value" } else { "values" }
            ),
        }
    }

    fn reach(&self) -> String {
        match self.effects.as_slice() {
            [] => "It exports no effects, so no other code can use it.".to_string(),
            [one] => format!("Other code can use it only through the effect `{one}`."),
            many => format!(
                "Other code can use it only through the effects `{}`.",
                many.join("`, `")
            ),
        }
    }
}

pub(crate) fn boundaries(graph: &ProjectGraph, sources: &[SourceMetadata]) -> Vec<StateBoundary> {
    graph
        .modules
        .iter()
        .filter(|(_, module)| module.kind == ModuleKind::State)
        .map(|(key, module)| StateBoundary {
            name: key.source_name(),
            position: position(module.position, module.source, sources),
            private_cells: module.state_cells.len(),
            effects: module
                .effects
                .intersection(&module.exports)
                .map(|name| key.child(name).source_name())
                .collect(),
        })
        .collect()
}

fn namespace_warnings(
    config: &ProjectConfig,
    contributions: &[Contribution],
    sources: &[SourceMetadata],
) -> Vec<ProjectWarning> {
    let folders = namespace_folders(config, contributions, sources);
    let mut seen = BTreeSet::new();
    contributions
        .iter()
        .filter(|item| item.namespace.label() != osprey_syntax::DART_BUNDLED_NAMESPACE)
        .filter(|item| seen.insert((item.source, item.namespace.label())))
        .flat_map(|item| {
            namespace_advice(
                item,
                folders.get(item.namespace.label()).map_or(0, BTreeSet::len),
                sources,
            )
        })
        .collect()
}

pub(crate) fn warnings(
    config: &ProjectConfig,
    contributions: &[Contribution],
    graph: &ProjectGraph,
    sources: &[SourceMetadata],
    boundaries: &[StateBoundary],
    used_imports: &BTreeSet<(usize, String)>,
    referenced: &BTreeSet<(usize, crate::model::SymbolKey)>,
) -> Vec<ProjectWarning> {
    let mut warnings = namespace_warnings(config, contributions, sources);
    warnings.extend(crate::unused_imports::warnings(
        contributions,
        used_imports,
        referenced,
        sources,
    ));
    warnings.extend(
        graph
            .modules
            .iter()
            .filter(|(key, _)| key.path.len() > MAX_MODULE_DEPTH)
            .map(|(key, module)| ProjectWarning {
                rule: osprey_types::MODULE_DEEP_HIERARCHY,
                message: format!(
                    "The module `{}` is nested {} levels deep. Move it up so modules nest at most {MAX_MODULE_DEPTH} levels deep.",
                    key.source_name(),
                    key.path.len()
                ),
                position: position(module.position, module.source, sources),
            }),
    );
    warnings.extend(boundaries.iter().map(|owner| ProjectWarning {
        rule: osprey_types::STATE_BOUNDARY,
        message: owner.summary(),
        position: owner.position,
    }));
    warnings.sort_by_key(|warning| (warning.position.line, warning.position.column, warning.rule));
    warnings
}

fn namespace_folders<'a>(
    config: &ProjectConfig,
    contributions: &'a [Contribution],
    sources: &[SourceMetadata],
) -> BTreeMap<&'a str, BTreeSet<std::path::PathBuf>> {
    let mut folders: BTreeMap<&str, BTreeSet<std::path::PathBuf>> = BTreeMap::new();
    for contribution in contributions {
        if contribution.namespace.label() == osprey_syntax::DART_BUNDLED_NAMESPACE {
            continue;
        }
        if let Some(parent) = sources
            .get(contribution.source)
            .and_then(|source| crate::math::folder(&source.path))
            // Another package's folders, beside it or installed in it, are its own layout.
            .filter(|parent| {
                crate::source::within(&config.directory, parent)
                    && !crate::source::within(
                        &config.directory.join(crate::discipline::INSTALL_ROOT),
                        parent,
                    )
            })
        {
            let _ = folders
                .entry(contribution.namespace.label())
                .or_default()
                .insert(parent);
        }
    }
    // `src` and `/project/src` can name one folder.
    for spellings in folders.values_mut().filter(|spelled| spelled.len() > 1) {
        *spellings = spellings
            .iter()
            .map(|folder| crate::paths::canonical_or_given(folder))
            .collect();
    }
    folders
}

fn namespace_advice(
    item: &Contribution,
    folders: usize,
    sources: &[SourceMetadata],
) -> Vec<ProjectWarning> {
    let raw = item.namespace.label();
    let decoded = osprey_ast::symbol::demangle(raw);
    let name = decoded.as_deref().unwrap_or(raw);
    let at = position(item.position, item.source, sources);
    let mut warnings = Vec::new();
    if folders > 1 {
        warnings.push(ProjectWarning { rule: osprey_types::NAMESPACE_FOLDER_DRIFT, position: at,
            message: format!("The namespace `{name}` is spread across {folders} folders, but folders do not change which namespace code is in. Keep its files in one folder.") });
    }
    if reverse_domain(name) {
        warnings.push(ProjectWarning { rule: osprey_types::NAMESPACE_REVERSE_DOMAIN, position: at,
            message: format!("The namespace `{name}` uses a reverse-domain name, which is meant for published libraries. Give application code a short name.") });
    }
    warnings
}

fn reverse_domain(name: &str) -> bool {
    let parts: Vec<_> = name.split('.').collect();
    matches!(
        parts.as_slice(),
        ["com" | "org" | "net" | "io" | "dev" | "edu", _, _, ..]
    ) && parts.iter().all(|part| !part.is_empty())
}

pub(crate) fn position(
    at: Option<Position>,
    source: usize,
    sources: &[SourceMetadata],
) -> Position {
    match at {
        Some(at) => at,
        None => Position {
            line: sources
                .get(source)
                .map_or(1, |source| source.global_line_start),
            column: 0,
        },
    }
}
