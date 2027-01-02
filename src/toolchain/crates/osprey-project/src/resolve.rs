//! Project flattening and logical-name resolution.
//! Implements [MODULES-ABI], [MODULES-ENTRYPOINT], and [MODULES-INIT].

use crate::collect::impl_diagnostics;
use crate::collect_support::Diagnostics;
use crate::contribution::Contribution;
use crate::imports::ImportScope;
use crate::model::{DeclKind, ProjectGraph, SymbolKey};
use crate::purity::{constructors, generic_constructors, is_pure_with};
use crate::{state, ProjectError, SourceMetadata};
use osprey_ast::{Expr, ModuleItem, ModuleKind, Program, Stmt, TypeExpr};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Resolution {
    pub source_dependencies: Vec<crate::SourceDependency>,
    pub method_candidates: Vec<crate::SourceDependency>,
    pub program: Program,
    pub entry_prologue: Vec<Stmt>,
    pub documentation_bindings: Vec<Stmt>,
    pub source_names: BTreeMap<String, String>,
    pub errors: Vec<ProjectError>,
    /// Whether the program declares an opaque alias, and so needs a second,
    /// transparent assembly for the backend.
    pub opaque_aliases: bool,
    /// The import bindings resolution used, per contribution ([MODULES-IMPORT-UNUSED]).
    pub used_imports: BTreeSet<(usize, String)>,
    /// Each `(contribution, declaration)` a name of that contribution resolved
    /// to, however it was spelled ([MODULES-IMPORT-UNUSED]).
    pub referenced: BTreeSet<(usize, SymbolKey)>,
}

