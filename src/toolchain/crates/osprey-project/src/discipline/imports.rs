//! The imported signatures of a checker request ([TYPES-DISCIPLINE-PROTOCOL]):
//! sources are visited in dependency order, each `hm` module an importer
//! needs has its export signature inferred by the ordinary checker and
//! rendered in ML signature syntax, each checked module contributes the
//! signature its checker wrote, and a request lists what its source imports.

use super::protocol::Import;
use super::HM;
use crate::{ProjectConfig, ProjectError, SourceFile};
use osprey_ast::{NamespaceName, Stmt};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The ML export signature of every module of `source`, for `osprey
/// <file> --signature`: what a checker of an importing module would receive
/// for it under `hm`, rendered by the same code.
///
/// # Errors
/// Assembly or inference of the file failed; the diagnostic names it.
pub fn export_signature(
    config: &ProjectConfig,
    source: &SourceFile,
) -> Result<String, ProjectError> {
    inferred(config, source, &[])
}

/// The ML export signature of every module of `source`, assembled with the
/// files `visited` before it so its imports resolve.
///
/// # Errors
/// Assembly or inference of the file failed; the diagnostic names it.
pub(super) fn inferred(
    config: &ProjectConfig,
    source: &SourceFile,
    visited: &[SourceFile],
) -> Result<String, ProjectError> {
    let mut exports = Exports::default();
    exports.record_hm(config, source, visited)?;
    Ok(exports
        .order
        .iter()
        .filter_map(|key| exports.signatures.get(key))
        .map(|import| import.signature.as_str())
        .collect::<Vec<_>>()
        .join(""))
}

/// Dependency order of `sources`: a file comes after every file it imports
/// a module or another namespace from, and after every `hm` sibling in its
/// own namespace whose declarations it mentions; files in an import cycle keep
/// their given order, which assembly reports as it does today.
#[must_use]
pub(super) fn order(config: &ProjectConfig, sources: &[SourceFile]) -> Vec<usize> {
    let index = super::mentions::DepsIndex::of(config, sources, owners(sources));
    let mut pending: Vec<usize> = (0..sources.len()).collect();
    let mut placed = Vec::with_capacity(sources.len());
    let mut done = BTreeSet::new();
    while let Some(first) = pending.first().copied() {
        let ready = next_ready(config, sources, &index, &pending, &done).unwrap_or(first);
        pending.retain(|i| *i != ready);
        let _ = done.insert(ready);
        placed.push(ready);
    }
    placed
}

fn next_ready(
    config: &ProjectConfig,
    sources: &[SourceFile],
    index: &super::mentions::DepsIndex,
    pending: &[usize],
    done: &BTreeSet<usize>,
) -> Option<usize> {
    pending.iter().copied().find(|&i| {
        sources.get(i).is_some_and(|src| {
            index
                .order_deps(config, sources, i, &import_keys(src))
                .iter()
                .all(|file| done.contains(file))
        })
    })
}

/// Which files declare each `ns` and each `ns::Module` key.
fn owners(sources: &[SourceFile]) -> HashMap<String, Vec<usize>> {
    let mut owners: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, source) in sources.iter().enumerate() {
        for key in declared_keys(source) {
            owners.entry(key).or_default().push(index);
        }
    }
    owners
}

/// `ns` for every namespace of the file and `ns::Module` for every module.
pub(super) fn declared_keys(source: &SourceFile) -> Vec<String> {
    let mut keys = Vec::new();
    for statement in &source.program.statements {
        if let Stmt::Namespace { name, body, .. } = statement {
            keys.push(name.label().to_string());
            keys.extend(module_keys(name, body));
        }
    }
    keys
}

fn module_keys(namespace: &NamespaceName, body: &[Stmt]) -> Vec<String> {
    body.iter()
        .filter_map(|statement| match statement {
            Stmt::Module { path, .. } => Some(format!("{}::{path}", namespace.label())),
            _ => None,
        })
        .collect()
}

