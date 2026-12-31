//! Namespace-level declarations and AST identifier mentions for ordering and
//! assembling same-namespace siblings ([MODULES-NAMESPACE-MERGE], #1017).

use crate::{ProjectConfig, SourceFile};
use osprey_ast::{
    walk_program, AstVisitor, EffectRef, Expr, Pattern, Program, SignatureItem, SignatureType,
    Stmt, TypeExpr,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Maps `(namespace, symbol_name)` to indices of sources declaring it at
/// namespace scope.
pub(super) type SymbolOwners = HashMap<(String, String), Vec<usize>>;

/// Precomputed owner tables for ordering and reachable-slice walks.
pub(super) struct DepsIndex {
    owners: HashMap<String, Vec<usize>>,
    symbols: SymbolOwners,
}

impl DepsIndex {
    pub(super) fn of(
        config: &ProjectConfig,
        sources: &[SourceFile],
        owners: HashMap<String, Vec<usize>>,
    ) -> Self {
        Self {
            owners,
            symbols: symbol_owners(config, sources),
        }
    }

    pub(super) fn order_deps(
        &self,
        config: &ProjectConfig,
        sources: &[SourceFile],
        own: usize,
        keys: &[String],
    ) -> BTreeSet<usize> {
        let Some(source) = sources.get(own) else {
            return BTreeSet::new();
        };
        let mut deps = imported_files(config, source, keys, &self.owners, own);
        let siblings = sibling_files(config, source, &self.symbols, own);
        deps.extend(siblings.into_iter().filter(|&i| is_hm(config, sources, i)));
        deps
    }

    pub(super) fn direct_deps(
        &self,
        config: &ProjectConfig,
        file: &SourceFile,
        keys: &[String],
    ) -> BTreeSet<usize> {
        let mut deps = imported_files(config, file, keys, &self.owners, usize::MAX);
        deps.extend(sibling_files(config, file, &self.symbols, usize::MAX));
        deps
    }
}

fn is_hm(config: &ProjectConfig, sources: &[SourceFile], index: usize) -> bool {
    sources
        .get(index)
        .is_some_and(|file| super::select(config, &file.source) == super::HM)
}

/// The namespaces declared by `source`, falling back to the project's default
/// namespace when top-level declarations appear outside any `namespace` block.
pub(super) fn namespaces(config: &ProjectConfig, source: &SourceFile) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut has_bare = false;
    for statement in &source.program.statements {
        match statement {
            Stmt::Namespace { name, .. } => {
                let _ = found.insert(name.label().to_string());
            }
            Stmt::Import(_) => {}
            _ => has_bare = true,
        }
    }
    if has_bare {
        let _ = found.insert(default_namespace(config).to_string());
    }
    found
}

/// Every `(namespace, symbol)` declared at namespace scope in `source`,
/// including variant constructors of namespace-level `type` declarations.
pub(super) fn declared(config: &ProjectConfig, source: &SourceFile) -> Vec<(String, String)> {
    let fallback = default_namespace(config);
    let mut out = Vec::new();
    for statement in &source.program.statements {
        match statement {
            Stmt::Namespace { name, body, .. } => collect_declared(name.label(), body, &mut out),
            other => collect_declared_one(fallback, other, &mut out),
        }
    }
    out
}

/// Every identifier and leading path segment mentioned in `program`'s AST.
pub(super) fn names(program: &Program) -> HashSet<String> {
    let mut collector = Collector::default();
    walk_program(program, &mut collector);
    collector.names
}

/// Which files declare each `(namespace, symbol)` at namespace scope.
pub(super) fn symbol_owners(config: &ProjectConfig, sources: &[SourceFile]) -> SymbolOwners {
    let mut map: SymbolOwners = HashMap::new();
    for (index, source) in sources.iter().enumerate() {
        for key in declared(config, source) {
            map.entry(key).or_default().push(index);
        }
    }
    map
}

/// Sibling files in a namespace `source` declares whose namespace-level
/// declarations `source` mentions ([MODULES-NAMESPACE-MERGE], #1017).
pub(super) fn sibling_files(
    config: &ProjectConfig,
    source: &SourceFile,
    symbols: &SymbolOwners,
    own: usize,
) -> BTreeSet<usize> {
    let ns_set = namespaces(config, source);
    let mentioned = names(&source.program);
    let mut deps = BTreeSet::new();
    for ns in &ns_set {
        for name in &mentioned {
            if let Some(files) = symbols.get(&(ns.clone(), name.clone())) {
                deps.extend(files.iter().copied().filter(|index| *index != own));
            }
        }
    }
    deps
}

