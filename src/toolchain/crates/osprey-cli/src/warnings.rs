//! Terminal rendering for compiler warnings.
//!
//! A warning is advice, and a hundred of them are only useful if a reader can
//! see the shape of the advice at a glance. Warnings are therefore grouped by
//! the file they were written in, listed under an aligned `line:column`
//! gutter, and closed with the count and the rules that raised them, so the
//! summary answers "how much of this is there, and what turned it on" without
//! scrolling back.
//!
//! Rendering is a pure function over the diagnostics so the exact text is
//! testable; printing is the only side effect.

use std::collections::{BTreeMap, BTreeSet};

use osprey_types::{LintLevel, LintLevels, TypeWarning};

use crate::project::CompilationInput;

/// One file's warnings: the `line:column` gutter and the message, in order.
type Listing = Vec<(String, String)>;

/// Compiler warnings share one terminal listing and never affect exit status.
/// `analyse` adds the redundant-annotation analyser's findings to the cheap advice.
pub(crate) fn collect(
    input: &CompilationInput,
    analyse: bool,
    checked: Option<&osprey_types::CheckedProgram>,
) -> Vec<TypeWarning> {
    let contract = |symbol: &str| input.exported_member(symbol);
    let foreign = input.foreign_project_ranges();
    let owned = |position: Option<osprey_ast::Position>| {
        position.is_none_or(|at| {
            !foreign
                .iter()
                .any(|&(start, end)| at.line >= start && at.line <= end)
        })
    };
    let mut warnings = if analyse && checked.is_some() {
        let mut cached = crate::warning_cache::load_or_compute(input, &foreign, || {
            analysed(input.program(), &contract, &owned, checked)
        });
        let unused = checked.map_or_else(
            || osprey_types::unused_symbols_for(input.program(), &contract),
            |checked| checked.unused_symbols_for(&contract),
        );
        cached.extend(unused.into_iter().map(|symbol| symbol.warning));
        cached
    } else {
        of(input.program(), &contract, &owned, analyse, checked)
    };
    warnings.extend(checked.iter().flat_map(|solved| {
        let arms = solved.implicit_failures().iter();
        arms.filter(|arm| owned(arm.position)).cloned()
    }));
    warnings.extend(input.source_warnings());
    in_source_order(&mut warnings);
    warnings
}

/// The redundant-annotation analyser's findings, holding the signatures
/// `contract` names fixed. Its own pass, never part of a plain build: it
/// re-infers the whole program once per proof ([TYPE-ANNOTATION-REDUNDANT]).
fn analysed(
    program: &osprey_ast::Program,
    contract: &dyn Fn(&str) -> bool,
    owned: &dyn Fn(Option<osprey_ast::Position>) -> bool,
    checked: Option<&osprey_types::CheckedProgram>,
) -> Vec<TypeWarning> {
    let mut warnings: Vec<TypeWarning> = checked
        .map_or_else(
            || osprey_types::redundant_annotation_sites_for(program, owned, contract),
            |solved| solved.redundant_annotation_sites_owned(owned, contract),
        )
        .into_iter()
        .map(|site| site.warning)
        .collect();
    warnings.extend(checked.map_or_else(
        || osprey_types::redundant_callbacks(program),
        osprey_types::CheckedProgram::redundant_callbacks,
    ));
    warnings
}

/// The warnings of `program`: the cheap advice, and the analyser's when
/// `analyse` asks for them.
fn of(
    program: &osprey_ast::Program,
    contract: &dyn Fn(&str) -> bool,
    owned: &dyn Fn(Option<osprey_ast::Position>) -> bool,
    analyse: bool,
    checked: Option<&osprey_types::CheckedProgram>,
) -> Vec<TypeWarning> {
    let mut warnings = if analyse {
        analysed(program, contract, owned, checked)
    } else {
        Vec::new()
    };
    let unused = checked.map_or_else(
        || osprey_types::unused_symbols_for(program, contract),
        |checked| checked.unused_symbols_for(contract),
    );
    warnings.extend(unused.into_iter().map(|symbol| symbol.warning));
    in_source_order(&mut warnings);
    warnings
}

fn in_source_order(warnings: &mut [TypeWarning]) {
    warnings.sort_by_key(|warning| {
        warning
            .position
            .map(|position| (position.line, position.column))
    });
}

/// How many reported findings fail every build, and how many fail only
/// under `--warnings-as-errors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reported {
    pub(crate) denied: usize,
    pub(crate) warned: usize,
}

fn with_project(input: &CompilationInput, warnings: &[TypeWarning]) -> Vec<TypeWarning> {
    let project = input.project_warnings().iter();
    let assembled = project.map(|warning| TypeWarning {
        rule: warning.rule,
        message: warning.message.clone(),
        position: Some(warning.position),
    });
    warnings.iter().cloned().chain(assembled).collect()
}

