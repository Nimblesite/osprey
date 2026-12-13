//! Source warnings and their proven edits share one analysis result.
//! Implements [LSP-CODE-ACTIONS-ANNOTATIONS].

use lspkit::vfs::PositionEncoding;
use lspkit_server::Diagnostic;
use osprey_ast::Position;
use osprey_syntax::{AnnotationEdit, AnnotationTarget};
use osprey_types::{RedundantAnnotation, RedundantTarget};

use crate::model::{Span, TextChange};

#[derive(Debug, Default)]
pub(crate) struct Analysis {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) fixes: Vec<Fix>,
    /// Other sources whose load errors block this file: reported on their own
    /// lines, so the server publishes them too (#475).
    pub(crate) owners: Vec<std::path::PathBuf>,
}

#[derive(Debug)]
pub(crate) struct Fix {
    pub(crate) diagnostic: Diagnostic,
    pub(crate) edits: Vec<TextChange>,
    pub(crate) signature: bool,
}

impl From<Vec<Diagnostic>> for Analysis {
    fn from(diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            diagnostics,
            fixes: Vec::new(),
            owners: Vec::new(),
        }
    }
}

/// A project's warnings, proved once for the whole program. Every open file
/// then selects the ones that land in it, rather than re-proving the project.
/// Implements [LSP-PROJECT-BATCH].
#[derive(Debug)]
pub(crate) struct Warnings {
    pub(crate) redundant: Vec<RedundantAnnotation>,
    pub(crate) unused: Vec<osprey_types::UnusedSymbol>,
    pub(crate) callbacks: Vec<osprey_types::TypeWarning>,
    pub(crate) result_statements: Vec<osprey_types::TypeWarning>,
}

impl Warnings {
    /// No warnings at all, for a program whose type errors mean none are read.
    pub(crate) fn none() -> Self {
        Self {
            redundant: Vec::new(),
            unused: Vec::new(),
            callbacks: Vec::new(),
            result_statements: Vec::new(),
        }
    }

    /// Warnings proved directly from a `CheckedProgram`, reusing its baseline
    /// solve without repeating whole-program inference ([ANALYZER-PERF-LSP]).
    pub(crate) fn of_checked(
        checked: &osprey_types::CheckedProgram,
        contract: &dyn Fn(&str) -> bool,
    ) -> Self {
        Self {
            redundant: checked.redundant_annotation_sites(|_| true, contract),
            unused: checked.unused_symbols_for(contract),
            callbacks: checked.redundant_callbacks(),
            result_statements: checked.unused_result_statements().to_vec(),
        }
    }

    /// The cheap advice alone, reusing `checked`'s source solve without
    /// running the redundancy proof ([LSP-MEMORY-RETENTION]).
    pub(crate) fn unproved_checked(
        checked: &osprey_types::CheckedProgram,
        contract: &dyn Fn(&str) -> bool,
    ) -> Self {
        Self {
            unused: checked.unused_symbols_for(contract),
            result_statements: checked.unused_result_statements().to_vec(),
            ..Self::none()
        }
    }
}

impl Analysis {
    pub(crate) fn add_warnings_checked(
        &mut self,
        source: &str,
        checked: &osprey_types::CheckedProgram,
        flavor: osprey_syntax::Flavor,
        encoding: PositionEncoding,
        locate: &impl Fn(Position) -> Option<Position>,
    ) {
        self.add_project_warnings(
            source,
            &Warnings::of_checked(checked, &|_| false),
            flavor,
            encoding,
            locate,
        );
    }

    /// The same warnings from an analysis someone else already paid for.
    /// A site is reported here only when its position lands in this file, which
    /// is what the per-file oracle call used to decide.
    pub(crate) fn add_project_warnings(
        &mut self,
        source: &str,
        warnings: &Warnings,
        flavor: osprey_syntax::Flavor,
        encoding: PositionEncoding,
        locate: &impl Fn(Position) -> Option<Position>,
    ) {
        let edits = osprey_syntax::annotation_edits(source, flavor);
        for site in &warnings.redundant {
            if site.warning.position.and_then(locate).is_none() {
                continue;
            }
            let mut site = site.clone();
            site.warning.position = site.warning.position.and_then(locate);
            site.annotation_position = site.annotation_position.and_then(locate);
            self.add_annotation(source, &site, &edits, encoding);
        }
        self.add_unused(source, &warnings.unused, flavor, encoding, locate);
        for warning in warnings.callbacks.iter().chain(&warnings.result_statements) {
            if let Some(position) = warning.position.and_then(locate) {
                self.diagnostics.push(crate::diagnostics::warning(
                    source,
                    position,
                    &warning.message,
                    warning.rule,
                    encoding,
                ));
            }
        }
    }