/// The `ns` or `ns::Module` keys a file imports, in source order.
pub(super) fn import_keys(source: &SourceFile) -> Vec<String> {
    let mut keys = Vec::new();
    for statement in &source.program.statements {
        match statement {
            Stmt::Import(import) => keys.push(import_key(import)),
            Stmt::Namespace { body, .. } => {
                keys.extend(body.iter().filter_map(|inner| match inner {
                    Stmt::Import(import) => Some(import_key(import)),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    keys
}

fn import_key(import: &osprey_ast::ImportDecl) -> String {
    let namespace = import.target.namespace.label();
    if import.target.path.is_empty() {
        namespace.to_string()
    } else {
        format!("{namespace}::{}", import.target.path)
    }
}

/// The files some disciplined source imports or references as a same-namespace
/// sibling: the `hm` files whose export signature a checker will receive, and
/// nothing else is inferred.
#[must_use]
pub(super) fn needed(config: &ProjectConfig, sources: &[SourceFile]) -> BTreeSet<usize> {
    let index = super::mentions::DepsIndex::of(config, sources, owners(sources));
    sources
        .iter()
        .enumerate()
        .filter(|(_, src)| super::select(config, &src.source) != HM)
        .flat_map(|(i, src)| index.order_deps(config, sources, i, &import_keys(src)))
        .filter(|&i| {
            sources
                .get(i)
                .is_some_and(|f| !exported_functions(f).is_empty())
        })
        .collect()
}

/// The export signatures gathered so far, keyed `ns::Module`, in the order
/// their files were checked, which is dependency order.
#[derive(Debug, Default)]
pub(super) struct Exports {
    signatures: BTreeMap<String, Import>,
    order: Vec<String>,
}

impl Exports {
    /// The signatures `source` imports or mentions from its own namespace, in
    /// dependency order: every module of an imported namespace, the one module
    /// of a module import, or an already-checked sibling module it mentions.
    #[must_use]
    pub(super) fn for_source(&self, config: &ProjectConfig, source: &SourceFile) -> Vec<Import> {
        let wanted = import_keys(source);
        let own = declared_keys(source);
        let namespaces = super::mentions::namespaces(config, source);
        let mentioned = super::mentions::names(&source.program);
        self.order
            .iter()
            .filter(|key| {
                !own.contains(key)
                    && (super::mentions::matches_wanted(key, &wanted)
                        || super::mentions::matches_sibling(key, &namespaces, &mentioned))
            })
            .filter_map(|key| self.signatures.get(key).cloned())
            .collect()
    }

    /// Every module `source` can name: what it imports, and each module
    /// another file declares in a namespace `source` declares, which it may
    /// call without an import ([TYPES-DISCIPLINE-FACTS]).
    #[must_use]
    pub(super) fn visible(&self, source: &SourceFile) -> Vec<Import> {
        let wanted = import_keys(source);
        let own = declared_keys(source);
        self.order
            .iter()
            .filter(|key| {
                wanted
                    .iter()
                    .chain(&own)
                    .any(|want| *key == want || key.starts_with(&format!("{want}::")))
                    && !own.contains(key)
            })
            .filter_map(|key| self.signatures.get(key).cloned())
            .collect()
    }

    /// Record the signature blocks a checker wrote for `source`.
    pub(super) fn record_checked(
        &mut self,
        source: &SourceFile,
        discipline: &str,
        text: &str,
        facts: &BTreeMap<String, String>,
    ) {
        let namespace = first_namespace(source);
        let tags = source
            .discipline
            .as_ref()
            .map(|checked| &checked.effect_disciplines);
        for (module, block) in super::facts::blocks(text) {
            let key = format!("{namespace}::{module}");
            self.insert(key.clone(), discipline, block, Vec::new());
            let guarded = tags
                .into_iter()
                .flatten()
                .filter(|(effect, _)| within(effect, &module));
            let guarded = guarded
                .map(|(effect, name)| (effect.clone(), name.clone()))
                .collect();
            if let Some(import) = self.signatures.get_mut(&key) {
                import.effect_disciplines = guarded;
                import.facts = facts.get(&module).cloned().unwrap_or_default();
            }
        }
    }

    /// Infer and record the export signature of every module of the `hm`
    /// file `source`, assembling it with the files already visited.
    ///
    /// # Errors
    /// Assembly or inference of the file failed; the diagnostic names it.
    pub(super) fn record_hm(
        &mut self,
        config: &ProjectConfig,
        source: &SourceFile,
        visited: &[SourceFile],
    ) -> Result<(), ProjectError> {
        let exported = exported_functions(source);
        if exported.is_empty() {
            return Ok(());
        }
        let assembled = assemble_for(config, source, visited)?;
        let types = well_typed(source, &assembled)?;
        for (namespace, module, exports) in exported {
            self.record_hm_module(
                source,
                (&assembled, &types),
                (&namespace, &module),
                &exports,
            );
        }
        Ok(())
    }

    fn record_hm_module(
        &mut self,
        source: &SourceFile,
        checked: (&crate::AssembledProject, &osprey_types::ProgramTypes),
        target: (&str, &str),
        exports: &[String],
    ) {
        let (namespace, module) = target;
        let (body, left_out) = render_module(checked.0, checked.1, namespace, module, exports);
        let effects = super::signature_effects::items(source, module);
        let mut omitted = omitted_of(source, module);
        omitted.extend(left_out);
        let sig = format!("signature {module}\n{effects}{body}");
        self.insert(format!("{namespace}::{module}"), HM, sig, omitted);
    }

    fn insert(&mut self, key: String, discipline: &str, signature: String, omitted: Vec<String>) {
        if !self.signatures.contains_key(&key) {
            self.order.push(key.clone());
        }
        drop(self.signatures.insert(
            key.clone(),
            Import {
                name: key,
                discipline: discipline.to_string(),
                signature,
                omitted,
                effect_disciplines: BTreeMap::new(),
                facts: String::new(),
            },
        ));
    }
}

/// Whether the effect path `effect` (`Module::Effect`) is declared in `module`.
fn within(effect: &str, module: &str) -> bool {
    effect
        .strip_prefix(module)
        .is_some_and(|rest| rest.starts_with("::"))
}

/// The inferred types of a module that type-checks; the first type error
/// of one that does not, so no checker ever receives the signature of an
/// ill-typed import (`infer_program` alone answers through errors).
fn well_typed(
    source: &SourceFile,
    assembled: &crate::AssembledProject,
) -> Result<osprey_types::ProgramTypes, ProjectError> {
    match osprey_types::check_program(&assembled.program).first() {
        None => Ok(osprey_types::infer_program(&assembled.program)),
        Some(error) => Err(ProjectError {
            message: format!(
                "{}: the export signature of `{}` could not be inferred for an importing checker: {}",
                super::ERROR_PREFIX,
                source.path.display(),
                error.message
            ),
            path: Some(source.path.clone()),
            line: None,
            column: None,
        }),
    }
}

/// Assemble `source` as the entry together with `visited`, which holds every
/// file ordered before it and so everything it can import or mention in its
/// own namespace.
fn assemble_for(
    config: &ProjectConfig,
    source: &SourceFile,
    visited: &[SourceFile],
) -> Result<crate::AssembledProject, ProjectError> {
    let mut config = config.clone();
    config.entry = Some(source.path.clone());
    let mut subset = reachable(&config, source, visited);
    subset.push(source.clone());
    crate::assemble::assemble(&config, &subset).map_err(|errors| ProjectError {
        message: format!(
            "{}: the export signature of `{}` could not be inferred for an importing checker: {}",
            super::ERROR_PREFIX,
            source.path.display(),
            errors.first().map_or_default(|error| error.message.clone())
        ),
        path: Some(source.path.clone()),
        line: None,
        column: None,
    })
}

fn render_module(
    assembled: &crate::AssembledProject,
    types: &osprey_types::ProgramTypes,
    namespace: &str,
    module: &str,
    exports: &[String],
) -> (String, Vec<String>) {
    let (items, left_out): (Vec<_>, Vec<_>) = exports
        .iter()
        .filter_map(|name| super::render::item(assembled, types, namespace, module, name))
        .partition(Result::is_ok);
    (
        items.into_iter().flatten().collect(),
        left_out.into_iter().filter_map(Result::err).collect(),
    )
}

/// The files of `visited` that `source` imports or references in its own
/// namespace, directly or through one another: an unrelated file cannot break
/// its signature.
fn reachable(
    config: &ProjectConfig,
    source: &SourceFile,
    visited: &[SourceFile],
) -> Vec<SourceFile> {
    let index = super::mentions::DepsIndex::of(config, visited, owners(visited));
    let (mut pending, mut kept) = (vec![source], BTreeSet::new());
    while let Some(file) = pending.pop() {
        for i in index.direct_deps(config, file, &import_keys(file)) {
            if visited.get(i).is_some_and(|f| f.path != source.path) && kept.insert(i) {
                pending.extend(visited.get(i));
            }
        }
    }
    kept.into_iter()
        .filter_map(|i| visited.get(i).cloned())
        .collect()
}

/// `(namespace, module, exported function names)` for every module of the file.
fn exported_functions(source: &SourceFile) -> Vec<(String, String, Vec<String>)> {
    let mut out = Vec::new();
    for statement in &source.program.statements {
        if let Stmt::Namespace { name, body, .. } = statement {
            for inner in body {
                if let Stmt::Module { path, body, .. } = inner {
                    out.push((name.label().to_string(), path.to_string(), exports_of(body)));
                }
            }
        }
    }
    out
}

/// `kind name` for every exported item of module `module` in `source` that
/// the rendered signature leaves out.
fn omitted_of(source: &SourceFile, module: &str) -> Vec<String> {
    exported_items(source, module)
        .filter(|declaration| !super::signature_effects::renders(declaration))
        .filter_map(omitted_item)
        .collect()
}

/// The exported declarations of module `module` in `source`.
pub(super) fn exported_items<'a>(
    source: &'a SourceFile,
    module: &'a str,
) -> impl Iterator<Item = &'a Stmt> {
    let bodies = source
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Namespace { body, .. } => Some(body),
            _ => None,
        });
    let modules = bodies.flatten().filter_map(move |inner| match inner {
        Stmt::Module { path, body, .. } if path.to_string() == module => Some(body),
        _ => None,
    });
    modules
        .flatten()
        .filter(|item| item.visibility == osprey_ast::Visibility::Exported)
        .map(|item| item.declaration.as_ref())
}

fn omitted_item(declaration: &Stmt) -> Option<String> {
    match declaration {
        Stmt::Function { .. } => None,
        Stmt::Type { name, .. } => Some(format!("type {name}")),
        Stmt::Let { name, .. } => Some(format!("value {name}")),
        Stmt::Effect { name, .. } => Some(format!("effect {name}")),
        other => Some(format!("item {}", std::any::type_name_of_val(other))),
    }
}

fn exports_of(body: &[osprey_ast::ModuleItem]) -> Vec<String> {
    body.iter()
        .filter(|item| item.visibility == osprey_ast::Visibility::Exported)
        .filter_map(|item| match item.declaration.as_ref() {
            Stmt::Function { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn first_namespace(source: &SourceFile) -> String {
    source
        .program
        .statements
        .iter()
        .find_map(|statement| match statement {
            Stmt::Namespace { name, .. } => Some(name.label().to_string()),
            _ => None,
        })
        .unwrap_or_default()
}
