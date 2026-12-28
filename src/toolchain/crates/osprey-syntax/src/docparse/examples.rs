//! The fences of an `# Examples` section. Implements [DOC-DOCTEST-HARNESS] and
//! [DOC-EXAMPLE-FLAVORS].

use crate::Flavor;
use osprey_ast::DocExample;

/// What an `output` fence with no example before it is reported as.
const ORPHANED_OUTPUT: &str = "an `output` fence follows no example, so its expected output \
    is never compared; put it directly after the ```osprey fence it belongs to";

/// Extract the example fences, each optionally followed by an ```output```
/// fence, into [`DocExample`]s. Implements [DOC-DOCTEST-HARNESS].
///
/// Every fence's body is consumed whole, whatever its label, so a line inside
/// one is never mistaken for the opener of another. An `output` fence reached
/// on its own belongs to no example: it is returned as a problem rather than
/// dropped, because dropping it is how a wrong expectation used to pass.
pub(super) fn parse_examples(content: &str) -> (Vec<DocExample>, Vec<String>) {
    let mut examples = Vec::new();
    let mut problems = Vec::new();
    let mut lines = content.lines().peekable();
    while let Some(line) = lines.next() {
        match fence_label(line) {
            None => {}
            Some("output") => {
                drop(collect_fence(&mut lines));
                problems.push(ORPHANED_OUTPUT.to_owned());
            }
            Some(label) => match example_label(label) {
                Some(label) => examples.extend(twins(label, &mut lines)),
                None => drop(collect_fence(&mut lines)),
            },
        }
    }
    (examples, problems)
}

/// What an example fence's label says: the flavor it names, if any, and whether
/// the example is native only.
type Label = (Option<Flavor>, bool);

/// `osprey` is an example in the flavor of the file that documents it. A label
/// that names a flavor picks that flavor in any file, and `ospml` is ML's too.
/// ` native` after either marks an example that needs native capabilities.
/// `None` is a fence that shows something else. Implements
/// [DOC-EXAMPLE-FLAVORS].
fn example_label(label: &str) -> Option<Label> {
    let (label, native) = label
        .strip_suffix("native")
        .map_or((label, false), |rest| (rest.trim_end(), true));
    let flavor = match label {
        "osprey" => None,
        "ospml" => Some(Flavor::Ml),
        _ => Some(label.strip_prefix("osprey-")?.parse().ok()?),
    };
    Some((flavor, native))
}

/// The example whose opening fence was just read, and the twins that follow it:
/// fences that each name another flavor, with nothing between them. The
/// `output` fence after the last one belongs to all of them.
fn twins<'a, I: Iterator<Item = &'a str>>(
    first: Label,
    lines: &mut std::iter::Peekable<I>,
) -> Vec<DocExample> {
    let mut labels = vec![first];
    let mut codes = vec![collect_fence(lines)];
    while let Some(label) = next_twin(&labels, lines) {
        let _ = lines.next();
        labels.push(label);
        codes.push(collect_fence(lines));
    }
    let expected = output_after(lines);
    let last = codes.len().saturating_sub(1);
    let examples = labels.into_iter().zip(codes).enumerate();
    examples
        .map(|(at, ((flavor, native_only), code))| DocExample {
            code,
            flavor: flavor.map(|flavor| flavor.to_string()),
            twin: at < last,
            run: expected.is_some(),
            expected_output: expected.clone(),
            native_only,
        })
        .collect()
}

/// The label of the next fence when it shows the example that `labels` do, in a
/// flavor none of them names.
fn next_twin<'a, I: Iterator<Item = &'a str>>(
    labels: &[Label],
    lines: &mut std::iter::Peekable<I>,
) -> Option<Label> {
    skip_blank(lines);
    let next = lines.peek().and_then(|line| fence_label(line))?;
    let next = example_label(next).filter(|(flavor, _)| flavor.is_some())?;
    let named = |(flavor, _): &Label| flavor.is_some() && *flavor != next.0;
    labels.iter().all(named).then_some(next)
}

