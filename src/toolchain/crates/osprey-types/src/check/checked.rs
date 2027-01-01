//! Checked whole-program solve shared by diagnostics, warning proofs, editor
//! hover, and code generation.

use std::sync::{Arc, OnceLock};

use osprey_ast::Program;

use crate::effect_rows::LibraryExports;

use super::driver::{infer_checked, infer_unused_source_types};

/// One whole-program solve, retained for codegen: the lowered backend program
/// (prelude attached, static handlers discharged) and the published backend
/// types. Codegen consumes this instead of re-running [`super::infer_program`].
#[derive(Debug)]
pub struct CheckedProgram {
    pub(super) source: Program,
    pub(super) source_floats: Vec<u64>,
    pub(super) lowered: Program,
    pub(super) types: Arc<crate::info::ProgramTypes>,
    /// A staged source's own solve: `types` describe its discharged residual.
    pub(super) staged_types: Option<Arc<crate::info::ProgramTypes>>,
    /// Lazily cached source solve for a staged program whose forwarder copy
    /// shifted site indices and could not publish source tables directly.
    pub(super) cached_source_types: OnceLock<Option<Arc<crate::info::ProgramTypes>>>,
    pub(super) staged: bool,
    pub(super) library_exports: LibraryExports,
}

impl CheckedProgram {
    /// Already-solved source types without triggering a new whole-program check.
    fn ready_source_types(&self) -> Option<&Arc<crate::info::ProgramTypes>> {
        self.staged_types
            .as_ref()
            .or_else(|| (!self.staged).then_some(&self.types))
            .or_else(|| self.cached_source_types.get().and_then(Option::as_ref))
    }

    /// The source's solved types, computing and memoizing them at most once for
    /// staged programs whose forwarder copy could not publish source site tables
    /// directly ([ANALYZER-PERF-BASELINE]).
    #[must_use]
    pub fn source_types_arc(&self) -> Option<Arc<crate::info::ProgramTypes>> {
        if let Some(types) = self.ready_source_types() {
            return Some(Arc::clone(types));
        }
        self.cached_source_types
            .get_or_init(|| infer_checked(&self.source).ok().map(Arc::new))
            .clone()
    }

    /// The source's types for an editor: solved, or the best inference can say.
    #[must_use]
    pub fn editor_types(&self) -> Arc<crate::info::ProgramTypes> {
        self.source_types_arc()
            .unwrap_or_else(|| Arc::new(super::infer_program(&self.source)))
    }

    /// Release backend-only artifacts (`lowered` AST, float fingerprint, host
    /// exports, and staged backend types) for callers like the language server
    /// that only keep a checked program for diagnostics and editor queries
    /// (#1030).
    pub fn discard_codegen(&mut self) {
        self.lowered.statements = Vec::new();
        self.source_floats = Vec::new();
        self.library_exports = LibraryExports::default();
        if self.staged {
            let implicit_failures = Arc::clone(&self.types.implicit_failures);
            self.types = Arc::new(crate::info::ProgramTypes {
                implicit_failures,
                ..crate::info::ProgramTypes::default()
            });
        }
    }

    /// The published types, for a host boundary that reads export signatures.
    #[must_use]
    pub fn types(&self) -> &crate::info::ProgramTypes {
        &self.types
    }

    /// Unused bindings, exempting exported file-scope names in an assembled project.
    #[must_use]
    pub fn unused_symbols_for(&self, contract: &dyn Fn(&str) -> bool) -> Vec<crate::UnusedSymbol> {
        if let Some(types) = self.ready_source_types() {
            return crate::unused::unused_symbols_with_types(&self.source, types, contract);
        }
        match infer_unused_source_types(&self.source) {
            Some((types, true)) => {
                let cached = self
                    .cached_source_types
                    .get_or_init(|| Some(Arc::new(types)));
                cached.as_deref().map_or_else(Vec::new, |types| {
                    crate::unused::unused_symbols_with_types(&self.source, types, contract)
                })
            }
            Some((types, false)) => {
                crate::unused::unused_symbols_with_types(&self.source, &types, contract)
            }
            None => Vec::new(),
        }
    }

    /// Arms that catch a failure without naming it ([ERR-MATCH]).
    #[must_use]
    pub fn implicit_failures(&self) -> &[crate::TypeWarning] {
        &self
            .ready_source_types()
            .unwrap_or(&self.types)
            .implicit_failures
    }

    /// [`Self::redundant_annotation_sites_owned`] on the calling thread alone,
    /// until `stop` answers `true`: then `None` ([ANALYZER-STOP]).
    #[must_use]
    pub fn redundant_annotation_sites_until(
        &self,
        owned: impl Fn(Option<osprey_ast::Position>) -> bool,
        contract: &dyn Fn(&str) -> bool,
        stop: crate::Stop<'_>,
    ) -> Option<Vec<crate::RedundantAnnotation>> {
        crate::redundant::judged_sites(
            &self.source,
            owned,
            contract,
            || self.source_types_arc(),
            Some(stop),
        )
    }