/// Whether `source` mentions a namespace-level declaration owned by any
/// remaining not-yet-visited source in `slots`.
pub(super) fn has_unvisited_sibling(
    config: &ProjectConfig,
    source: &SourceFile,
    slots: &[Option<SourceFile>],
) -> bool {
    let ns_set = namespaces(config, source);
    let mentioned = names(&source.program);
    slots.iter().flatten().any(|other| {
        other.path != source.path
            && declared(config, other)
                .iter()
                .any(|(ns, sym)| ns_set.contains(ns) && mentioned.contains(sym))
    })
}

/// Whether an export key `ns::Module` belongs to one of `ns_set` and its
/// leading module segment is in `mentioned`.
pub(super) fn matches_sibling(
    key: &str,
    ns_set: &HashSet<String>,
    mentioned: &HashSet<String>,
) -> bool {
    let Some((ns, rest)) = key.split_once("::") else {
        return false;
    };
    let head = rest.split("::").next().unwrap_or(rest);
    ns_set.contains(ns) && mentioned.contains(head)
}

/// Whether `key` matches any requested `ns` or `ns::Module` import key.
pub(super) fn matches_wanted(key: &str, wanted: &[String]) -> bool {
    wanted
        .iter()
        .any(|want| key == want || key.starts_with(&format!("{want}::")))
}

/// Explicit non-self-namespace imports of `source`, mapped to owner indices.
pub(super) fn imported_files(
    config: &ProjectConfig,
    source: &SourceFile,
    keys: &[String],
    owners: &HashMap<String, Vec<usize>>,
    own: usize,
) -> BTreeSet<usize> {
    let own_ns = namespaces(config, source);
    keys.iter()
        .filter(|key| !own_ns.contains(key.as_str()))
        .flat_map(|key| owners.get(key).into_iter().flatten().copied())
        .filter(|index| *index != own)
        .collect()
}

fn default_namespace(config: &ProjectConfig) -> &str {
    config.default_namespace.as_deref().unwrap_or(&config.name)
}

fn collect_declared(namespace: &str, body: &[Stmt], out: &mut Vec<(String, String)>) {
    for statement in body {
        collect_declared_one(namespace, statement, out);
    }
}

fn collect_declared_one(ns: &str, statement: &Stmt, out: &mut Vec<(String, String)>) {
    match statement {
        Stmt::Module { path, .. } => {
            if let Some(first) = path.segments.first() {
                out.push((ns.to_string(), first.clone()));
            }
        }
        Stmt::Type { name, variants, .. } => {
            out.push((ns.to_string(), name.clone()));
            out.extend(variants.iter().map(|v| (ns.to_string(), v.name.clone())));
        }
        Stmt::Effect { name, .. }
        | Stmt::Function { name, .. }
        | Stmt::Let { name, .. }
        | Stmt::Extern { name, .. }
        | Stmt::Signature { name, .. } => out.push((ns.to_string(), name.clone())),
        _ => {}
    }
}

#[derive(Default)]
struct Collector {
    names: HashSet<String>,
}

impl Collector {
    fn add_head(&mut self, raw: &str) {
        if let Some(first) = raw.split("::").next().filter(|s| !s.is_empty()) {
            let _ = self.names.insert(first.to_string());
        }
    }