fn skip_blank<'a, I: Iterator<Item = &'a str>>(lines: &mut std::iter::Peekable<I>) {
    while lines.next_if(|line| line.trim().is_empty()).is_some() {}
}

/// The `output` fence directly after an example. Blank lines may separate the
/// two — that is ordinary Markdown — but nothing else may: prose in between
/// leaves the example compile-only and the fence an orphan the caller reports.
fn output_after<'a, I: Iterator<Item = &'a str>>(
    lines: &mut std::iter::Peekable<I>,
) -> Option<String> {
    skip_blank(lines);
    if lines.peek().and_then(|line| fence_label(line)) != Some("output") {
        return None;
    }
    let _ = lines.next();
    Some(collect_fence(lines))
}

/// The info string of a line that opens a fenced block, tolerant of leading
/// indentation; `None` for any other line.
fn fence_label(line: &str) -> Option<&str> {
    line.trim_start().strip_prefix("```").map(str::trim)
}

/// Collect fenced-block lines until the closing fence; the iterator is left
/// just past that fence.
fn collect_fence<'a, I: Iterator<Item = &'a str>>(lines: &mut std::iter::Peekable<I>) -> String {
    let mut body: Vec<&str> = Vec::new();
    for l in lines.by_ref() {
        if l.trim_start().starts_with("```") {
            break;
        }
        body.push(l);
    }
    body.join("\n")
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test assertions: an out-of-bounds index is a test failure, not a production panic"
)]
mod tests {
    use crate::docparse::parse_doc;
    use osprey_ast::{DocExample, DocScope};

    #[test]
    fn doctest_fences_extract_with_expected_output() {
        // [DOC-DOCTEST-HARNESS] the model retains code, output, and run mode.
        let raw = "Doubles.\n\n# Examples\n```osprey\nprint(double(21))\n```\n```output\n42\n```";
        let d = parse_doc(raw, DocScope::Outer);
        assert_eq!(d.examples.len(), 1);
        assert_eq!(d.examples[0].code, "print(double(21))");
        assert_eq!(d.examples[0].expected_output.as_deref(), Some("42"));
        assert!(d.examples[0].run);
    }

    #[test]
    fn ml_labelled_fences_are_examples_like_osprey_ones() {
        // [DOC-DOCTEST-HARNESS] the spec spells an ML snippet ```osprey-ml, so
        // that label and the `ospml` extension both open an example.
        for label in ["osprey-ml", "ospml"] {
            let raw = format!(
                "Doubles.\n\n# Examples\n```{label}\nprint (double 2)\n```\n```output\n4\n```"
            );
            let d = parse_doc(&raw, DocScope::Outer);
            assert_eq!(d.examples.len(), 1, "{label}");
            assert_eq!(
                d.examples[0].expected_output.as_deref(),
                Some("4"),
                "{label}"
            );
            assert!(d.examples[0].run, "{label}");
            assert!(d.example_problems.is_empty(), "{label}");
        }
    }

    #[test]
    fn blank_lines_may_separate_an_example_from_its_output() {
        // [DOC-DOCTEST-HARNESS] a blank line before ```output is ordinary
        // Markdown; it must not quietly make the example compile-only.
        let raw = "Adds.\n\n# Examples\n```osprey\nprint(add(1, 2))\n```\n\n\n```output\n3\n```";
        let d = parse_doc(raw, DocScope::Outer);
        assert_eq!(d.examples.len(), 1);
        assert_eq!(d.examples[0].expected_output.as_deref(), Some("3"));
        assert!(d.examples[0].run);
        assert_eq!(d.example_problems, Vec::<String>::new());
    }

    #[test]
    fn an_output_fence_no_example_precedes_is_reported_not_dropped() {
        // [DOC-DOCTEST-HARNESS] an unlabelled fence, or prose, before
        // ```output leaves that output belonging to nothing. Dropping it is how
        // a wrong expectation passed the gate.
        for raw in [
            "Adds.\n\n# Examples\n```\nprint(add(1, 2))\n```\n```output\n3\n```",
            "Adds.\n\n# Examples\n```osprey\nprint(add(1, 2))\n```\nIt prints:\n```output\n3\n```",
        ] {
            let d = parse_doc(raw, DocScope::Outer);
            assert_eq!(d.example_problems.len(), 1, "{raw}");
            assert!(d.example_problems[0].contains("`output` fence"), "{raw}");
            assert!(d.examples.iter().all(|example| !example.run), "{raw}");
        }
    }

