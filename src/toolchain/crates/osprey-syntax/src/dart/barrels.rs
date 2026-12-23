//! Dart library re-export graph and its ordered `show` / `hide` filters.
use super::ast::{DartClass, DartDecl, DartFile, ExportCombinator};
use super::hierarchy::ProjectIndex;
use osprey_ast::{ImportMember, ImportSelection};
use std::collections::{BTreeMap, BTreeSet};

type Module = (String, String);
type Names = BTreeSet<String>;

#[derive(Debug, Default)]
pub(super) struct Barrels {
    edges: BTreeMap<Module, Vec<(Module, Vec<ExportCombinator>)>>,
    declarations: BTreeMap<Module, Names>,
    /// Public Dart enum variants declared per `(module, enum_name)`.
    enum_variants: BTreeMap<(Module, String), Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Filter {
    visible: Option<Names>,
    hidden: Names,
}

impl Filter {
    fn extend(&self, combinators: &[ExportCombinator]) -> Self {
        let mut filter = self.clone();
        for combinator in combinators {
            match combinator {
                ExportCombinator::Show(names) => {
                    let shown: Names = names.iter().cloned().collect();
                    let mut visible = match filter.visible.take() {
                        Some(allowed) => &allowed & &shown,
                        None => shown,
                    };
                    visible.retain(|name| !filter.hidden.contains(name));
                    filter.hidden.clear();
                    filter.visible = Some(visible);
                }
                ExportCombinator::Hide(names) => {
                    if let Some(visible) = &mut filter.visible {
                        visible.retain(|name| !names.contains(name));
                    } else {
                        filter.hidden.extend(names.iter().cloned());
                    }
                }
            }
        }
        filter
    }

    fn select(&self, declared: Option<&Names>) -> Option<Names> {
        if self.visible.is_none() && self.hidden.is_empty() {
            return None;
        }
        let names = declared.into_iter().flatten().filter(|name| {
            self.visible
                .as_ref()
                .is_none_or(|visible| visible.contains(*name))
                && !self.hidden.contains(*name)
        });
        Some(names.cloned().collect())
    }
}

impl Barrels {
    pub(super) fn register(&mut self, module: &Module, file: &DartFile) {
        let entry = self.declarations.entry(module.clone()).or_default();
        entry.extend(file.decls.iter().filter_map(public_name).map(str::to_owned));
        for decl in &file.decls {
            if let DartDecl::Extension(members) = decl {
                for m in members {
                    if !m.function.starts_with('_') {
                        let _ = entry.insert(m.function.clone());
                    }
                }
            }
            if let DartDecl::Enum { name, variants, .. } = decl
                && !name.starts_with('_')
            {
                let items = variants.iter().map(|v| format!("{name}_{v}")).collect();
                drop(
                    self.enum_variants
                        .insert((module.clone(), name.clone()), items),
                );
            }
        }
    }

    pub(super) fn add(&mut self, owner: Module, target: Module, combinators: &[ExportCombinator]) {
        self.edges
            .entry(owner)
            .or_default()
            .push((target, combinators.to_vec()));
    }

    pub(super) fn import_surface(
        &self,
        root: &Module,
        shown: &[String],
        index: &ProjectIndex,
    ) -> Option<Vec<(Module, ImportSelection)>> {
        let _ = self.declarations.get(root)?;
        let mut found = BTreeMap::<Module, Option<Names>>::new();
        let filter = Filter {
            visible: (!shown.is_empty()).then(|| shown.iter().cloned().collect()),
            hidden: Names::new(),
        };
        let mut pending = vec![(root.clone(), filter)];
        let mut seen = BTreeSet::new();
        while let Some((module, filter)) = pending.pop() {
            if !seen.insert((module.clone(), filter.clone())) {
                continue;
            }
            let selection = filter
                .select(self.declarations.get(&module))
                .map(|names| self.expand_members(&module, names, index));
            merge_selection(
                found
                    .entry(module.clone())
                    .or_insert_with(|| Some(Names::new())),
                selection,
            );
            for (target, combinators) in self.edges.get(&module).into_iter().flatten() {
                if target != root {
                    pending.push((target.clone(), filter.extend(combinators)));
                }
            }
        }
        Some(found.into_iter().filter_map(import_selection).collect())
    }

