//! A file alias or scope change re-analyses exactly the functions that read it.
use super::*;

fn function_reads(analyzer: &Analyzer<'_>) -> Vec<BTreeSet<usize>> {
    analyzer
        .index
        .functions
        .iter()
        .map(|function| {
            recording(|| {
                drop(analyzer.function_body(function));
                drop(analyzer.function_return(function));
            })
            .1
        })
        .collect()
}

fn assert_alias_route(
    index: &Index<'_>,
    instances: &Instances,
    statements: &[Stmt],
    state: &SolverState,
) {
    let (file_scope, file_reads) =
        recording(|| file_scope_env(index, instances, statements, &state.0, &state.1));
    let leaf = function_id(index, "leaf");
    let analyzer = context(index, instances, state, file_scope);
    let reads = function_reads(&analyzer);
    assert_eq!(file_reads, set(&[leaf]));
    assert_eq!(reads, vec![BTreeSet::new(); index.functions.len()]);
    let count = reads.len();
    let initial = file_scope_env(
        index,
        instances,
        statements,
        &vec![Summary::default(); count],
        &vec![None; count],
    );
    let scope_reads = function_scope_reads(&analyzer);
    assert!(
        scope_reads
            .get(function_id(index, "main"))
            .is_some_and(|read| read.contains("alias")),
        "main reads the file-scope alias: {scope_reads:?}"
    );
    assert_scope_invalidation(leaf, &scope_reads, &initial, &analyzer.file_scope);
}

fn function_scope_reads(analyzer: &Analyzer<'_>) -> Vec<BTreeSet<String>> {
    let functions = analyzer.index.functions.iter();
    functions
        .map(|function| {
            scope_recording(|| {
                drop(analyzer.function_body(function));
                drop(analyzer.function_return(function));
            })
            .1
        })
        .collect()
}

fn assert_scope_invalidation(
    leaf: usize,
    scope_reads: &[BTreeSet<String>],
    initial: &CallableEnv,
    converged: &CallableEnv,
) {
    for previous in [None, Some(converged)] {
        let mut dirty = set(&[leaf]);
        invalidate_scope(previous, converged, &mut dirty, scope_reads);
        assert_eq!(dirty, set(&[leaf]));
    }
    let mut dirty = set(&[leaf]);
    invalidate_scope(Some(initial), converged, &mut dirty, scope_reads);
    let readers = scope_reads.iter().enumerate();
    let alias_readers = readers
        .filter(|(_, read)| read.contains("alias"))
        .map(|(id, _)| id);
    let expected: BTreeSet<usize> = alias_readers.chain([leaf]).collect();
    assert!(expected.len() > 1, "the alias has a reader besides leaf");
    assert_eq!(dirty, expected);
}

#[test]
fn the_actual_file_alias_invalidates_all_of_its_readers() {
    with_program(ALIAS_PROGRAM, |index, statements| {
        let instances = seeded_instances();
        let state = model(index, &instances, statements, worklist_pass);
        assert_alias_route(index, &instances, statements, &state);
    });
}

#[test]
fn the_alias_oracle_retains_the_actual_rejection_diagnostics() {
    crate::effect_rows_tests::assert_rejected_with(
        ALIAS_PROGRAM,
        &[
            "which its declared effects do not include. Add them to its declared effects",
            "Alarm.ring",
        ],
    );
}

/// `depth + 1` functions written callers first, each calling the next, the
/// last performing `Alarm.ring`: the order in which a sweep that models
/// every dirty function would model each caller before its callee settles.
fn chain_program(depth: usize) -> String {
    let calls = (0..depth)
        .map(|i| format!("fn f{i}() = f{}()\n", i + 1))
        .collect::<Vec<_>>()
        .concat();
    format!("effect Alarm {{ring:fn()->int}}\n{calls}fn f{depth}() = perform Alarm.ring()\n")
}

