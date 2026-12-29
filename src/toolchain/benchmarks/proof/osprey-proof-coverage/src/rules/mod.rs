//! [CI-CODE-RULES] The rules of AGENTS.md that only a parser can hold: no test is skipped or deleted, no test that
//! cannot fail, no code that judges source by its text, and no function of 20 lines or more. Each file is parsed with
//! its own language's parser, here and in the base tree, and a finding that is new or grew fails [CI-RULE-DEBT].

pub mod cli;
pub(crate) mod compare;
pub(crate) mod flow;
mod osprey;
mod osprey_flow;
mod probes;
mod rust;
mod rust_flow;
mod rust_term;
mod script;
mod script_flow;
pub(crate) mod term;
mod tree;
mod tree_flow;

use flow::Step;
use std::collections::BTreeMap;

/// AGENTS.md: functions stay under this many lines of code.
pub(crate) const FUNCTION_LINES: u64 = 20;

/// Which rule a finding breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rule {
    /// A function of [`FUNCTION_LINES`] lines or more.
    LongFunction,
    /// A test that doesn't run, or stops before it has asked anything.
    SkippedTest,
    /// A test that passes whatever the code does.
    HollowTest,
    /// An assertion that holds whatever the code does.
    HollowAssertion,
    /// Code that searches source text for a piece of code.
    TextProbe,
    /// A file that its own language's parser refuses.
    Unreadable,
}

impl Rule {
    /// What the report says about a finding.
    #[must_use]
    pub(crate) const fn says(self) -> &'static str {
        match self {
            Self::LongFunction => "a function stays under 20 lines of code: split it",
            Self::SkippedTest => "a test always runs: take the skip out",
            Self::HollowTest => {
                "nothing in this test can fail: assert what the code does, on every path"
            }
            Self::HollowAssertion => "this assertion holds whatever the code does",
            Self::TextProbe => "ask the syntax tree, never the text of the source",
            Self::Unreadable => "its parser can't read it, so no rule can be checked",
        }
    }
}

/// One break of a rule, in one function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Finding {
    /// The rule it breaks.
    pub rule: Rule,
    /// The file, from the root of the repository.
    pub file: String,
    /// The function or test that holds it.
    pub name: String,
    /// Its lines, or how often it breaks the rule.
    pub size: u64,
}

/// A function or a test, as its steps.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// Its name; a method's stands without its type.
    pub name: String,
    /// What it does, as far as the rules ask.
    pub steps: Vec<Step>,
}

/// What one file holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Source {
    /// Findings that the file settles by itself.
    pub found: Vec<(Rule, String, u64)>,
    /// Its functions, which a test may ask through.
    pub helpers: Vec<Body>,
    /// Its tests.
    pub tests: Vec<Body>,
}

impl Source {
    /// Notes `size` breaks of `rule` in `name`.
    pub(crate) fn note(&mut self, rule: Rule, name: &str, size: u64) {
        if size > 0 {
            self.found.push((rule, name.to_owned(), size));
        }
    }

    /// Notes where source is judged by its text.
    pub(crate) fn probes(&mut self, name: &str, count: u64) {
        self.note(Rule::TextProbe, name, count);
    }

    /// Notes a function that is too long.
    pub(crate) fn measure(&mut self, name: &str, lines: u64) {
        if lines >= FUNCTION_LINES {
            self.note(Rule::LongFunction, name, lines);
        }
    }

    /// Keeps a function that tests may ask through, and notes its assertions that ask nothing.
    pub(crate) fn helper(&mut self, name: &str, steps: Vec<Step>) {
        self.note(Rule::HollowAssertion, name, flow::hollow(&steps));
        let name = name.to_owned();
        self.helpers.push(Body { name, steps });
    }

    /// Notes what a test's steps give away, and keeps them.
    pub(crate) fn test(&mut self, name: String, steps: Vec<Step>) {
        self.note(Rule::SkippedTest, &name, flow::skips(&steps));
        self.tests.push(Body { name, steps });
    }
}

/// The language that a file's rules are read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Language {
    /// Rust.
    Rust,
    /// JavaScript and TypeScript.
    Script,
    /// Every flavor of Osprey.
    Osprey,
    /// C, whose tests are Rust's and Make's business.
    C,
}

/// The language of `path`, or none that these rules read.
#[must_use]
pub(crate) fn language(path: &str, source: &str) -> Option<Language> {
    let ending = path.rsplit_once('.')?.1;
    let marked = osprey_syntax::flavor_marker(source).is_some();
    let osprey_script = ending == "ts" && path.starts_with("src/osprey/");
    if osprey_script || (marked && matches!(ending, "py" | "ts" | "dart" | "clj")) {
        return Some(Language::Osprey);
    }
    match ending {
        "rs" => Some(Language::Rust),
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "jsx" => Some(Language::Script),
        "osp" | "ospml" => Some(Language::Osprey),
        "c" | "h" | "m" => Some(Language::C),
        _ => None,
    }
}

/// Everything the rules ask of one file.
#[must_use]
pub(crate) fn read(path: &str, source: &str) -> Source {
    let read = match language(path, source) {
        Some(Language::Rust) => rust::read(path, source),
        Some(Language::Script) => script::read(path, source),
        Some(Language::Osprey) => osprey::read(path, source),
        Some(Language::C) => Ok(c(source)),
        None => Ok(Source::default()),
    };
    read.unwrap_or_else(|why| Source {
        found: vec![(Rule::Unreadable, why, 1)],
        ..Source::default()
    })
}

fn c(source: &str) -> Source {
    let mut found = Source::default();
    for one in crate::c_source::definitions(source) {
        found.measure(&one.name, one.lines);
    }
    found.probes("the file", probes::in_c(source));
    found
}

/// Every finding of a tree, and how many tests each language has.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    /// Its findings, by file.
    pub findings: Vec<Finding>,
    /// Its tests that run.
    pub tests: BTreeMap<Language, usize>,
}

/// The findings of `files`, each a path, its source and what [`read`] made of it.
#[must_use]
pub(crate) fn judge(files: &[(String, Language, Source)]) -> Tree {
    let mut tree = Tree::default();
    for language in [
        Language::Rust,
        Language::Script,
        Language::Osprey,
        Language::C,
    ] {
        let own: Vec<_> = files.iter().filter(|(_, of, _)| *of == language).collect();
        let askers = flow::askers(&own.iter().flat_map(|(_, _, source)| &source.helpers));
        for (path, _, source) in &own {
            tree.findings.extend(findings(path, source, &askers));
        }
        let count = own.iter().map(|(_, _, source)| source.tests.len()).sum();
        tree.tests.extend([(language, count)]);
    }
    tree
}

fn findings<'a>(
    path: &'a str,
    source: &'a Source,
    askers: &'a flow::Askers,
) -> impl Iterator<Item = Finding> + 'a {
    let tests = source.tests.iter();
    let hollow = tests
        .filter(|test| !flow::can_fail(&test.steps, askers))
        .map(|test| (Rule::HollowTest, test.name.clone(), 1));
    let all = source.found.iter().cloned().chain(hollow);
    all.map(|(rule, name, size)| Finding {
        rule,
        file: path.to_owned(),
        name,
        size,
    })
}