#[derive(Debug, Clone)]
pub(crate) struct Context {
    pub contribution: usize,
    pub source: usize,
    pub namespace: String,
    pub module: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AliasInfo {
    pub type_params: Vec<String>,
    pub value: TypeExpr,
    pub opaque: bool,
    pub owner: Vec<String>,
    pub source: usize,
    pub contribution: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Locals {
    pub values: BTreeSet<String>,
    pub types: BTreeSet<String>,
}

pub(crate) struct Resolver<'a> {
    pub source_dependencies: BTreeSet<crate::SourceDependency>,
    pub method_candidates: BTreeSet<crate::SourceDependency>,
    pub graph: &'a ProjectGraph,
    pub scopes: &'a [ImportScope],
    pub sources: &'a [SourceMetadata],
    pub entry_source: usize,
    pub errors: Vec<ProjectError>,
    pub source_names: BTreeMap<String, String>,
    pub aliases: BTreeMap<SymbolKey, AliasInfo>,
    pub alias_active: BTreeSet<SymbolKey>,
    /// Assemble the backend's view: an opaque alias expands like any other
    /// instead of staying a nominal type the checker guards.
    pub transparent: bool,
    pub constant_cache: BTreeMap<SymbolKey, Expr>,
    pub hoisted_constants: BTreeMap<SymbolKey, Stmt>,
    pub hoisted_order: Vec<SymbolKey>,
    /// Link names that stand for constants: the hoisted globals and every
    /// union constructor ([MODULES-INIT]).
    pub constant_names: BTreeSet<String>,
    pub generic_ctors: BTreeSet<String>,
    pub constant_active: BTreeSet<SymbolKey>,
    pub invalid_constants: BTreeSet<SymbolKey>,
    /// The argument that keeps a rejected initializer from being constant.
    pub impure_arguments: BTreeMap<SymbolKey, String>,
    pub runtime_constants: BTreeSet<SymbolKey>,
    pub entry_runtime_names: BTreeSet<String>,
    pub(crate) program: Vec<Stmt>,
    entry_prologue: Vec<Stmt>,
    entry_locals: Locals,
    entry_main_count: usize,
    extern_names: BTreeMap<String, SymbolKey>,
    /// Each `(contribution, binding)` an import introduced that some name
    /// resolved through ([MODULES-IMPORT-UNUSED]).
    pub used_imports: BTreeSet<(usize, String)>,
    /// Each `(contribution, declaration)` a name of that contribution resolved
    /// to, however it was spelled ([MODULES-IMPORT-UNUSED]).
    pub referenced: BTreeSet<(usize, SymbolKey)>,
}

pub(crate) fn flatten(
    contributions: &[Contribution],
    scopes: &[ImportScope],
    graph: &ProjectGraph,
    entry_source: usize,
    sources: &[SourceMetadata],
    transparent: bool,
) -> Resolution {
    let aliases = crate::type_rewrite::collect_aliases(contributions, graph);
    let generic_ctors = generic_constructors(graph);
    let mut resolver = Resolver {
        source_dependencies: BTreeSet::new(),
        method_candidates: BTreeSet::new(),
        graph,
        scopes,
        sources,
        entry_source,
        errors: Vec::new(),
        source_names: BTreeMap::new(),
        aliases,
        alias_active: BTreeSet::new(),
        transparent,
        constant_cache: BTreeMap::new(),
        hoisted_constants: BTreeMap::new(),
        hoisted_order: Vec::new(),
        constant_names: constructors(graph),
        generic_ctors,
        constant_active: BTreeSet::new(),
        invalid_constants: BTreeSet::new(),
        impure_arguments: BTreeMap::new(),
        runtime_constants: BTreeSet::new(),
        entry_runtime_names: BTreeSet::new(),
        program: Vec::new(),
        entry_prologue: Vec::new(),
        entry_locals: Locals::default(),
        entry_main_count: 0,
        extern_names: BTreeMap::new(),
        used_imports: BTreeSet::new(),
        referenced: BTreeSet::new(),
    };
    resolver.classify_constants();
    for (index, contribution) in contributions.iter().enumerate() {
        let context = Context {
            contribution: index,
            source: contribution.source,
            namespace: contribution.namespace.label().to_string(),
            module: Vec::new(),
        };
        resolver.record_imports(&context);
        for statement in &contribution.statements {
            resolver.flatten_statement(statement, &context, false);
        }
    }
    resolver.finish()
}

impl_diagnostics!(Resolver);

impl Resolver<'_> {
    fn finish(mut self) -> Resolution {
        let documentation_bindings = self.documentation_bindings();
        // The entry's cells have module storage: they come before every declaration, so any
        // function of the entry that reads one sees it declared above it, with or without a
        // `main` ([MODULES-FILE-SCOPE-BINDING]). The rest of the prologue runs as before.
        let (cells, statements): (Vec<Stmt>, Vec<Stmt>) = self
            .entry_prologue
            .iter()
            .cloned()
            .partition(|statement| matches!(statement, Stmt::Let { mutable: true, .. }));
        let declarations = std::mem::take(&mut self.program);
        let hoisted: Vec<Stmt> = self
            .hoisted_order
            .iter()
            .filter_map(|key| self.hoisted_constants.get(key).cloned())
            .collect();
        self.program = hoisted;
        self.program.extend(cells);
        self.program.extend(declarations);
        if self.entry_main_count == 0 {
            self.program.extend(statements);
        } else if self.entry_main_count == 1 {
            for statement in &mut self.program {
                if let Stmt::Function { name, body, .. } = statement
                    && name == "main"
                {
                    crate::state_support::inject(body, &statements);
                    break;
                }
            }
        }
        let mut program = Program {
            statements: self.program,
            // An assembled project is many files merged into one program;
            // no single file's `//!` documents the whole of it.
            doc: None,
        };
        // A positional constructor applied in a file that never saw its
        // declaration kept the call form; declaration and use now share one
        // linked name, so the fold of [TYPE-UNION-POSITIONAL] applies.
        let arities = osprey_ast::positional::declared_arities(&program.statements);
        osprey_ast::positional::fold_constructions(&mut program, &arities);
        Resolution {
            source_dependencies: self.source_dependencies.into_iter().collect(),
            method_candidates: self.method_candidates.into_iter().collect(),
            program,
            entry_prologue: self.entry_prologue,
            documentation_bindings,
            source_names: self.source_names,
            errors: self.errors,
            opaque_aliases: self.aliases.values().any(|alias| alias.opaque),
            used_imports: self.used_imports,
            referenced: self.referenced,
        }
    }

    fn documentation_bindings(&mut self) -> Vec<Stmt> {
        let constants: Vec<_> = self
            .constant_cache
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        constants
            .into_iter()
            .filter_map(|(key, resolved)| {
                let mut binding = self.graph.implementations.get(&key)?.clone();
                if let Stmt::Let {
                    name, value, ty, ..
                } = &mut binding
                {
                    *name = self.link_name(&key, false);
                    *value = resolved;
                    *ty = None;
                    Some(binding)
                } else {
                    None
                }
            })
            .collect()
    }