/// What [`report`] would answer for `warnings`, printing none of them.
pub(crate) fn count(input: &CompilationInput, warnings: &[TypeWarning]) -> Reported {
    counted(&input.lint_levels(), &with_project(input, warnings))
}

/// Print `warnings` at the levels the project sets ([LINT-LEVELS]) to stderr,
/// dropping allowed rules and, when `denied_only`, everything below `deny`.
/// A clean build prints nothing.
pub(crate) fn report(
    input: &CompilationInput,
    warnings: &[TypeWarning],
    denied_only: bool,
) -> Reported {
    let levels = input.lint_levels();
    let mut warnings = with_project(input, warnings);
    warnings.retain(|w| match levels.level(w.rule) {
        LintLevel::Allow => false,
        LintLevel::Deny => true,
        LintLevel::Info | LintLevel::Warn => !denied_only || LintLevels::memory_safety(w.rule),
    });
    in_source_order(&mut warnings);
    if let Some(text) = render(input, &warnings, &levels) {
        eprintln!("{text}");
    }
    counted(&levels, &warnings)
}

fn counted(levels: &LintLevels, warnings: &[TypeWarning]) -> Reported {
    let count = |level| {
        let at = warnings.iter().filter(|w| levels.level(w.rule) == level);
        at.count()
    };
    Reported {
        denied: count(LintLevel::Deny),
        warned: count(LintLevel::Warn),
    }
}

/// The whole warning block, or `None` when there is nothing to say.
pub(crate) fn render(
    input: &CompilationInput,
    warnings: &[TypeWarning],
    levels: &LintLevels,
) -> Option<String> {
    if warnings.is_empty() {
        return None;
    }
    let blocks: Vec<String> = group(input, warnings, levels)
        .into_iter()
        .map(|(file, listing)| block(&file, &listing))
        .collect();
    Some(format!(
        "{}\n{}",
        blocks.join("\n"),
        summary(warnings, levels)
    ))
}

/// One file's heading and its aligned listing.
fn block(file: &str, listing: &Listing) -> String {
    let width = listing
        .iter()
        .map(|(gutter, _)| gutter.len())
        .max()
        .unwrap_or_default();
    let lines = listing
        .iter()
        .map(|(gutter, message)| format!("  {gutter:>width$}  {message}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n{file}\n{lines}\n")
}

/// Group warnings by file, keeping each file's own source order.
fn group(
    input: &CompilationInput,
    warnings: &[TypeWarning],
    levels: &LintLevels,
) -> BTreeMap<String, Listing> {
    let mut grouped: BTreeMap<String, Listing> = BTreeMap::new();
    for warning in warnings {
        let (file, gutter) = locate(input, warning);
        grouped.entry(file).or_default().push((
            gutter,
            format!("{}: {}", label(levels.level(warning.rule)), warning.message),
        ));
    }
    grouped
}

/// A warning's file and `line:column` gutter, falling back to the unit's own
/// label for a warning inference could not anchor to a position.
fn locate(input: &CompilationInput, warning: &TypeWarning) -> (String, String) {
    match warning.position {
        Some(position) => {
            let (file, line, column) = input.location(position);
            (file, format!("{line}:{column}"))
        }
        None => (input.display_path().to_string(), String::from("-")),
    }
}

/// How a diagnostic at `level` is labelled.
const fn label(level: LintLevel) -> &'static str {
    match level {
        LintLevel::Deny => "error",
        LintLevel::Info => "info",
        LintLevel::Allow | LintLevel::Warn => "warning",
    }
}

/// The closing line: how many errors, warnings and notes there are and which
/// rules raised them.
fn summary(warnings: &[TypeWarning], levels: &LintLevels) -> String {
    let rules: BTreeSet<&str> = warnings.iter().map(|w| w.rule).collect();
    let count = |level| {
        warnings
            .iter()
            .filter(|w| levels.level(w.rule) == level)
            .count()
    };
    let (errors, infos) = (count(LintLevel::Deny), count(LintLevel::Info));
    let count = warnings.len() - errors - infos;
    let plural = if count == 1 { "" } else { "s" };
    let errors = match errors {
        0 => String::new(),
        1 => "1 error, ".to_owned(),
        n => format!("{n} errors, "),
    };
    let notes = if infos == 0 {
        String::new()
    } else {
        format!(", {infos} info")
    };
    format!(
        "{errors}{count} warning{plural}{notes} ({})",
        rules.into_iter().collect::<Vec<_>>().join(", ")
    )
}

#[cfg(test)]
mod tests;
