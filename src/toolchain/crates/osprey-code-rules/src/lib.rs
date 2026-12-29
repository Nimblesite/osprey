//! [CI-CODE-RULES] The rules of AGENTS.md that only a parser can hold: no test is skipped or deleted, no test that
//! cannot fail, no code that judges source by its text, and no function of 20 lines or more. Each file is parsed with
//! its own language's parser, here and in the base tree, and a finding that is new or grew fails [CI-RULE-DEBT].

pub(crate) mod asked;
pub mod c_source;
pub mod cli;
pub(crate) mod compare;
mod crates;
pub(crate) mod flow;
mod helpers;
mod likeness;
mod limits;
pub mod lines;
mod macros_kept;
mod osprey;
mod osprey_flow;
mod osprey_shape;
mod probes;
mod reach;
mod rust;
mod rust_asks;
mod rust_calls;
mod rust_cfg;
mod rust_flow;
mod rust_macros;
mod rust_names;
mod rust_own;
mod rust_shape;
mod rust_sizes;
mod rust_term;
mod script;
mod script_asks;
mod script_flow;
mod script_own;
mod script_shape;
mod shape;
mod shown;
mod subjects;
pub(crate) mod term;
mod tests_kept;
mod trace;
mod tree;
mod tree_flow;

use asked::Asked;
use crates::{Crates, Module};
use flow::Step;
use helpers::Helpers;
use likeness::Words;
use limits::Numbers;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use tests_kept::Tests;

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

impl Finding {
    fn of(file: &str, (rule, name, size): (Rule, String, u64)) -> Self {
        let file = file.to_owned();
        Self {
            rule,
            file,
            name,
            size,
        }
    }
}

/// A function or a test, as its steps.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// Its name; a method's stands without its type.
    pub name: String,
    /// What it does, as far as the rules ask.
    pub steps: Vec<Step>,
    /// Its parameters by their places; empty where one has no name.
    pub params: Vec<String>,
}

/// A function that is no part of a test.
#[derive(Debug, Clone)]
pub(crate) struct Shipped {
    name: String,
    /// The hash of what it does.
    body: u64,
    words: Words,
    calls: BTreeSet<String>,
}

/// The modules of a file of tests, as far as they say what a name in it means.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scopes {
    /// The functions in a module that stands in the file, as `module::name`.
    pub inner: BTreeSet<String>,
    /// The modules whose every name it takes in.
    pub whole: BTreeSet<String>,
}

/// How a macro is written that tests may ask through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Written {
    /// The hash of its rules.
    text: u64,
    /// Its body can be read as a function's.
    is_read: bool,
    /// It holds an assertion or a panic.
    asks: bool,
    /// It writes tests.
    tests: bool,
}

/// What a macro is given in all its calls, each piece by its hash and its first name.
type Rows = Vec<(u64, String)>;

/// What one file holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Source {
    /// Findings that the file settles by itself.
    pub found: Vec<(Rule, String, u64)>,
    /// Its functions, which a test may ask through.
    pub helpers: Vec<Body>,
    /// Its macros that tests may ask through.
    pub macros: BTreeMap<String, Written>,
    /// What it gives to macros that may write tests.
    pub rows: BTreeMap<String, Rows>,
    /// Its tests.
    pub tests: Vec<Body>,
    /// The Rust files it hands on to.
    pub modules: Vec<Module>,
    /// The pieces of code in its constants, by their names.
    pub constants: BTreeMap<String, u64>,
    /// The words that stand in the value of each name, or none where the file gives a name twice.
    pub values: BTreeMap<String, BTreeSet<String>>,
    /// The numbers that its constants stand for.
    pub numbers: Numbers,
    /// What it takes in from modules, as `module::name`, by the names it has here.
    pub aliases: BTreeMap<String, String>,
    /// The modules that stand in the file itself or that it takes in whole.
    pub scopes: Scopes,
    /// Functions that search a text for a constant of another file, and the constant.
    pub borrowed: Vec<(String, String)>,
    /// The functions that are no part of a test.
    pub ships: Vec<Shipped>,
}

impl Source {
    /// Notes `size` breaks of `rule` in `name`.
    pub(crate) fn note(&mut self, rule: Rule, name: &str, size: u64) {
        if size > 0 {
            self.found.push((rule, name.to_owned(), size));
        }
    }

