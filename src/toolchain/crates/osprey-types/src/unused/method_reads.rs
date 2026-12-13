use std::collections::HashMap;

use osprey_ast::{AstVisitor, Expr, Program};

use crate::methods;

/// Only a resolved UFCS fallback reads the method's value name. A same-named
/// callable record field must not keep an unrelated local binding alive.
pub(super) fn method_reads(
    program: &Program,
    targets: &methods::Targets,
    resolved_deferred: Option<&HashMap<usize, bool>>,
) -> HashMap<usize, String> {
    struct Collector<'a> {
        targets: &'a methods::Targets,
        resolved_deferred: Option<&'a HashMap<usize, bool>>,
        index: usize,
        reads: HashMap<usize, String>,
    }
    impl AstVisitor for Collector<'_> {
        fn expression(&mut self, expression: &Expr) {
            let is_ufcs_read = match self.targets.get(&self.index) {
                Some(methods::Target::Function) => true,
                Some(methods::Target::Deferred(_)) => self
                    .resolved_deferred
                    .and_then(|resolved| resolved.get(&self.index).copied())
                    .unwrap_or(true),
                _ => false,
            };
            if is_ufcs_read && let Some(parts) = methods::parts(expression) {
                drop(self.reads.insert(
                    std::ptr::from_ref(expression).addr(),
                    parts.method.to_owned(),
                ));
            }
            self.index += 1;
        }
    }
    let mut collector = Collector {
        targets,
        resolved_deferred,
        index: 0,
        reads: HashMap::new(),
    };
    osprey_ast::walk_program(program, &mut collector);
    collector.reads
}