    /// The examples of a section, each as its flavor, its first line of code,
    /// its output, and `twin`/`native` where they hold.
    fn shown(section: &str) -> Vec<String> {
        let examples =
            parse_doc(&format!("Adds.\n\n# Examples\n{section}"), DocScope::Outer).examples;
        let show = |example: &DocExample| {
            assert_eq!(example.run, example.expected_output.is_some());
            format!(
                "{} {} {}{}{}",
                example.flavor.as_deref().unwrap_or("file"),
                example.code,
                example.expected_output.as_deref().unwrap_or("-"),
                if example.twin { " twin" } else { "" },
                if example.native_only { " native" } else { "" },
            )
        };
        examples.iter().map(show).collect()
    }

    fn fence(label: &str, code: &str) -> String {
        format!("```{label}\n{code}\n```\n")
    }

    #[test]
    fn a_label_names_the_flavor_of_its_own_example_and_no_other() {
        // [DOC-EXAMPLE-FLAVORS]
        for (label, flavor) in [
            ("osprey", "file"),
            ("osprey-ml", "ml"),
            ("ospml", "ml"),
            ("osprey-python", "python"),
            ("osprey-typescript", "typescript"),
            ("osprey-dart", "dart"),
            ("osprey-default", "default"),
        ] {
            assert_eq!(shown(&fence(label, "a")), [format!("{flavor} a -")]);
            let native = fence(&format!("{label} native"), "a");
            assert_eq!(shown(&native), [format!("{flavor} a - native")]);
            let own = [
                fence(label, "a"),
                fence("output", "1"),
                fence("osprey", "b"),
            ]
            .concat();
            assert_eq!(
                shown(&own),
                [format!("{flavor} a 1"), "file b -".to_owned()]
            );
        }
        for label in [
            "",
            "sh",
            "python",
            "native",
            "osprey-",
            "osprey-ruby",
            "Osprey",
            "ospml-x",
        ] {
            assert_eq!(shown(&fence(label, "a")), Vec::<String>::new(), "{label}");
        }
    }

    #[test]
    fn twins_name_different_flavors_with_nothing_between_and_share_one_output() {
        // [DOC-EXAMPLE-FLAVORS]
        let (ml, py, ts) = (
            fence("osprey-ml", "a"),
            fence("osprey-python", "b"),
            fence("osprey-typescript", "c"),
        );
        let (out, file) = (fence("output", "1"), fence("osprey", "d"));
        let rows: [(&[&str], &[&str]); 9] = [
            (&[&ml, &py, &out], &["ml a 1 twin", "python b 1"]),
            (
                &[&ml, "\n\n", &py, "\n", &ts, "\n", &out],
                &["ml a 1 twin", "python b 1 twin", "typescript c 1"],
            ),
            (&[&ml, &py], &["ml a - twin", "python b -"]),
            // Its own output ends an example.
            (&[&ml, &out, &py, &out], &["ml a 1", "python b 1"]),
            // The same flavor twice is two examples, and so is prose between.
            (&[&ml, &ml, &out], &["ml a -", "ml a 1"]),
            (
                &[&ml, &py, &ml, &out],
                &["ml a - twin", "python b -", "ml a 1"],
            ),
            (&[&ml, "In Python:\n", &py, &out], &["ml a -", "python b 1"]),
            // A label that names no flavor has no twin.
            (&[&file, &py, &out], &["file d -", "python b 1"]),
            (&[&ml, &file, &out], &["ml a -", "file d 1"]),
        ];
        for (fences, expected) in rows {
            assert_eq!(shown(&fences.concat()), expected, "{fences:?}");
        }
    }
}