/// A caller waits for its callees, so each body is modelled a bounded number
/// of times per pass however deep the chain, and the fixed point is exactly
/// the whole-program schedule's.
#[test]
fn a_caller_waits_for_its_callees_and_reaches_the_same_fixed_point() {
    let mut counts = Vec::new();
    for depth in [1, 2, 4, 8, 16, 32] {
        with_program(&chain_program(depth), |index, statements| {
            let instances = Instances::default();
            crate::effect_rows::solver::BODY_MODELS.with(|models| models.set(0));
            let worklist = model(index, &instances, statements, worklist_pass);
            counts.push(crate::effect_rows::solver::BODY_MODELS.with(core::cell::Cell::get));
            let whole = model(index, &instances, statements, whole_pass);
            assert_eq!(worklist, whole, "depth {depth}: the fixed point moved");
            assert!(
                worklist.0.iter().all(requires_ring),
                "depth {depth}: every caller requires Alarm.ring"
            );
        });
    }
    // Three models per function across the structural and provenance passes;
    // modelling every dirty caller at once took 5 per function plus 2.
    assert_eq!(counts, [6, 9, 15, 27, 51, 99]);
}

/// `unrelated` pure functions beside a `leaf` whose row settles while a
/// file-scope `alias` names it, so the file scope changes mid-solve; with
/// `aliased` false the alias line is absent.
fn scope_program(unrelated: usize, aliased: bool) -> String {
    let pure = (0..unrelated)
        .map(|i| format!("fn u{i}() = {i}\n"))
        .collect::<Vec<_>>()
        .concat();
    let alias = if aliased {
        "fn idle(x) = x\nmut held = idle(make())\nfn main() = held()\n"
    } else {
        "fn idle(x) = x\nfn main() = make()()\n"
    };
    format!(
        "effect Alarm {{ring:fn()->int}}\nfn make() = f0()\nfn f0() = f1()\nfn f1() = f2()\nfn f2() = fn() => perform Alarm.ring()\n{alias}{pure}"
    )
}

fn body_models(source: &str) -> usize {
    let mut count = 0;
    with_program(source, |index, statements| {
        crate::effect_rows::solver::BODY_MODELS.with(|models| models.set(0));
        drop(model(
            index,
            &Instances::default(),
            statements,
            worklist_pass,
        ));
        count = crate::effect_rows::solver::BODY_MODELS.with(core::cell::Cell::get);
    });
    count
}

/// [EFFECT-ROW-SOLVER] A file-scope entry that changes re-models only the
/// functions that read it. Invalidating every function on any scope change
/// made the cost of one alias grow with the size of the file, which is the
/// editor's whole-workspace startup sweep pegging a core for minutes.
#[test]
fn a_changed_file_scope_entry_re_models_only_its_readers() {
    let extra = |unrelated| {
        body_models(&scope_program(unrelated, true)) - body_models(&scope_program(unrelated, false))
    };
    let (small, large) = (extra(4), extra(64));
    assert!(small > 0, "the alias must change the file scope mid-solve");
    assert_eq!(
        small, large,
        "the alias's extra models must not grow with unrelated functions"
    );
}

#[test]
fn lambdas_do_not_record_reads_for_unrelated_file_scope_bindings() {
    with_program(&scope_program(4, true), |index, statements| {
        let instances = Instances::default();
        let state = model(index, &instances, statements, worklist_pass);
        let file_scope = file_scope_env(index, &instances, statements, &state.0, &state.1);
        let analyzer = context(index, &instances, &state, file_scope);
        let scope_reads = function_scope_reads(&analyzer);
        assert!(
            scope_reads
                .get(function_id(index, "main"))
                .is_some_and(|read| read.contains("held")),
            "main reads held: {scope_reads:?}"
        );
        assert!(
            !scope_reads
                .get(function_id(index, "f2"))
                .is_some_and(|read| read.contains("held")),
            "lambda body f2 must not record a spurious scope read of unrelated held: {scope_reads:?}"
        );
    });
}