    fn add_text_types(&mut self, text: &str) {
        for token in text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != ':') {
            self.add_head(token);
        }
    }

    fn add_type(&mut self, ty: &TypeExpr) {
        self.add_head(&ty.name);
        self.add_types(&ty.generic_params);
        if let Some(elem) = &ty.array_element {
            self.add_type(elem);
        }
        self.add_types(&ty.parameter_types);
        if let Some(ret) = &ty.return_type {
            self.add_type(ret);
        }
    }

    fn add_types(&mut self, types: &[TypeExpr]) {
        for ty in types {
            self.add_type(ty);
        }
    }

    fn add_params(&mut self, parameters: &[osprey_ast::Parameter]) {
        for ty in parameters.iter().filter_map(|param| param.ty.as_ref()) {
            self.add_type(ty);
        }
    }

    fn add_effects(&mut self, effects: &[EffectRef]) {
        for effect in effects {
            self.add_head(&effect.name);
            self.add_types(&effect.type_args);
        }
    }

    fn add_pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Constructor {
                name, sub_patterns, ..
            } => {
                self.add_head(name);
                self.add_patterns(sub_patterns);
            }
            Pattern::TypeAnnotated { ty, .. } => self.add_type(ty),
            Pattern::Structural { fields, .. } => {
                for (_, sub) in fields {
                    self.add_pattern(sub);
                }
            }
            Pattern::List { elements, .. } | Pattern::Or(elements) => self.add_patterns(elements),
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Binding(_) => {}
        }
    }

    fn add_patterns(&mut self, patterns: &[Pattern]) {
        for pattern in patterns {
            self.add_pattern(pattern);
        }
    }

    fn add_signature_item(&mut self, item: &SignatureItem) {
        match item {
            SignatureItem::Value { ty, .. } => self.add_type(ty),
            SignatureItem::Type { definition, .. } => self.add_sig_type(definition),
            SignatureItem::Function {
                parameters,
                return_type,
                effects,
                ..
            } => {
                self.add_sig_fn(parameters, return_type, effects);
            }
            SignatureItem::Effect { operations, .. } => self.add_effect_ops(operations),
            SignatureItem::Module { signature, .. } => self.add_path(&signature.path),
        }
    }

    fn add_sig_type(&mut self, definition: &SignatureType) {
        if let SignatureType::Manifest(ty) = definition {
            self.add_type(ty);
        }
    }

    fn add_sig_fn(&mut self, params: &[TypeExpr], ret: &TypeExpr, effects: &[EffectRef]) {
        self.add_types(params);
        self.add_type(ret);
        self.add_effects(effects);
    }

    fn add_ctor(&mut self, name: &str, type_args: &[TypeExpr]) {
        self.add_head(name);
        self.add_types(type_args);
    }

    fn add_fn_stmt(
        &mut self,
        params: &[osprey_ast::Parameter],
        ret: Option<&TypeExpr>,
        effects: &[EffectRef],
    ) {
        self.add_params(params);
        self.add_opt_type(ret);
        self.add_effects(effects);
    }

    fn add_module_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Module {
                signature: Some(asc),
                ..
            } => self.add_path(&asc.path),
            Stmt::Signature { items, .. } => self.add_sig_items(items),
            Stmt::Effect { operations, .. } => self.add_effect_ops(operations),
            other => self.add_type_or_extern(other),
        }
    }

    fn add_sig_items(&mut self, items: &[SignatureItem]) {
        for item in items {
            self.add_signature_item(item);
        }
    }

    fn add_type_or_extern(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Extern {
                parameters,
                return_type,
                ..
            } => {
                self.add_extern(parameters, return_type.as_ref());
            }
            Stmt::Type {
                variants, alias, ..
            } => self.add_type_decl(variants, alias.as_ref()),
            _ => {}
        }
    }

    fn add_arms(&mut self, arms: &[osprey_ast::MatchArm]) {
        for arm in arms {
            self.add_pattern(&arm.pattern);
        }
    }

    fn add_path(&mut self, path: &osprey_ast::SymbolPath) {
        if let Some(first) = path.segments.first() {
            let _ = self.names.insert(first.clone());
        }
    }

    fn add_opt_type(&mut self, ty: Option<&TypeExpr>) {
        if let Some(ty) = ty {
            self.add_type(ty);
        }
    }

    fn add_type_decl(&mut self, variants: &[osprey_ast::TypeVariant], alias: Option<&TypeExpr>) {
        for field in variants.iter().flat_map(|v| &v.fields) {
            self.add_text_types(&field.ty);
            if let Some(effects) = &field.effects {
                self.add_effects(effects);
            }
        }
        if let Some(ty) = alias {
            self.add_type(ty);
        }
    }

    fn add_effect_ops(&mut self, operations: &[osprey_ast::EffectOperation]) {
        for op in operations {
            self.add_params(&op.parameters);
            self.add_text_types(&op.return_type);
        }
    }

    fn add_extern(&mut self, parameters: &[osprey_ast::ExternParameter], ret: Option<&TypeExpr>) {
        for param in parameters {
            self.add_type(&param.ty);
        }
        if let Some(ty) = ret {
            self.add_type(ty);
        }
    }
}

impl AstVisitor for Collector {
    fn statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { ty, .. } => self.add_opt_type(ty.as_ref()),
            Stmt::Function {
                parameters,
                return_type,
                effects,
                ..
            } => {
                self.add_fn_stmt(parameters, return_type.as_ref(), effects);
            }
            other => self.add_module_stmt(other),
        }
    }

    fn expression(&mut self, expr: &Expr) {
        match expr {
            Expr::Identifier(name)
            | Expr::Perform { effect: name, .. }
            | Expr::Handler { effect: name, .. }
            | Expr::Mask { effect: name, .. }
            | Expr::Instance { effect: name, .. } => self.add_head(name),
            Expr::Path(path) => self.add_path(path),
            Expr::TypeConstructor {
                name, type_args, ..
            } => self.add_ctor(name, type_args),
            Expr::TypeApply { type_args, .. } => self.add_types(type_args),
            Expr::Match { arms, .. } | Expr::Select { arms, .. } => self.add_arms(arms),
            Expr::Lambda { parameters, .. } => self.add_params(parameters),
            _ => {}
        }
    }
}