    fn classify_constants(&mut self) {
        let keys = self.graph.constants.keys().cloned().collect::<Vec<_>>();
        for key in keys {
            if self.constant_value(&key).is_some() {
                continue;
            }
            let Some(info) = self.graph.constants.get(&key) else {
                continue;
            };
            if info.source == self.entry_source
                && info.module.is_empty()
                && !self.invalid_constants.contains(&key)
            {
                let _ = self.runtime_constants.insert(key.clone());
                if let Some(name) = key.path.last() {
                    let _ = self.entry_runtime_names.insert(name.clone());
                }
            } else if !self.invalid_constants.contains(&key) {
                let message = self.not_constant(&key);
                self.error(info.source, info.position, message);
                let _ = self.invalid_constants.insert(key);
            }
        }
    }

    fn flatten_statement(&mut self, statement: &Stmt, context: &Context, opaque: bool) {
        match statement {
            Stmt::Module {
                path, kind, body, ..
            } => self.flatten_module(path.segments.as_slice(), *kind, body, context),
            Stmt::Let { name, .. } => self.flatten_let(statement, name, context),
            Stmt::Function {
                name,
                parameters,
                body,
                position,
                ..
            } => {
                let entry_main = context.source == self.entry_source
                    && context.module.is_empty()
                    && name == "main";
                if name == "main"
                    && context.module.is_empty()
                    && context.source != self.entry_source
                {
                    self.error(
                        context.source,
                        *position,
                        "namespace-level `main` is only allowed in the selected entry source",
                    );
                }
                if entry_main {
                    self.entry_main_count = self.entry_main_count.saturating_add(1);
                    if self.entry_main_count > 1 {
                        self.error(
                            context.source,
                            *position,
                            "the entry source declares more than one namespace-level `main`",
                        );
                    }
                    if !is_allowed_entry_params(parameters, body, *position) {
                        self.error(
                            context.source,
                            *position,
                            "project entry function `main` cannot have parameters",
                        );
                    }
                }
                let mut rewritten = statement.clone();
                self.rewrite_declaration(&mut rewritten, context, opaque, entry_main);
                self.program.push(rewritten);
            }
            Stmt::Extern { name, position, .. } => {
                let key = symbol_key(context, name);
                if let Some(previous) = self.extern_names.get(name) {
                    if previous != &key {
                        self.error(
                            context.source,
                            *position,
                            format!("external symbol `{name}` is declared by multiple modules"),
                        );
                    }
                    return;
                }
                drop(self.extern_names.insert(name.clone(), key));
                let mut rewritten = statement.clone();
                self.rewrite_declaration(&mut rewritten, context, opaque, false);
                self.program.push(rewritten);
            }
            Stmt::Type { alias: Some(_), .. } if !opaque || self.transparent => {
                let mut declaration = statement.clone();
                self.rewrite_declaration(&mut declaration, context, false, false);
            }
            Stmt::Type { alias: Some(_), .. } => self.declare_opaque_alias(statement, context),
            Stmt::Type { .. } | Stmt::Effect { .. } => {
                let mut rewritten = statement.clone();
                self.rewrite_declaration(&mut rewritten, context, opaque, false);
                self.program.push(rewritten);
            }
            Stmt::Assignment { position, .. } | Stmt::Expr { position, .. } => {
                if context.source == self.entry_source && context.module.is_empty() {
                    let mut rewritten = statement.clone();
                    self.rewrite_entry_statement(&mut rewritten, context);
                    self.entry_prologue.push(rewritten);
                } else {
                    self.error(
                        context.source,
                        *position,
                        "executable top-level statements are only allowed in the entry source",
                    );
                }
            }
            Stmt::Import(_) | Stmt::Namespace { .. } | Stmt::Signature { .. } => {}
        }
    }

    fn flatten_module(
        &mut self,
        path: &[String],
        kind: ModuleKind,
        items: &[ModuleItem],
        context: &Context,
    ) {
        let mut module_path = context.module.clone();
        module_path.extend_from_slice(path);
        let key = SymbolKey::new(context.namespace.clone(), module_path.clone());
        let mut body = items.to_vec();
        if kind == ModuleKind::State {
            self.validate_state_initializers(&body, context, &module_path);
        }
        state::prepare(
            &key,
            &mut body,
            self.graph,
            self.scopes.get(context.contribution),
            self.sources,
            &mut self.errors,
        );
        let nested = Context {
            contribution: context.contribution,
            source: context.source,
            namespace: context.namespace.clone(),
            module: module_path,
        };
        for item in &body {
            let graph_opaque = match item.declaration.as_ref() {
                Stmt::Type { name, .. } => self
                    .graph
                    .declarations
                    .get(&symbol_key(&nested, name))
                    .is_some_and(|declaration| declaration.opaque),
                _ => false,
            };
            self.flatten_statement(&item.declaration, &nested, item.opaque || graph_opaque);
        }
    }