    /// Redundant annotations judged only for sites where `owned` holds, keeping
    /// foreign-project sites intact and unproved ([ANALYZER-PERF-ROOTS]),
    /// reusing the checked baseline when available ([ANALYZER-PERF-BASELINE]).
    #[must_use]
    pub fn redundant_annotation_sites_owned(
        &self,
        owned: impl Fn(Option<osprey_ast::Position>) -> bool,
        contract: &dyn Fn(&str) -> bool,
    ) -> Vec<crate::RedundantAnnotation> {
        crate::redundant::judged_sites(
            &self.source,
            owned,
            contract,
            || self.source_types_arc(),
            None,
        )
        .unwrap_or_default()
    }

    /// Redundant forwarding callbacks for the checked source program, reusing
    /// its baseline snapshot when available ([ANALYZER-PERF-BASELINE]).
    #[must_use]
    pub fn redundant_callbacks(&self) -> Vec<crate::TypeWarning> {
        crate::callback::redundant_callbacks_with_types(&self.source, || self.source_types_arc())
    }

    /// What each function needs discharged were a host to call it directly.
    #[must_use]
    pub fn library_exports(&self) -> &LibraryExports {
        &self.library_exports
    }

    /// Whether these checked artifacts belong to exactly this source program.
    #[must_use]
    pub fn matches_source(&self, program: &Program) -> bool {
        osprey_ast::with_stack(|| {
            // PartialEq equates signed zeros; float bit patterns retain their
            // sign throughout expressions and literal patterns without
            // recursively Debug-formatting the entire AST. NaNs fail PartialEq.
            self.source == *program && self.source_floats == program_float_bits(program)
        })
    }

    /// Split into the lowered program and its published types.
    #[must_use]
    pub fn into_parts(self) -> (Program, crate::info::ProgramTypes) {
        (self.lowered, Arc::unwrap_or_clone(self.types))
    }
}

/// Collect the raw IEEE-754 bit pattern of every `Expr::Float` in `program`
/// (including literal patterns) iteratively so signed zeros stay distinct
/// without recursing on deep ASTs.
pub(super) fn program_float_bits(program: &Program) -> Vec<u64> {
    let mut out = Vec::new();
    let mut nodes: Vec<osprey_ast::AstNode<'_>> = program
        .statements
        .iter()
        .rev()
        .map(osprey_ast::AstNode::Statement)
        .collect();
    while let Some(node) = nodes.pop() {
        record_node_floats(node, &mut nodes, &mut out);
        push_reversed_children(node, &mut nodes);
    }
    out
}

fn record_node_floats<'a>(
    node: osprey_ast::AstNode<'a>,
    nodes: &mut Vec<osprey_ast::AstNode<'a>>,
    out: &mut Vec<u64>,
) {
    let osprey_ast::AstNode::Expression(expr) = node else {
        return;
    };
    match expr {
        osprey_ast::Expr::Float(value) => out.push(value.to_bits()),
        osprey_ast::Expr::Match { arms, .. } | osprey_ast::Expr::Select { arms, .. } => {
            push_pattern_exprs(arms, nodes);
        }
        _ => {}
    }
}

fn push_reversed_children<'a>(
    node: osprey_ast::AstNode<'a>,
    nodes: &mut Vec<osprey_ast::AstNode<'a>>,
) {
    let start = nodes.len();
    node.for_each_child(|child| nodes.push(child));
    if let Some(children) = nodes.get_mut(start..) {
        children.reverse();
    }
}

fn push_pattern_exprs<'a>(
    arms: &'a [osprey_ast::MatchArm],
    nodes: &mut Vec<osprey_ast::AstNode<'a>>,
) {
    let mut patterns: Vec<&'a osprey_ast::Pattern> =
        arms.iter().rev().map(|arm| &arm.pattern).collect();
    while let Some(pattern) = patterns.pop() {
        match pattern {
            osprey_ast::Pattern::Literal(expr) => nodes.push(osprey_ast::AstNode::Expression(expr)),
            osprey_ast::Pattern::Constructor { sub_patterns, .. }
            | osprey_ast::Pattern::Or(sub_patterns)
            | osprey_ast::Pattern::List {
                elements: sub_patterns,
                ..
            } => patterns.extend(sub_patterns.iter().rev()),
            osprey_ast::Pattern::Structural { fields, .. } => {
                patterns.extend(fields.iter().rev().map(|(_, p)| p));
            }
            osprey_ast::Pattern::Wildcard
            | osprey_ast::Pattern::TypeAnnotated { .. }
            | osprey_ast::Pattern::Binding(_) => {}
        }
    }
}
