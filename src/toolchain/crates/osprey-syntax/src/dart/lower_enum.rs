//! Enhanced Dart enum members use the same receiver lowering as class methods.
use super::ast::{DartFn, DartPattern};
use super::lower::{enum_variant_name, Lowerer};
use osprey_ast::{freevars::free_idents, Expr, Parameter, Stmt};
use std::collections::BTreeSet;

impl<'a> Lowerer<'a> {
    pub(super) fn lower_enum_members(
        &mut self,
        owner: &'a str,
        cases: &'a [String],
        members: &[DartFn],
    ) -> Vec<Stmt> {
        let previous = self.enum_scope.replace((owner, cases));
        let lowered = members
            .iter()
            .filter_map(|member| self.lower_function(member, Some(owner)))
            .collect();
        self.enum_scope = previous;
        lowered
    }

    pub(super) fn enum_case(&self, name: &str) -> Option<DartPattern> {
        let (owner, cases) = self.enum_scope?;
        cases
            .iter()
            .any(|case| case == name)
            .then(|| DartPattern::Qualified(owner.to_owned(), name.to_owned()))
    }

    pub(super) fn bind_enum_cases(&self, body: Expr, parameters: &[Parameter]) -> Expr {
        let Some((owner, cases)) = self.enum_scope else {
            return body;
        };
        let mut free = BTreeSet::new();
        free_idents(&body, &mut free);
        let bindings = cases
            .iter()
            .filter(|case| free.contains(*case) && !parameters.iter().any(|p| &p.name == *case))
            .map(|case| Stmt::Let {
                name: case.clone(),
                mutable: false,
                ty: None,
                value: Expr::Identifier(enum_variant_name(owner, case)),
                doc: None,
                position: None,
            })
            .collect::<Vec<_>>();
        if bindings.is_empty() {
            return body;
        }
        Expr::Block {
            statements: bindings,
            value: Some(Box::new(body)),
            position: None,
        }
    }
}