    fn validate_state_initializers(
        &mut self,
        body: &[ModuleItem],
        context: &Context,
        module: &[String],
    ) {
        let nested = Context {
            contribution: context.contribution,
            source: context.source,
            namespace: context.namespace.clone(),
            module: module.to_vec(),
        };
        for item in body {
            if let Stmt::Let {
                name,
                mutable: true,
                value,
                position,
                ..
            } = item.declaration.as_ref()
            {
                let mut value = value.clone();
                self.rewrite_expr(&mut value, &nested, &mut Locals::default());
                if !is_pure_with(&value, &self.constant_names) {
                    self.error(
                        context.source,
                        *position,
                        format!(
                            "state initializer `{name}` must be pure and cannot depend on another state cell"
                        ),
                    );
                }
            }
        }
    }

    fn flatten_let(&mut self, statement: &Stmt, name: &str, context: &Context) {
        let key = symbol_key(context, name);
        if self.constant_cache.contains_key(&key) || self.hoisted_constants.contains_key(&key) {
            return;
        }
        if self.runtime_constants.contains(&key) {
            let mut rewritten = statement.clone();
            self.rewrite_entry_statement(&mut rewritten, context);
            self.entry_prologue.push(rewritten);
            return;
        }
        if matches!(statement, Stmt::Let { mutable: true, .. })
            && self.holds_cells(context.source)
            && context.module.is_empty()
        {
            let mut rewritten = statement.clone();
            self.rewrite_cell(&mut rewritten, context);
            self.entry_prologue.push(rewritten);
        }
    }

    /// Whether the file scope of `source` may hold cells ([MODULES-FILE-SCOPE-BINDING]).
    pub(crate) fn holds_cells(&self, source: usize) -> bool {
        self.graph.cell_sources.contains(&Some(source))
    }

    /// The host's cells are no locals of the entry, whose statements may not assign them.
    fn rewrite_cell(&mut self, statement: &mut Stmt, context: &Context) {
        if context.source == self.entry_source {
            self.rewrite_entry_statement(statement, context);
        } else {
            self.rewrite_local_statement(statement, context, &mut Locals::default());
        }
    }

    fn rewrite_entry_statement(&mut self, statement: &mut Stmt, context: &Context) {
        let mut locals = std::mem::take(&mut self.entry_locals);
        self.rewrite_local_statement(statement, context, &mut locals);
        self.entry_locals = locals;
    }

    pub(crate) fn link_name(&mut self, key: &SymbolKey, entry_main: bool) -> String {
        let name = if entry_main {
            "main".to_string()
        } else if self
            .graph
            .declarations
            .get(key)
            .is_some_and(|declaration| declaration.kind == DeclKind::Extern)
        {
            key.path.last().cloned().unwrap_or_else(|| key.mangled())
        } else {
            key.mangled()
        };
        drop(self.source_names.insert(name.clone(), key.source_name()));
        name
    }
}

/// Project entry `main` accepts `()` or one `DaemonToken` ([ERR-MODEL-GAPS-DAEMON]).
fn is_allowed_entry_params(
    params: &[osprey_ast::Parameter],
    body: &Expr,
    pos: Option<osprey_ast::Position>,
) -> bool {
    let curried = matches!((pos, body), (Some(p), Expr::Lambda { position: Some(l), .. }) if l.line == p.line && l.column == p.column.saturating_add(1));
    !curried
        && (params.is_empty()
            || matches!(params, [p] if p.ty.as_ref().is_some_and(|t| t.name == "DaemonToken" && t.generic_params.is_empty() && !t.is_array && !t.is_function)))
}

pub(crate) fn symbol_key(context: &Context, name: &str) -> SymbolKey {
    let mut path = context.module.clone();
    path.push(name.to_string());
    SymbolKey::new(context.namespace.clone(), path)
}
