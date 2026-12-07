//! Enhanced Dart enum members use the same receiver lowering as class methods.
use super::ast::{DartExpr, DartFn, DartPattern};
use super::lower::{enum_variant_name, Lowerer};
use osprey_ast::{freevars::free_idents, Expr, Parameter, Stmt};
use std::collections::BTreeSet;

impl<'a> Lowerer<'a> {
    pub(super) fn lower_enum_members(
        &mut self,
        owner: &'a str,
        cases: &'a [String],
        members: &'a [DartFn],
    ) -> Vec<Stmt> {
        let previous = self.enum_scope.replace((owner, cases, members));
        let scope_members = self.project.is_some();
        let lowered = members
            .iter()
            .filter_map(|member| {
                let mut stmt = self.lower_function(member, Some(owner))?;
                if scope_members
                    && !member.is_static
                    && let Stmt::Function { name, .. } = &mut stmt
                {
                    *name = format!("{owner}_{name}");
                }
                Some(stmt)
            })
            .collect();
        self.enum_scope = previous;
        lowered
    }

    /// A bare reference to the enclosing enum's getter: `this.name`
    /// ([FLAVOR-DART-ENUM-FIELDS]).
    pub(super) fn enum_getter_read(&mut self, name: &str) -> Option<Expr> {
        let (owner, _, members) = self.enum_scope?;
        if !members
            .iter()
            .any(|member| member.is_getter && !member.is_static && member.name == name)
        {
            return None;
        }
        if self.project.is_some() {
            return Some(Expr::Call {
                function: Box::new(Expr::Identifier(format!("{owner}_{name}"))),
                arguments: vec![Expr::Identifier("this".to_owned())],
                named_arguments: Vec::new(),
            });
        }
        Some(self.lower_field(&DartExpr::Ident("this".to_owned()), name))
    }

    pub(super) fn enum_case(&self, name: &str) -> Option<DartPattern> {
        let (owner, cases, _) = self.enum_scope?;
        cases
            .iter()
            .any(|case| case == name)
            .then(|| DartPattern::Qualified(owner.to_owned(), name.to_owned()))
    }

    pub(super) fn bind_enum_cases(&self, body: Expr, parameters: &[Parameter]) -> Expr {
        let Some((owner, cases, _)) = self.enum_scope else {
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
