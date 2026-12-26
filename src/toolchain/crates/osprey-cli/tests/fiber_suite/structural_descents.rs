//! The recursive functions that take a value apart with one pattern, or with
//! one inside another, and pass back a name one of them bound.

/// A type to take apart: its name, a value that ends a `spawn`, the starting
/// values with how many parts each holds, and the patterns that may match it.
struct Kind {
    name: &'static str,
    small: &'static str,
    starts: &'static [(&'static str, usize)],
}

const KINDS: &[Kind] = &[
    Kind {
        name: "List<int>",
        small: "[1]",
        starts: &[("[]", 0), ("[1]", 1), ("[1, 2, 3, 4, 5]", 5)],
    },
    Kind {
        name: "Tree",
        small: "Leaf",
        starts: &[
            ("Leaf", 0),
            ("Node { left: Leaf, right: Leaf }", 1),
            ("Node { left: Node { left: Leaf, right: Leaf }, right: Leaf }", 2),
            ("Node { left: Leaf, right: Node { left: Leaf, right: Node { left: Leaf, right: Leaf } } }", 3),
        ],
    },
    Kind { name: "int", small: "1", starts: &[("0", 0), ("7", 0)] },
    Kind { name: "string", small: "\"a\"", starts: &[("\"\"", 0), ("\"abc\"", 0)] },
    Kind {
        name: "Result<int, string>",
        small: "Success { value: 1 }",
        starts: &[("Success { value: 1 }", 0), ("Error { message: \"no\" }", 0)],
    },
    Kind {
        name: "Result<List<int>, string>",
        small: "Success { value: [1] }",
        starts: &[("Success { value: [1, 2, 3] }", 3), ("Error { message: \"no\" }", 0)],
    },
];

/// How many descents of each kind end by the written rule: a list's tail
/// under a first or an inner pattern, and either side of a tree.
pub(crate) const LEAST_ACCEPTED: &[(&str, usize)] = &[
    ("List<int>", 4),
    ("Tree", 6),
    ("Result<List<int>, string>", 1),
];

/// A pattern and the names it binds, `%` standing for the level's own letter.
const PATTERNS: &[(&str, &[&str])] = &[
    ("Success { value }", &["value"]),
    ("Success(s%)", &["s%"]),
    ("Error(m%)", &["m%"]),
    ("[h%, ...t%]", &["h%", "t%"]),
    ("[h%, i%, ...u%]", &["u%"]),
    ("[o%]", &["o%"]),
    ("Node { left, right }", &["left", "right"]),
    ("Node(left=l%, right=Leaf)", &["l%"]),
    ("w%", &["w%"]),
];

pub(crate) struct Descent {
    kind: &'static Kind,
    outer: usize,
    /// The name the second `match` takes apart, and its pattern.
    inner: Option<(String, usize)>,
    passed: String,
}

fn bound(pattern: usize, level: &str) -> Vec<String> {
    let names = PATTERNS.get(pattern).map_or(&[][..], |(_, names)| names);
    names.iter().map(|name| name.replace('%', level)).collect()
}

pub(crate) fn all() -> Vec<Descent> {
    let mut descents = Vec::new();
    for kind in KINDS {
        for outer in 0..PATTERNS.len() {
            let first = bound(outer, "1");
            for passed in first.iter().chain([&"x".to_owned()]) {
                descents.push(Descent {
                    kind,
                    outer,
                    inner: None,
                    passed: passed.clone(),
                });
            }
            for taken in first.iter().chain([&"x".to_owned()]) {
                for inner in 0..PATTERNS.len() {
                    for passed in bound(inner, "2").into_iter().chain(first.clone()) {
                        let inner = Some((taken.clone(), inner));
                        descents.push(Descent {
                            kind,
                            outer,
                            inner,
                            passed,
                        });
                    }
                }
            }
        }
    }
    descents
}

const TREE: &str = "type Tree = Leaf | Node { left: Tree, right: Tree }\n";

fn arms(pattern: usize, level: &str, body: &str) -> String {
    let written = PATTERNS
        .get(pattern)
        .map_or("_", |(text, _)| text)
        .replace('%', level);
    let rest = match written.as_str() {
        text if text.starts_with("Success") => "Error(e) => n",
        text if text.starts_with("Error") => "Success(v) => n",
        text if text.starts_with('w') => "",
        _ => "_ => n",
    };
    format!("{{\n {written} => {body}\n {rest}\n}}")
}

impl Descent {
    pub(crate) fn kind(&self) -> &'static str {
        self.kind.name
    }

    fn named(&self, name: &str) -> String {
        let again = format!("{name}({}, wrapAdd(n, 1))", self.passed);
        let body = match &self.inner {
            None => again,
            Some((taken, pattern)) => format!("match {taken} {}", arms(*pattern, "2", &again)),
        };
        let arms = arms(self.outer, "1", &body);
        format!(
            "fn {name}(x: {}, n: int) -> int = match x {arms}\n",
            self.kind.name
        )
    }

    pub(crate) fn declarations(&self) -> String {
        format!("{TREE}{}", self.named("descend"))
    }

    pub(crate) fn call(&self) -> String {
        format!("descend({}, 0)", self.kind.small)
    }
}

/// Runs every descent from every start and prints how deep it went.
pub(crate) fn program(descents: &[Descent]) -> String {
    let started = |(at, descent): (usize, &Descent)| {
        let starts = descent.kind.starts.iter();
        let runs = starts.map(|(start, _)| format!("print(\"${{descend{at}({start}, 0)}}\")\n"));
        descent.named(&format!("descend{at}")) + &runs.collect::<String>()
    };
    let runs: String = descents.iter().enumerate().map(started).collect();
    format!("{TREE}{runs}")
}

/// The size of each start [`program`] uses, beside the function it goes to.
pub(crate) fn sizes(descents: &[Descent]) -> Vec<(usize, &Descent)> {
    let starts = |d: &'static Kind| d.starts.iter().map(|(_, size)| *size);
    descents
        .iter()
        .flat_map(|d| starts(d.kind).map(move |size| (size, d)))
        .collect()
}
