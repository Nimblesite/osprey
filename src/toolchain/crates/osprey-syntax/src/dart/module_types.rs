//! [FLAVOR-DART-MODULE-TYPES] A Dart package names a file after its class:
//! `hct.dart` declares `class Hct` and is module `Hct`. In a sibling module of
//! the same namespace, the bare name `Hct` resolves lexically to the module
//! before the import's type (#723), so the lowering spells such a type
//! `Hct::Hct` there, in type positions and constructor calls alike.
use super::ast::DartType;
use super::lower::Lowerer;
use osprey_ast::{Expr, Stmt};
use std::collections::BTreeMap;

impl Lowerer<'_> {
    /// `name` as a type path from this file: `Module::Class` when the class's
    /// own module, a sibling of this one, shares its name.
    fn module_type_name(&self, name: &str) -> Option<String> {
        let (ns, module) = self.project?.class_modules.get(name)?;
        let sibling = module == name
            && self.namespace.as_deref() == Some(ns.as_str())
            && self.module.as_deref() != Some(module.as_str());
        sibling.then(|| format!("{module}::{name}"))
    }

    /// `ty` with every class named like its sibling module qualified.
    pub(super) fn qualify_module_types(&self, ty: &DartType) -> DartType {
        match ty {
            DartType::Named { name, args, pos } => DartType::Named {
                name: self.module_type_name(name).unwrap_or_else(|| name.clone()),
                args: args
                    .iter()
                    .map(|arg| self.qualify_module_types(arg))
                    .collect(),
                pos: *pos,
            },
            DartType::Function { params, ret, pos } => DartType::Function {
                params: params
                    .iter()
                    .map(|p| self.qualify_module_types(p))
                    .collect(),
                ret: Box::new(self.qualify_module_types(ret)),
                pos: *pos,
            },
            DartType::Nullable(inner) => {
                DartType::Nullable(Box::new(self.qualify_module_types(inner)))
            }
        }
    }

    /// Every constructor call in `statements` qualified as types are.
    pub(super) fn qualify_module_constructors(&self, statements: &mut [Stmt]) {
        let Some(project) = self.project else {
            return;
        };
        let renames: BTreeMap<String, String> = project
            .class_modules
            .keys()
            .filter_map(|name| Some((name.clone(), self.module_type_name(name)?)))
            .collect();
        if renames.is_empty() {
            return;
        }
        for statement in statements {
            osprey_ast::mutate::statement_children_mut(statement, &mut |expr| {
                rename_constructors(expr, &renames);
            });
        }
    }
}

fn rename_constructors(expr: &mut Expr, renames: &BTreeMap<String, String>) {
    if let Expr::TypeConstructor { name, .. } = expr
        && let Some(qualified) = renames.get(name.as_str())
    {
        name.clone_from(qualified);
    }
    osprey_ast::mutate::children_mut(expr, &mut |child| rename_constructors(child, renames));
}