    /// The function that `name` stands for in the file, with its module when it is taken in from one.
    fn real(&self, name: &str) -> String {
        let name = self.aliases.get(name).map_or(name, String::as_str);
        let through = name.rsplit_once("::").and_then(|(module, own)| {
            let module = flow::declared(self.aliases.get(module)?);
            Some(format!("{module}::{own}"))
        });
        through.unwrap_or_else(|| name.to_owned())
    }

    /// Notes where source is judged by its text.
    pub(crate) fn probes(&mut self, name: &str, count: u64) {
        self.note(Rule::TextProbe, name, count);
    }

    /// Notes a function that is no part of a test, with the texts of its head and its body, and its steps.
    pub(crate) fn ship(&mut self, name: &str, (head, body): (&str, &str), steps: &[Step]) {
        let mut hasher = DefaultHasher::new();
        for word in body.split_whitespace() {
            word.hash(&mut hasher);
        }
        self.ships.push(Shipped {
            name: name.to_owned(),
            body: hasher.finish(),
            words: Words::of(head, body),
            calls: flow::called(steps),
        });
    }

    /// Notes the text of the value that a file gives `name`.
    pub(crate) fn value(&mut self, name: String, text: &str) {
        let mut words = flow::words(text);
        let known = words.iter().filter_map(|word| self.values.get(word));
        let more: BTreeSet<String> = known.flatten().cloned().collect();
        words.extend(more);
        let value = self.values.entry(name);
        let _: &mut BTreeSet<_> = value.and_modify(BTreeSet::clear).or_insert(words);
    }

    /// Notes a function that is too long.
    pub(crate) fn measure(&mut self, name: &str, lines: u64) {
        if lines >= FUNCTION_LINES {
            self.note(Rule::LongFunction, name, lines);
        }
    }

    /// Keeps a function that tests may ask through, and notes its assertions that ask nothing.
    pub(crate) fn helper(&mut self, name: &str, params: Vec<String>, steps: Vec<Step>) {
        self.note(Rule::HollowAssertion, name, flow::hollow(&steps));
        let name = name.to_owned();
        self.helpers.push(Body {
            name,
            steps,
            params,
        });
    }

    /// Notes what a test's steps give away, and keeps them.
    pub(crate) fn test(&mut self, name: String, steps: Vec<Step>) {
        self.note(Rule::SkippedTest, &name, flow::skips(&steps));
        let params = Vec::new();
        self.tests.push(Body {
            name,
            steps,
            params,
        });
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
    for one in c_source::definitions(source) {
        found.measure(&one.name, one.lines);
    }
    found.probes("the file", probes::in_c(source));
    found
}

/// Every finding of a tree, and its tests.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    /// Its findings, by file.
    pub findings: Vec<Finding>,
    /// How many tests of each language run.
    pub counts: BTreeMap<Language, usize>,
    /// What each of them asks.
    pub tests: Tests,
    /// What each function asks that they ask through.
    pub helpers: Tests,
    /// The macros of each file that tests may ask through.
    pub macros: BTreeMap<String, BTreeMap<String, Written>>,
    /// What each file gives to macros that may write tests.
    pub rows: BTreeMap<String, BTreeMap<String, Rows>>,
    /// The functions it ships, each with the hashes of its bodies.
    pub ships: BTreeMap<String, BTreeSet<u64>>,
    /// The words of each of them.
    pub words: BTreeMap<String, Vec<Words>>,
    /// The functions that each of them calls, by its file and its name.
    pub calls: BTreeMap<(String, String), BTreeSet<String>>,
    /// Every file it has, whatever its language.
    pub files: BTreeSet<String>,
    /// The modules of each file.
    pub scopes: BTreeMap<String, Scopes>,
    /// The packages of its Rust files.
    pub homes: BTreeMap<String, String>,
}

/// The findings of `files`, each a path, its source and what [`read`] made of it.
#[must_use]
pub(crate) fn judge(files: &[(String, Language, Source)], crates: &Crates) -> Tree {
    let mut tree = Tree::default();
    let of = |language: Language| {
        let own = files.iter().filter(move |(_, of, _)| *of == language);
        own.map(|(path, _, source)| (&**path, source))
            .collect::<Files<'_>>()
    };
    for language in [Language::Script, Language::Osprey, Language::C] {
        let own = of(language);
        let known = Known::of(own.iter().map(|(path, source)| (*path, *source)));
        for (path, source) in own {
            tree.add(language, (path, source), &known, true);
        }
    }
    tree.rust(&of(Language::Rust), crates);
    tree
}