    /// Expand each exported Dart class/enum name into the lowered Osprey
    /// symbols callers need (`Class_new`, static members, scoped methods,
    /// enum variants).
    fn expand_members(&self, module: &Module, names: Names, index: &ProjectIndex) -> Names {
        let mut out = Names::new();
        for name in names {
            if let Some(variants) = self.enum_variants.get(&(module.clone(), name.clone())) {
                out.extend(variants.iter().cloned());
            }
            if let Some((_, class)) = index.classes.get(&name)
                && index.class_namespaces.get(&name).map(String::as_str) == Some(module.0.as_str())
            {
                collect_class_exports(class, index, &mut out);
                if !super::lower::is_static_only_class(class) {
                    let _ = out.insert(name);
                }
            } else {
                if index
                    .mutable_statics
                    .contains(&(String::new(), name.clone()))
                {
                    let _ = out.insert(super::static_cells::static_cell_set("", &name));
                }
                let _ = out.insert(name);
            }
        }
        out
    }
}

fn collect_class_exports(class: &DartClass, index: &ProjectIndex, out: &mut Names) {
    if let Some(ctor) = index.subclass_ctors.get(&class.name) {
        let _ = out.insert(ctor.fn_name.clone());
    }
    if index.initialized_constructor(&class.name).is_some() {
        let _ = out.insert(super::lower_init::initializer_name(&class.name));
    }
    if super::hierarchy::widget_subclass_kind(index, &class.name)
        .is_some_and(|k| k != super::hierarchy::WidgetKind::Stateless)
    {
        let _ = out.insert(format!("{}_Fields", class.name));
    }
    for field in class
        .fields
        .iter()
        .filter(|f| f.is_static && f.init.is_some() && !f.name.starts_with('_'))
    {
        if index
            .mutable_statics
            .contains(&(class.name.clone(), field.name.clone()))
        {
            let _ = out.insert(super::static_cells::static_cell_get(
                &class.name,
                &field.name,
            ));
            let _ = out.insert(super::static_cells::static_cell_set(
                &class.name,
                &field.name,
            ));
        } else {
            let _ = out.insert(format!("{}_{}", class.name, field.name));
        }
    }
    for method in class
        .methods
        .iter()
        .filter(|m| m.is_static && m.body.is_some() && !m.name.starts_with('_'))
    {
        let _ = out.insert(format!("{}_{}", class.name, method.name));
    }
    for ctor in &class.constructors {
        if super::ctor_bodies::has_body_fn(index, class, ctor) {
            if !ctor
                .named
                .as_ref()
                .is_some_and(|named| named.starts_with('_'))
            {
                let _ = out.insert(super::ctor_bodies::body_fn_name(&class.name, ctor));
            }
        } else if let Some(named) = &ctor.named
            && !named.starts_with('_')
            && (ctor.body.is_some()
                || ctor.redirect.is_some()
                || (!ctor.is_factory
                    && (index.mutable_classes.contains(&class.name)
                        || !super::lower_init::direct_constructor(class, ctor))))
        {
            let _ = out.insert(format!("{}_{named}", class.name));
        } else if ctor.named.is_none()
            && (ctor.redirect.is_some() || (ctor.is_factory && ctor.body.is_some()))
        {
            let _ = out.insert(format!("{}_new", class.name));
        }
    }
    if index.scopes_members(&class.name) {
        for method in class
            .methods
            .iter()
            .filter(|m| !m.is_static && m.body.is_some() && !m.name.starts_with('_'))
        {
            let _ = out.insert(super::plain_methods::member_fn_name(
                &class.name,
                &method.name,
            ));
        }
    }
    if index.mutable_classes.contains(&class.name) {
        if super::mutable_store::has_unnamed_ctor(class) {
            let _ = out.insert(super::mutable_store::alloc_fn_name(&class.name));
        }
        for field in class
            .fields
            .iter()
            .filter(|f| !f.is_static && !f.name.starts_with('_'))
        {
            let _ = out.insert(super::mutable_store::accessor(
                &class.name,
                super::mutable_store::GET,
                &field.name,
            ));
            let _ = out.insert(super::mutable_store::accessor(
                &class.name,
                super::mutable_store::SET,
                &field.name,
            ));
        }
    }
}

fn public_name(declaration: &DartDecl) -> Option<&str> {
    let name = match declaration {
        DartDecl::Class(class) => &class.name,
        DartDecl::Enum { name, .. } | DartDecl::Typedef { name, .. } => name,
        DartDecl::Function(function) if function.body.is_some() => &function.name,
        DartDecl::Var(variable) => &variable.name,
        _ => return None,
    };
    (!name.starts_with('_')).then_some(name.as_str())
}

fn merge_selection(into: &mut Option<Names>, incoming: Option<Names>) {
    match (into, incoming) {
        (Some(current), Some(next)) => current.extend(next),
        (current, None) => *current = None,
        (None, Some(_)) => {}
    }
}

fn import_selection((module, names): (Module, Option<Names>)) -> Option<(Module, ImportSelection)> {
    let selection = match names {
        Some(names) if names.is_empty() => return None,
        Some(names) => ImportSelection::Members(
            names
                .into_iter()
                .map(|name| ImportMember { name, alias: None })
                .collect(),
        ),
        None => ImportSelection::Wildcard,
    };
    Some((module, selection))
}
