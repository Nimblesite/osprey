//! Type checking: driver.
use std::ops::ControlFlow;

use crate::effect_rows::LibraryExports;

use super::functions::Trial;
use super::{
    base_env, effect_instances, has_open_handlers, publish_program, refine_handler_arguments,
    Checker, Program, TypeError,
};

// Whole-program effect proofs run, counted so the build path can assert it
// solves once across the gate and codegen. [TYPE-EFFECT-PROOF-COUNT]
std::thread_local! {
    static EFFECT_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of whole-program effect proofs run on this thread. Hidden: an
/// observability hook for the build-path reuse test, not a stable API.
#[doc(hidden)]
#[must_use]
pub fn effect_check_count() -> usize {
    EFFECT_CHECKS.with(std::cell::Cell::get)
}

/// One whole-program solve, retained for codegen: the lowered backend program
/// (prelude attached, static handlers discharged) and the published backend
/// types. Codegen consumes this instead of re-running [`infer_program`].
#[derive(Debug)]
pub struct CheckedProgram {
    source: Program,
    source_floats: Vec<u64>,
    lowered: Program,
    types: crate::info::ProgramTypes,
    /// A staged source's own solve: `types` describe its discharged residual.
    staged_types: Option<crate::info::ProgramTypes>,
    staged: bool,
    library_exports: LibraryExports,
}

impl CheckedProgram {
    /// The source's solved types, unless only a specialized copy was solved.
    /// Every solve elaborates the program first and publishes by site order,
    /// so they answer for the source as written ([ANALYZER-PERF-BASELINE]).
    fn source_types(&self) -> Option<&crate::info::ProgramTypes> {
        let solved = (!self.staged).then_some(&self.types);
        self.staged_types.as_ref().or(solved)
    }

    /// The published types, for a host boundary that reads export signatures.
    #[must_use]
    pub fn types(&self) -> &crate::info::ProgramTypes {
        &self.types
    }

    /// Unused bindings, exempting exported file-scope names in an assembled project.
    #[must_use]
    pub fn unused_symbols_for(&self, contract: &dyn Fn(&str) -> bool) -> Vec<crate::UnusedSymbol> {
        if let Some(types) = self.source_types() {
            return crate::unused::unused_symbols_with_types(&self.source, types, contract);
        }
        match infer_annotation_trial(&self.source, Trial::default()) {
            Ok(Some((types, false))) => {
                crate::unused::unused_symbols_with_types(&self.source, &types, contract)
            }
            _ => crate::unused_symbols_for(&self.source, contract),
        }
    }

    /// Arms that catch a failure without naming it ([ERR-MATCH]).
    #[must_use]
    pub fn implicit_failures(&self) -> &[crate::TypeWarning] {
        &self.source_types().unwrap_or(&self.types).implicit_failures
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
        let types = self.source_types();
        crate::redundant::judged_sites(&self.source, owned, contract, types, Some(stop))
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
        let types = self.source_types();
        crate::redundant::judged_sites(&self.source, owned, contract, types, None)
            .unwrap_or_default()
    }

    /// Redundant forwarding callbacks for the checked source program, reusing
    /// its baseline snapshot when available ([ANALYZER-PERF-BASELINE]).
    #[must_use]
    pub fn redundant_callbacks(&self) -> Vec<crate::TypeWarning> {
        crate::callback::redundant_callbacks_with_types(&self.source, self.source_types())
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
        (self.lowered, self.types)
    }
}

/// Collect the raw IEEE-754 bit pattern of every `Expr::Float` in `program`
/// (including literal patterns) iteratively so signed zeros stay distinct
/// without recursing on deep ASTs.
fn program_float_bits(program: &Program) -> Vec<u64> {
    let mut out = Vec::new();
    let mut nodes: Vec<osprey_ast::AstNode<'_>> = program
        .statements
        .iter()
        .rev()
        .map(osprey_ast::AstNode::Statement)
        .collect();
    while let Some(node) = nodes.pop() {
        if let osprey_ast::AstNode::Expression(expr) = node {
            match expr {
                osprey_ast::Expr::Float(value) => out.push(value.to_bits()),
                osprey_ast::Expr::Match { arms, .. } | osprey_ast::Expr::Select { arms, .. } => {
                    push_pattern_exprs(arms, &mut nodes);
                }
                _ => {}
            }
        }
        let start = nodes.len();
        node.for_each_child(|child| nodes.push(child));
        if let Some(children) = nodes.get_mut(start..) {
            children.reverse();
        }
    }
    out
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

/// Type-check a program. Returns every type error found (empty ⇒ well-typed).
#[must_use]
pub fn check_program(program: &Program) -> Vec<TypeError> {
    match check_and_publish(program) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}
/// Check a program and require each named library export to discharge its own
/// effects, independently of handlers installed by `main`. [IOS-HOST-ABI]
#[cfg(test)]
pub(crate) fn check_program_exports(program: &Program, exports: &[&str]) -> Vec<TypeError> {
    match check_and_publish(program) {
        Ok(checked) => checked.library_exports().errors(exports),
        Err(errors) => errors,
    }
}

/// Lower, check and publish a program in one solve, retaining the artifacts
/// codegen needs so the build path never re-runs the whole-program check.
/// Callers that only need diagnostics go through [`check_program`].
///
/// # Errors
/// Returns lowering errors or the program's type and effect errors.
pub fn check_and_publish(program: &Program) -> Result<CheckedProgram, Vec<TypeError>> {
    let mut solved = crate::staging::lower_proved(program)?;
    let mut checker = solved_checker(&mut solved, crate::staging::has_staging(program))?;
    Ok(CheckedProgram {
        source: osprey_ast::with_stack(|| program.clone()),
        source_floats: program_float_bits(program),
        library_exports: std::mem::take(&mut checker.library_exports),
        types: publish_program(&solved.lowered, checker, true),
        lowered: solved.lowered,
        staged_types: solved.source_types,
        staged: solved.staged,
    })
}

fn solved_checker(
    solved: &mut crate::staging::LoweredProgram,
    validated: bool,
) -> Result<Checker, Vec<TypeError>> {
    let checker = match solved.proof.take() {
        Some(proof) => elaborated(&solved.lowered, proof, validated),
        None => checked_program_with(&solved.lowered, validated, None),
    };
    if checker.errors.is_empty() {
        Ok(checker)
    } else {
        Err(distinct(checker.errors))
    }
}
/// Run inference and publish the resolved signatures, constructor layouts and
/// union tags for the code generator. Type errors are intentionally dropped
/// here — codegen runs after `check_program` has gated correctness — so the
/// backend always receives the best-effort resolved shape of every declaration.
#[must_use]
pub fn infer_program(program: &Program) -> crate::info::ProgramTypes {
    let program = crate::prelude::with_prelude(program);
    publish_program(&program, checked_program(&program), true)
}
/// Diagnostics need one checked solve and no backend call elaboration.
/// Every solve reads object literals in their declared record context, as
/// lowering does, so no analysis rejects a program `--check` accepts. Results
/// are published by site order, which that rewrite keeps. [TYPE-RECORD-CONTEXT]
pub(crate) fn infer_checked(
    program: &Program,
) -> Result<crate::info::ProgramTypes, Vec<TypeError>> {
    infer_checked_with_rejection(program, None)
}

/// A staged source's solve: what lowering reads, and the export verdicts that
/// outlive its residual. [TYPE-EFFECT-PROOF-COUNT]
pub(crate) fn infer_proved(
    program: &Program,
) -> Result<(crate::info::ProgramTypes, LibraryExports, bool), Vec<TypeError>> {
    let program = crate::prelude::with_prelude(program);
    let mut checker = checked_program_with(&program, false, None);
    if checker.errors.is_empty() {
        let exports = std::mem::take(&mut checker.library_exports);
        let deferred_gpu_kernel = checker.deferred_gpu_kernel;
        Ok((
            publish_program(&program, checker, false),
            exports,
            deferred_gpu_kernel,
        ))
    } else {
        Err(distinct(checker.errors))
    }
}

pub(crate) fn prove_residual(program: &Program) -> Result<LibraryExports, Vec<TypeError>> {
    let checker = checked_program_with(program, true, None);
    if checker.errors.is_empty() {
        Ok(checker.library_exports)
    } else {
        Err(distinct(checker.errors))
    }
}

/// Annotation trials need a verdict, not further diagnostics after rejection.
pub(crate) fn infer_annotation_candidate(
    program: &Program,
    trial: Trial<'_>,
) -> Result<crate::info::ProgramTypes, Vec<TypeError>> {
    infer_checked_with_rejection(program, Some(trial))
}

/// One annotation-search trial: inference alone, and whether any handler's
/// arguments are left for the skipped effect proof to refine. The search proves
/// what it selects with [`infer_annotation_candidate`].
pub(crate) fn infer_annotation_trial(
    program: &Program,
    trial: Trial<'_>,
) -> Result<Option<(crate::info::ProgramTypes, bool)>, Vec<TypeError>> {
    let program = crate::staging::elaborate(program);
    let program = crate::prelude::with_prelude(&program);
    let mut checker = Checker::new();
    checker.expression_types = None;
    if check_data_contracts(&program, false, &mut checker, trial).is_break() {
        return Ok(None);
    }
    checker.resolve_field_uses();
    if checker.errors.is_empty() {
        finish_data_contracts(&mut checker, &program);
    }
    if !checker.errors.is_empty() {
        return Err(distinct(checker.errors));
    }
    let open = has_open_handlers(&checker);
    Ok(Some((publish_program(&program, checker, false), open)))
}

fn infer_checked_with_rejection(
    program: &Program,
    trial: Option<Trial<'_>>,
) -> Result<crate::info::ProgramTypes, Vec<TypeError>> {
    let program = crate::staging::elaborate(program);
    let program = crate::prelude::with_prelude(&program);
    let checker = checked_program_with(&program, false, trial);
    // A stopped solve proves nothing: rejected, with no error to report.
    if checker.errors.is_empty() && !trial.is_some_and(|trial| trial.stopped()) {
        Ok(publish_program(&program, checker, false))
    } else {
        Err(distinct(checker.errors))
    }
}
/// Collect declarations and type-check a program before either caller consumes
/// diagnostics or publishes inferred backend metadata.
/// One failure yields one diagnostic: each arm of a `match` meets the same bad
/// scrutinee, and every arm's unify would otherwise repeat it. Errors without a
/// position stay, since nothing shows that they are the same failure.
fn distinct(errors: Vec<TypeError>) -> Vec<TypeError> {
    let mut seen = Vec::with_capacity(errors.len());
    errors.into_iter().fold(Vec::new(), |mut kept, error| {
        let key = error.position.map(|at| (at, error.message.clone()));
        if key.is_none() || !seen.contains(&key) {
            seen.push(key);
            kept.push(error);
        }
        kept
    })
}

/// Type a discharged program for the backend under the proof its source already
/// passed: discharge rewrites the program, and proves nothing new about its
/// effects. [TYPE-EFFECT-PROOF-COUNT]
fn elaborated(residual: &Program, proof: LibraryExports, source_validated: bool) -> Checker {
    let mut checker = Checker::new();
    // Without a probe or a stop, inference always continues to its end.
    let (ControlFlow::Break(()) | ControlFlow::Continue(())) =
        check_data_contracts(residual, source_validated, &mut checker, Trial::default());
    checker.resolve_field_uses();
    checker.library_exports = proof;
    finish_data_contracts(&mut checker, residual);
    checker
}

pub(super) fn checked_program(program: &Program) -> Checker {
    checked_program_with(program, false, None)
}
pub(super) fn checked_program_with(
    program: &Program,
    source_validated: bool,
    trial: Option<Trial<'_>>,
) -> Checker {
    let given = trial.unwrap_or_default();
    let mut checker = Checker::new();
    let contracts = check_data_contracts(program, source_validated, &mut checker, given);
    if contracts.is_continue() && settles(&mut checker, program, trial) {
        finish_data_contracts(&mut checker, program);
    }
    checker
}

/// Settle every effect contract; `false` once a trial has its answer.
fn settles(checker: &mut Checker, program: &Program, trial: Option<Trial<'_>>) -> bool {
    loop {
        checker.resolve_field_uses();
        if trial.is_some_and(|trial| trial.stopped() || !checker.errors.is_empty()) {
            return false;
        }
        if settle_effect_contracts(checker, program) {
            return true;
        }
    }
}

fn settle_effect_contracts(checker: &mut Checker, program: &Program) -> bool {
    let instances = effect_instances(checker);
    EFFECT_CHECKS.with(|calls| calls.set(calls.get() + 1));
    let effect_proof = crate::effect_rows::check(program, &instances);
    if refine_handler_arguments(checker, &instances) {
        return false;
    }
    checker.errors.extend(effect_proof.errors);
    checker.signal_queries = effect_proof.signal_queries;
    checker.function_effects = effect_proof.functions;
    checker.library_exports = effect_proof.library_exports;
    checker.deferred_gpu_kernel = effect_proof.deferred_gpu_kernel;
    true
}
fn check_data_contracts(
    program: &Program,
    source_validated: bool,
    checker: &mut Checker,
    trial: Trial<'_>,
) -> ControlFlow<()> {
    checker.source_contracts_validated = source_validated;
    let mut env = base_env();
    checker.collect(program, &mut env);
    checker.check(program, &mut env, trial)?;
    checker.ctx.settle_all_literals();
    checker.resolve_deferred_arithmetic();
    checker.validate_constants();
    checker.validate_escapes();
    checker.settle_late_slots();
    ControlFlow::Continue(())
}
pub(super) fn finish_data_contracts(checker: &mut Checker, program: &Program) {
    checker.validate_builtin_uses();
    checker.validate_discards();
    checker.validate_extern_signatures(program);
    checker.errors.extend(crate::init_order::check(program));
    // First, because what else is wrong with such a declaration follows from it.
    let repeats = crate::repeated_names::check(program);
    drop(checker.errors.splice(0..0, repeats));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structural_equality_checks_each_type_in_a_resolved_union() {
        use crate::ty::{names, Type};
        let mut checker = Checker::new();
        let scalar = || Type::con(names::STRING, vec![]);
        let list_of_union = |second| {
            Type::con(
                names::LIST,
                vec![Type::Union {
                    name: "Selection".into(),
                    variants: vec![scalar(), second],
                }],
            )
        };
        checker.constrain_structural_equals(Some("structuralEquals"), &[list_of_union(scalar())]);
        checker.validate_builtin_uses();
        assert_eq!(checker.errors, Vec::new());

        let callable = Type::fun(vec![scalar()], scalar());
        checker.constrain_structural_equals(Some("structuralEquals"), &[list_of_union(callable)]);
        checker.validate_builtin_uses();
        let messages: Vec<_> = checker
            .errors
            .iter()
            .map(|error| error.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "`List<Selection>` cannot be compared with `structuralEquals`, because a list element is a function, which has no equality. Compare the fields that do have equality instead."
            ]
        );
    }

    fn program(source: &str) -> Program {
        let parsed = osprey_syntax::parse_program(source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        parsed.program
    }

    fn oracle_checks(source: &str) -> (bool, usize) {
        let program = program(source);
        EFFECT_CHECKS.with(|calls| calls.set(0));
        let accepted = crate::redundant::published(&program).is_some();
        (accepted, EFFECT_CHECKS.with(std::cell::Cell::get))
    }

    #[test]
    fn a_fixed_signature_mismatch_stops_before_unrelated_bodies() {
        use super::super::functions::LATE_TRIAL_BODY_CHECKS;

        for (target, checks) in [
            (
                "type R = { value: int }\nfn target() -> R = R { value: 7 }",
                1,
            ),
            (
                "type R = { value: int }\nfn target(record: R) = record.value",
                1,
            ),
            // The body is checked once, for the baseline: a proof erasing
            // `target`'s annotation infers only `target` (#467).
            ("fn target(value: int) = 0", 1),
        ] {
            let source = program(&format!("{target}\nfn late_trial_body() = 0\n"));
            assert_eq!(check_program(&source), []);
            LATE_TRIAL_BODY_CHECKS.with(|checks| checks.set(0));
            assert_eq!(crate::redundant::redundant_annotations(&source), []);
            assert_eq!(LATE_TRIAL_BODY_CHECKS.with(std::cell::Cell::get), checks);
        }
    }

    #[test]
    fn invalid_annotation_trials_reject_before_effect_analysis() {
        assert_eq!(
            oracle_checks("fn answer() -> int = \"wrong\"\n"),
            (false, 0)
        );
    }

    #[test]
    fn valid_annotation_trials_still_run_effect_analysis() {
        let (accepted, checks) = oracle_checks("fn answer() -> int = 7\n");
        assert!(accepted);
        assert!(checks > 0);
    }

    #[test]
    fn annotation_trials_still_reject_unhandled_effects() {
        let (accepted, checks) =
            oracle_checks("effect Read { get: fn() -> int }\nlet value = perform Read.get()\n");
        assert!(!accepted);
        assert!(checks > 0);
    }

    #[test]
    fn one_failure_yields_one_located_diagnostic() {
        // An `if` is two arms over one scrutinee, and a call has
        // no position of its own, so its failure anchors at the enclosing function.
        for (source, line, fragment) in [
            (
                "fn f() = { let xs = [1]\n if xs { 1 } else { 2 } }\n",
                2,
                "The condition `xs` has type `List<int>`, but it must be `bool`.",
            ),
            (
                "fn g(a: string) = a\nfn f() = g(1)\nprint(f())\n",
                2,
                "The types `string` and `int` do not match.",
            ),
            (
                "fn g(a: string) = a\n\nfn f() = {\n let y = g(1)\n y }\n",
                4,
                "The types `string` and `int` do not match.",
            ),
        ] {
            let errors = check_program(&program(source));
            assert_eq!(errors.len(), 1, "{source}: {errors:?}");
            let error = errors.first().expect("one error");
            assert!(error.message.contains(fragment), "{errors:?}");
            assert_eq!(error.position.map(|at| at.line), Some(line), "{source}");
        }
        // Two distinct failures of the same message at different places both stay.
        let two = check_program(&program(
            "fn g(a: string) = a\nfn f() = g(1)\nfn h() = g(2)\n",
        ));
        assert_eq!(two.len(), 2, "{two:?}");
    }

    #[test]
    fn full_diagnostics_keep_effect_errors_after_type_errors() {
        let program = program(
            "effect Read { get: fn() -> int }\nfn answer() -> int = \"wrong\"\nperform Read.get()\n",
        );
        let errors = check_program(&program);
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("do not match")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("Nothing handles `")),
            "{errors:?}"
        );
    }
}