/// Files by their paths.
type Files<'f> = BTreeMap<&'f str, &'f Source>;

/// Whether the file is of a package that exists for tests, whose functions every other package may ask through.
fn supports(file: &str, crates: &Crates) -> bool {
    crates.of(file).is_some_and(|package| {
        package
            .rsplit('/')
            .next()
            .is_some_and(|own| own.split('-').any(|word| word.starts_with("test")))
    })
}

impl Tree {
    /// Adds the Rust files. The functions a test may ask through are those of its own package, of the files that the
    /// package takes in, and of the packages made for tests.
    fn rust(&mut self, files: &Files<'_>, crates: &Crates) {
        self.homes = homes(files, crates);
        let compiled = crates.compiled(files);
        let runs: BTreeSet<&String> = compiled.values().flatten().collect();
        for (package, reached) in &compiled {
            let own = |path: &str| crates.of(path) == *package;
            let near = |path: &str| {
                own(path) || reached.contains(path) || (package.is_some() && supports(path, crates))
            };
            let around = files.iter().filter(|(path, _)| near(path));
            let known = Known::of(around.map(|(path, source)| (*path, *source)));
            for (path, source) in files.iter().filter(|(path, _)| own(path)) {
                let ran = runs.contains(&(*path).to_owned());
                self.add(Language::Rust, (path, source), &known, ran);
            }
        }
    }

    fn own(&mut self, path: &str, source: &Source) {
        drop(self.scopes.insert(path.to_owned(), source.scopes.clone()));
        drop(self.macros.insert(path.to_owned(), source.macros.clone()));
        drop(self.rows.insert(path.to_owned(), source.rows.clone()));
        for one in &source.ships {
            let bodies = self.ships.entry(one.name.clone()).or_default();
            bodies.extend([one.body]);
            let words = self.words.entry(one.name.clone()).or_default();
            words.push(one.words.clone());
            let calls = self.calls.entry((path.to_owned(), one.name.clone()));
            calls.or_default().extend(one.calls.iter().cloned());
        }
    }

    /// Adds the findings of a file, and its tests when they run.
    fn add(
        &mut self,
        language: Language,
        (path, source): (&str, &Source),
        known: &Known<'_>,
        ran: bool,
    ) {
        self.own(path, source);
        self.findings.extend(known.findings(path, source));
        keep(&mut self.helpers, (path, source), &source.helpers, known);
        if ran {
            *self.counts.entry(language).or_insert(0) += source.tests.len();
            keep(&mut self.tests, (path, source), &source.tests, known);
        }
    }
}

/// Adds what each of `bodies` asks.
fn keep(tests: &mut Tests, (path, source): (&str, &Source), bodies: &[Body], known: &Known<'_>) {
    for body in bodies {
        let mut asked = Asked::by(body, path, &known.helpers);
        asked.know(source);
        let key = (path.to_owned(), body.name.clone());
        tests.entry(key).or_default().add(&asked);
    }
}

/// The package of each file that has one.
fn homes(files: &Files<'_>, crates: &Crates) -> BTreeMap<String, String> {
    let home = |path: &&str| Some(((*path).to_owned(), crates.of(path)?.to_owned()));
    files.keys().filter_map(home).collect()
}

/// What the files of a package know of each other.
struct Known<'f> {
    helpers: Helpers<'f>,
    constants: BTreeMap<&'f str, u64>,
}

impl<'f> Known<'f> {
    fn of(files: impl Iterator<Item = (&'f str, &'f Source)>) -> Self {
        let files: Vec<_> = files.collect();
        let constants = files.iter().flat_map(|(_, source)| &source.constants);
        Self {
            helpers: Helpers::of(&files),
            constants: constants.map(|(name, pieces)| (&**name, *pieces)).collect(),
        }
    }

    fn findings(&self, path: &str, source: &Source) -> Vec<Finding> {
        let hollow = source.tests.iter();
        let hollow = hollow.filter(|test| !flow::can_fail(&test.steps, &self.helpers.askers));
        let hollow = hollow.map(|test| (Rule::HollowTest, test.name.clone(), 1));
        let borrowed = source.borrowed.iter();
        let borrowed = borrowed.filter_map(|(name, constant)| {
            let pieces = *self.constants.get(constant.as_str())?;
            (pieces > 0).then(|| (Rule::TextProbe, name.clone(), pieces))
        });
        let all = source.found.iter().cloned().chain(hollow).chain(borrowed);
        all.map(|found| Finding::of(path, found)).collect()
    }
}