    fn add_unused(
        &mut self,
        source: &str,
        unused: &[osprey_types::UnusedSymbol],
        flavor: osprey_syntax::Flavor,
        encoding: PositionEncoding,
        locate: &impl Fn(Position) -> Option<Position>,
    ) {
        let ranges = osprey_syntax::binding_ranges(source, flavor);
        for symbol in unused {
            let Some(owner_position) = symbol.owner_position.and_then(locate) else {
                continue;
            };
            let anchor = symbol
                .warning
                .position
                .and_then(locate)
                .unwrap_or(owner_position);
            let mut diagnostic = crate::diagnostics::warning(
                source,
                anchor,
                &symbol.warning.message,
                symbol.warning.rule,
                encoding,
            );
            if let Some(span) = ranges
                .iter()
                .find(|r| {
                    r.owner_position == Some(owner_position)
                        && r.name == symbol.name
                        && r.occurrence == symbol.occurrence
                        && binding_kind_matches(r.kind, symbol.kind)
                })
                .and_then(|r| byte_span(source, &r.range, encoding))
            {
                diagnostic.range = span;
            } else if flavor == osprey_syntax::Flavor::TypeScript
                && symbol.kind == osprey_types::UnusedKind::Variable
                && ts_binding_starts_here(source, diagnostic.range.0, anchor.column, &symbol.name)
            {
                diagnostic.range.3 =
                    diagnostic.range.1 + crate::text::measure(&symbol.name, encoding);
            }
            self.diagnostics.push(diagnostic);
        }
    }

    fn add_annotation(
        &mut self,
        source: &str,
        site: &RedundantAnnotation,
        candidates: &[AnnotationEdit],
        encoding: PositionEncoding,
    ) {
        let candidate = candidates
            .iter()
            .find(|candidate| matches_site(site, candidate));
        let range = candidate.and_then(|edit| byte_span(source, &edit.highlight, encoding));
        let mut diagnostic = crate::diagnostics::warning(
            source,
            site.warning.position.unwrap_or_default(),
            &site.warning.message,
            site.warning.rule,
            encoding,
        );
        diagnostic.range = range.unwrap_or(diagnostic.range);
        if let Some(candidate) = candidate
            && let Some(edits) = changes(source, candidate, encoding)
        {
            self.fixes.push(Fix {
                diagnostic: diagnostic.clone(),
                edits,
                signature: candidate.target == AnnotationTarget::Signature,
            });
        }
        self.diagnostics.push(diagnostic);
    }
}

fn matches_site(site: &RedundantAnnotation, candidate: &AnnotationEdit) -> bool {
    match site.annotation_position {
        Some(position) => position == candidate.position,
        None => {
            site.warning.position == Some(candidate.owner_position)
                && targets_match(&site.target, &candidate.target)
        }
    }
}

fn targets_match(left: &RedundantTarget, right: &AnnotationTarget) -> bool {
    match (left, right) {
        (RedundantTarget::Signature, AnnotationTarget::Signature)
        | (RedundantTarget::Return, AnnotationTarget::Return)
        | (RedundantTarget::Binding, AnnotationTarget::Binding) => true,
        (
            RedundantTarget::Parameter { name, index },
            AnnotationTarget::Parameter {
                name: other,
                index: slot,
            },
        ) => name == other && index == slot,
        _ => false,
    }
}

fn changes(
    source: &str,
    edit: &AnnotationEdit,
    encoding: PositionEncoding,
) -> Option<Vec<TextChange>> {
    edit.edits
        .iter()
        .map(|change| {
            Some(TextChange {
                range: byte_span(source, &change.range, encoding)?,
                new_text: change.new_text.clone(),
            })
        })
        .collect()
}

pub(crate) fn byte_span(
    source: &str,
    range: &std::ops::Range<usize>,
    encoding: PositionEncoding,
) -> Option<Span> {
    let start = byte_position(source, range.start, encoding)?;
    let end = byte_position(source, range.end, encoding)?;
    (range.start <= range.end).then_some((start.0, start.1, end.0, end.1))
}

fn byte_position(source: &str, offset: usize, encoding: PositionEncoding) -> Option<(u32, u32)> {
    let prefix = source.get(..offset)?;
    let line = u32::try_from(prefix.bytes().filter(|byte| *byte == b'\n').count()).ok()?;
    Some((
        line,
        crate::text::measure(prefix.rsplit('\n').next()?, encoding),
    ))
}

