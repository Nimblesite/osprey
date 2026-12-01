//! Dart library re-export graph and its ordered `show` / `hide` filters.
use super::ast::{DartDecl, DartFile, ExportCombinator};
use osprey_ast::{ImportMember, ImportSelection};
use std::collections::{BTreeMap, BTreeSet};

type Module = (String, String);
type Names = BTreeSet<String>;

#[derive(Debug, Default)]
pub(super) struct Barrels {
    edges: BTreeMap<Module, Vec<(Module, Vec<ExportCombinator>)>>,
    declarations: BTreeMap<Module, Names>,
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
    pub(super) fn register(&mut self, module: Module, file: &DartFile) {
        self.declarations
            .entry(module)
            .or_default()
            .extend(file.decls.iter().filter_map(public_name).map(str::to_owned));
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
            let selection = filter.select(self.declarations.get(&module));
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
