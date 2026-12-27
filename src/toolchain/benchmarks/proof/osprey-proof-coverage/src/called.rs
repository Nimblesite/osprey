//! [PROOF-COVERAGE-CALLED] Generated code that nothing calls does not ship in
//! any program, so its proof counts for nothing. The callers are read from the
//! syntax trees of the Rust and Osprey sources beside it, without their tests.

use crate::gates::{mentions, Declaration};
use osprey_ast::{walk_program, AstVisitor, Expr};
use syn::visit::Visit;

/// What some sources call by a path: `[ScoreMath, isClose]`.
#[derive(Debug, Default)]
pub struct Calls {
    paths: Vec<Vec<String>>,
}

impl Calls {
    /// Adds what the Osprey source `text` of `file` calls, in any flavor.
    pub fn osprey(&mut self, file: &str, text: &str) {
        let parsed = osprey_syntax::parse_program_for_path(file, text);
        walk_program(&parsed.program, self);
    }

    /// Adds what the Rust source `text` calls outside its tests.
    ///
    /// # Errors
    /// When it is not valid Rust.
    pub fn rust(&mut self, text: &str) -> Result<(), String> {
        let file = syn::parse_file(text).map_err(|e| e.to_string())?;
        RustCalls(self).visit_file(&file);
        Ok(())
    }

    /// Whether something calls `name` of the generated module `module`.
    fn holds(&self, module: &str, name: &str) -> bool {
        self.paths
            .iter()
            .any(|path| matches!(path.as_slice(), [.., m, n] if m == module && n == name))
    }

    /// Which of `defined` run: something outside calls it, by the name that
    /// `spelled` gives it, or one that runs uses it.
    #[must_use]
    pub(crate) fn reach(
        &self,
        module: &str,
        defined: &[Declaration],
        spelled: fn(&str) -> String,
    ) -> Vec<bool> {
        let mut runs: Vec<bool> = defined
            .iter()
            .map(|d| self.holds(module, &spelled(&d.name)))
            .collect();
        loop {
            let used: Vec<&Declaration> = defined
                .iter()
                .zip(&runs)
                .filter(|(_, r)| **r)
                .map(|(d, _)| d)
                .collect();
            let next: Vec<bool> = defined
                .iter()
                .zip(&runs)
                .map(|(d, r)| {
                    *r || used
                        .iter()
                        .any(|u| u.name != d.name && mentions(&u.text, &d.name))
                })
                .collect();
            if next == runs {
                return runs;
            }
            runs = next;
        }
    }
}

impl AstVisitor for Calls {
    fn expression(&mut self, expression: &Expr) {
        if let Expr::Path(path) = expression {
            self.paths.push(path.segments.clone());
        }
    }
}

struct RustCalls<'a>(&'a mut Calls);

impl<'ast> Visit<'ast> for RustCalls<'_> {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !crate::rust_source::is_test(&item.attrs) {
            syn::visit::visit_item_fn(self, item);
        }
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        if !crate::rust_source::is_test(&item.attrs) {
            syn::visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if !crate::rust_source::is_test(&item.attrs) {
            syn::visit::visit_item_impl(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        if !crate::rust_source::is_test(&item.attrs) {
            syn::visit::visit_impl_item_fn(self, item);
        }
    }

    fn visit_expr_path(&mut self, expression: &'ast syn::ExprPath) {
        let segments = expression.path.segments.iter();
        self.0
            .paths
            .push(segments.map(|s| s.ident.to_string()).collect());
    }
}