fn ts_binding_starts_here(source: &str, line: u32, column: u32, name: &str) -> bool {
    let (Ok(l), Ok(c)) = (usize::try_from(line), usize::try_from(column)) else {
        return false;
    };
    source
        .lines()
        .nth(l)
        .and_then(|text| text.get(c..))
        .and_then(|rest| rest.strip_prefix(name))
        .is_some_and(|rest| rest.trim_start().starts_with(['=', ':']))
}

fn binding_kind_matches(left: osprey_syntax::BindingKind, right: osprey_types::UnusedKind) -> bool {
    use osprey_syntax::BindingKind as Source;
    use osprey_types::UnusedKind as Typed;
    matches!(
        (left, right),
        (Source::Variable, Typed::Variable)
            | (Source::Parameter, Typed::Parameter)
            | (Source::PatternBinding, Typed::PatternBinding)
            | (Source::HandlerParameter, Typed::HandlerParameter)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarding_callbacks_warn_on_both_source_flavors() {
        let programs = [
            (
                "osp",
                "fn work() = 41\nfn run(callback) = callback()\nprint(run(|| => work()))\n",
            ),
            (
                "ospml",
                "work () = 41\nrun callback = callback ()\nprint (run (\\() => work ()))\n",
            ),
        ];
        for (extension, source) in programs {
            let analysis = crate::diagnostics::analyze(
                source,
                &format!("forwarding.{extension}"),
                PositionEncoding::Utf16,
            );
            let found: Vec<_> = analysis
                .diagnostics
                .iter()
                .filter(|warning| warning.code.as_deref() == Some("redundant-callback"))
                .collect();
            assert_eq!(found.len(), 1, "{extension}: {analysis:?}");
            let found = found.first().expect("one redundant-callback warning");
            assert_eq!(found.range.0, 2, "callback line in {extension}");
            assert!(
                found.message.contains("work"),
                "name the direct replacement"
            );
            let wire =
                crate::wire::publish_diagnostics("file:///forwarding", &analysis.diagnostics);
            let warnings = wire
                .get("diagnostics")
                .and_then(serde_json::Value::as_array)
                .expect("diagnostics array");
            let callback = warnings
                .iter()
                .find(|d| d["code"] == "redundant-callback")
                .expect("callback");
            assert_eq!(callback["severity"], 2);
            assert_eq!(callback["tags"], serde_json::json!([1]));
        }
    }

    #[test]
    fn callbacks_that_supply_arguments_are_not_redundant() {
        let source =
            "fn work(value) = value\nfn run(callback) = callback()\nprint(run(|| => work(41)))\n";
        let analysis =
            crate::diagnostics::analyze(source, "arguments.osp", PositionEncoding::Utf16);
        assert!(analysis.diagnostics.is_empty(), "{analysis:?}");
    }

    #[test]
    fn unused_findings_have_exact_binder_ranges_and_never_deletion_actions() {
        let source = "type Pair = { left: int, right: int }\nfn pick(used, ignored) = {\n let unused = 7\n let pair = Pair { left: used, right: 2 }\n match pair { { left, right } => left }\n}\n";
        let analysis = crate::diagnostics::analyze(source, "unused.osp", PositionEncoding::Utf16);
        let findings: Vec<_> = analysis
            .diagnostics
            .iter()
            .map(|d| (d.code.as_deref(), d.message.as_str(), d.range))
            .collect();
        assert_eq!(
            findings,
            [
                (
                    Some("unused-parameter"),
                    "The parameter `ignored` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_ignored`.",
                    (1, 14, 1, 21)
                ),
                (
                    Some("unused-variable"),
                    "The variable `unused` is never used. Remove it.",
                    (2, 5, 2, 11)
                ),
                (
                    Some("unused-pattern-binding"),
                    "The pattern binding `right` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there.",
                    (4, 22, 4, 27)
                ),
            ]
        );
        assert!(analysis.fixes.is_empty());
        let wire = crate::wire::publish_diagnostics("file:///unused.osp", &analysis.diagnostics);
        for diagnostic in wire
            .get("diagnostics")
            .and_then(serde_json::Value::as_array)
            .expect("diagnostics")
        {
            assert_eq!(diagnostic["severity"], 2);
            assert_eq!(diagnostic["source"], "osprey");
            assert_eq!(diagnostic["tags"], serde_json::json!([1]));
        }
    }

    #[test]
    fn used_names_and_handler_captures_do_not_mask_unused_operation_parameters() {
        let source = "effect Pick { choose: fn(int, int) -> int }\nfn run(seed) = {\n    handle Pick {\n        choose first second => first\n    }\n    await (spawn (perform Pick.choose(seed, 2)))\n}\nlet result = run(7)\n";
        let analysis = crate::diagnostics::analyze(source, "unused.osp", PositionEncoding::Utf16);
        assert_eq!(analysis.diagnostics.len(), 1, "{analysis:?}");
        let diagnostic = analysis.diagnostics.first().expect("one warning");
        assert_eq!(diagnostic.code.as_deref(), Some("unused-handler-parameter"));
        assert_eq!(
            diagnostic.message,
            "The parameter `second` of handler `Pick.choose` is never used. Remove it. Only if the operation's signature requires it, rename it `_second`."
        );
        assert_eq!(diagnostic.range, (3, 21, 3, 27));
        assert!(analysis.fixes.is_empty());
    }

    #[test]
    fn escaped_paths_and_current_sibling_buffers_control_the_safe_set() {
        let root = std::env::temp_dir().join(format!("osprey warnings {}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).expect("project directory");
        std::fs::write(root.join("osprey.toml"), "[project]\nname = \"warnings\"\nsource_roots = [\"src\"]\ndefault_namespace = \"review\"\nentry = \"src/main.ospml\"\n").expect("manifest");
        let main = "import review::Helper\ndecorate : string -> string\ndecorate text = Helper::suffix text\nprint (decorate \"x\")\n";
        let helper = "module Helper\n    export suffix text = text + \"!\"\n";
        std::fs::write(root.join("src/main.ospml"), main).expect("entry source");
        std::fs::write(root.join("src/helper.ospml"), helper).expect("helper source");
        let uri = lspkit_server::uri::path_to_uri(&root.join("src/main.ospml")).expect("entry URI");
        let sibling = lspkit::vfs::DocumentUri::new(
            lspkit_server::uri::path_to_uri(&root.join("src/helper.ospml")).expect("sibling URI"),
        );
        let vfs = lspkit::vfs::Vfs::new(PositionEncoding::Utf16);
        let analyze = || crate::diagnostics::analyze_live(main, &uri, vfs.encoding(), Some(&vfs));
        assert_eq!(analyze().fixes.len(), 1, "{:?}", analyze());
        // Each live-sibling state must forbid the speculative erasure. The
        // open-and-recheck pair is one named operation so a future state
        // cannot drift into checking something else.
        let live_sibling_forbids = |version: i32, text: &str, why: &str| {
            vfs.open(
                sibling.clone(),
                text,
                lspkit::vfs::DocumentVersion::new(version),
            );
            assert!(analyze().fixes.is_empty(), "{why}");
        };
        live_sibling_forbids(
            1,
            "module Helper\n    export suffix text = text\n",
            "the signature becomes necessary with the live generic helper",
        );
        live_sibling_forbids(
            2,
            "module Helper\n    export suffix text = unknown\n",
            "invalid live sibling forbids speculative erasure",
        );
        live_sibling_forbids(
            3,
            "module Helper\n    export suffix text = (\n",
            "unparseable live sibling forbids speculative erasure",
        );
        vfs.close(&sibling);
        assert_eq!(
            analyze().fixes.len(),
            1,
            "closing the buffer returns to the valid saved helper"
        );
        std::fs::remove_dir_all(&root).expect("remove own project fixture");
    }

    #[test]
    fn top_level_pattern_warnings_retain_exact_ranges_in_both_flavors() {
        for (path, source, ranges) in [
            (
                "top.osp",
                "match 1 { unused => print(\"a\") }\nmatch 2 { unused => print(\"b\") }\n",
                vec![(0, 10, 0, 16), (1, 10, 1, 16)],
            ),
            (
                "top.ospml",
                "match 1\n    unused => print \"a\"\nmatch 2\n    unused => print \"b\"\n",
                vec![(1, 4, 1, 10), (3, 4, 3, 10)],
            ),
            (
                "fragment.osp",
                "print(\"🦅\\n${match 1 { unused => 2 }}\")\n",
                vec![(0, 23, 0, 29)],
            ),
            (
                "fragment.ospml",
                "print \"🦅\\n${match 1\\n    unused => 2}\"\n",
                vec![(0, 26, 0, 32)],
            ),
        ] {
            let analysis = crate::diagnostics::analyze(source, path, PositionEncoding::Utf16);
            assert_eq!(
                analysis.diagnostics.len(),
                ranges.len(),
                "{path}\n{analysis:?}"
            );
            assert!(analysis.fixes.is_empty());
            for (diagnostic, range) in analysis.diagnostics.iter().zip(ranges) {
                assert_eq!(diagnostic.code.as_deref(), Some("unused-pattern-binding"));
                assert_eq!(
                    diagnostic.message,
                    "The pattern binding `unused` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there."
                );
                assert_eq!(diagnostic.range, range, "{path}");
                assert_eq!(diagnostic.source.as_deref(), Some("osprey"));
                assert_eq!(diagnostic.severity, lspkit_server::Severity::Warning);
            }
        }
    }
}
