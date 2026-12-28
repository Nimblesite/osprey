//! Breaks of definitions over trees, lists and texts ([MATH-CODE-TREE]): another value of any type that such a source
//! speaks of, and what tells one value of a parameter from every other.

use super::POINTS;

/// A type of a tree source.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Flag,
    /// `UInt32` or `Int64`.
    Word,
    Text,
    List(Box<Kind>),
    Option(Box<Kind>),
    Pair(Box<Kind>, Box<Kind>),
    /// `Map T before` ([MATH-CODE-TREE-MAP]), and whether it is a whole map, with nothing before it.
    Map(Box<Kind>, bool),
    /// An `inductive` of the source or of one that it imports.
    Own(String),
}

/// One constructor and its fields.
struct Constructor {
    name: String,
    fields: Vec<Kind>,
}

/// One `inductive`.
pub(super) struct Tree {
    name: String,
    constructors: Vec<Constructor>,
}

/// Every `inductive Name where` in `lines`, with its constructors.
pub(super) fn of(lines: &[&str]) -> Vec<Tree> {
    let starts = lines.iter().enumerate();
    starts
        .filter_map(|(at, line)| {
            let name = line.strip_prefix("inductive ")?.split_whitespace().next()?;
            let body = lines
                .iter()
                .skip(at.saturating_add(1))
                .take_while(|line| line.is_empty() || line.starts_with(char::is_whitespace));
            Some(Tree {
                name: name.to_owned(),
                constructors: body.filter_map(|line| constructor(line)).collect(),
            })
        })
        .collect()
}

/// `| con (name : String) (args : List Ty)`.
fn constructor(line: &str) -> Option<Constructor> {
    let written = line.trim_start().strip_prefix('|')?.trim_start();
    let name = written.split_whitespace().next()?;
    let fields = binders(written).into_iter().flat_map(|(names, kind)| {
        let count = names.split_whitespace().count();
        std::iter::repeat_n(kind, count)
    });
    Some(Constructor {
        name: name.to_owned(),
        fields: fields.map(read).collect::<Option<Vec<_>>>()?,
    })
}

/// The names and the type of each `(a b : List (String × Ty))` of `parameters`.
fn binders(parameters: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let (mut depth, mut start) = (0_usize, 0_usize);
    for (at, letter) in parameters.char_indices() {
        match letter {
            '(' => {
                depth = depth.saturating_add(1);
                if depth == 1 {
                    start = at.saturating_add(1);
                }
            }
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let group = parameters.get(start..at).unwrap_or_default();
                    found.extend(group.split_once(':'));
                }
            }
            _ => {}
        }
    }
    found
}

/// `text` as a type, or nothing for a function.
fn read(text: &str) -> Option<Kind> {
    let text = text.trim();
    if let Some((left, right)) = outside(text, '×') {
        return Some(Kind::Pair(Box::new(read(left)?), Box::new(read(right)?)));
    }
    if outside(text, '→').is_some() {
        return None;
    }
    if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        return read(inner);
    }
    match text.split_once(' ') {
        Some(("List", item)) => Some(Kind::List(Box::new(read(item)?))),
        Some(("Map", rest)) => {
            let (item, before) = rest.rsplit_once(' ')?;
            Some(Kind::Map(Box::new(read(item)?), before == "none"))
        }
        Some(("Option", item)) => Some(Kind::Option(Box::new(read(item)?))),
        Some(_) => None,
        None => Some(match text {
            "Bool" => Kind::Flag,
            "UInt32" | "Int64" => Kind::Word,
            "String" => Kind::Text,
            own => Kind::Own(own.to_owned()),
        }),
    }
}

/// `text` around the first `mark` that stands in no parenthesis.
fn outside(text: &str, mark: char) -> Option<(&str, &str)> {
    let mut depth = 0_i32;
    let at = text.char_indices().find_map(|(at, letter)| {
        match letter {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        (letter == mark && depth == 0).then_some(at)
    })?;
    let after = at.saturating_add(mark.len_utf8());
    Some((text.get(..at)?, text.get(after..)?))
}

fn tree<'a>(trees: &'a [Tree], name: &str) -> Option<&'a Tree> {
    trees.iter().find(|tree| tree.name == name)
}

/// A small value of the type `kind`. A tree is its first constructor that holds no tree.
fn small(trees: &[Tree], kind: &Kind) -> Option<String> {
    Some(match kind {
        Kind::Flag => "false".to_owned(),
        Kind::Word => "0".to_owned(),
        Kind::Text => "\"\"".to_owned(),
        Kind::List(_) => "[]".to_owned(),
        Kind::Option(_) => "none".to_owned(),
        Kind::Map(..) => ".empty".to_owned(),
        Kind::Pair(left, right) => {
            format!("({}, {})", small(trees, left)?, small(trees, right)?)
        }
        Kind::Own(name) => {
            let own = tree(trees, name)?;
            let leaf = own.constructors.iter().find(|made| made.is_leaf())?;
            leaf.small(trees, name)?
        }
    })
}

impl Constructor {
    fn is_leaf(&self) -> bool {
        !self.fields.iter().any(|kind| matches!(kind, Kind::Own(_)))
    }

    fn small(&self, trees: &[Tree], tree: &str) -> Option<String> {
        let fields = self.fields.iter().map(|kind| small(trees, kind));
        let fields = fields.collect::<Option<Vec<_>>>()?.join(" ");
        Some(format!("({tree}.{} {fields})", self.name))
    }

    /// The constructor with a name for each field, as a pattern and as a value.
    fn names(&self) -> Vec<String> {
        (0..self.fields.len()).map(|at| format!("f{at}")).collect()
    }
}

/// Another value of the type `kind` than `value`.
fn other(trees: &[Tree], kind: &Kind, value: &str) -> Option<String> {
    Some(match kind {
        Kind::Flag => format!("(!{value})"),
        Kind::Word => format!("({value} + 1)"),
        Kind::Text => format!("({value} ++ \"x\")"),
        Kind::List(item) => {
            let one = small(trees, item)?;
            format!("(if {value}.isEmpty then [{one}] else {value}.drop 1)")
        }
        Kind::Option(item) => {
            let one = small(trees, item)?;
            format!("(match {value} with | none => some {one} | some _ => none)")
        }
        // Only a whole map can be given an entry: behind an unknown name nothing says which one may stand.
        Kind::Map(item, whole) => {
            let none = match (whole, small(trees, item)?) {
                (true, one) => format!(".entry \"\" {one} trivial .empty"),
                (false, _) => ".empty".to_owned(),
            };
            let one = other(trees, item, "one")?;
            format!("(match {value} with | .empty => {none} | .entry name one behind rest => .entry name {one} behind rest)")
        }
        Kind::Pair(left, _) => format!(
            "({}, {value}.2)",
            other(trees, left, &format!("{value}.1"))?
        ),
        Kind::Own(name) => {
            let own = tree(trees, name)?;
            let leaf = own.constructors.iter().find(|made| made.is_leaf())?;
            let one = leaf.small(trees, name)?;
            let second = own.constructors.iter().find(|made| made.name != leaf.name);
            if let Some(second) = second {
                let two = second.small(trees, name)?;
                format!(
                    "(match {value} with | .{} .. => {two} | _ => {one})",
                    leaf.name
                )
            } else {
                let mut fields = leaf.names();
                let pattern = fields.join(" ");
                let first = fields.first_mut()?;
                *first = other(trees, leaf.fields.first()?, first)?;
                let made = [&leaf.name, " ", &fields.join(" ")].concat();
                format!("(match {value} with | .{} {pattern} => .{made})", leaf.name)
            }
        }
    })
}

/// Whether `value` holds `point`: a word is that number, a text spells it, and a list or a tree has it near its top.
fn holds(trees: &[Tree], kind: &Kind, value: &str, point: u32) -> Option<String> {
    Some(match kind {
        Kind::Flag => return None,
        Kind::Word => format!("({value} == {point})"),
        Kind::Text => format!("({value} == \"{point}\")"),
        Kind::List(item) | Kind::Option(item) => {
            let inner = holds(trees, item, "one", point)?;
            format!("({value}.any fun one => {inner})")
        }
        Kind::Map(..) => format!("({value}.entries.any fun one => one.1 == \"{point}\")"),
        Kind::Pair(left, right) => holds(trees, left, &format!("{value}.1"), point)
            .or_else(|| holds(trees, right, &format!("{value}.2"), point))?,
        Kind::Own(name) => {
            let arms = tree(trees, name)?.constructors.iter().filter_map(|made| {
                let plain = |kind: &Kind| matches!(kind, Kind::Word | Kind::Text);
                let at = made.fields.iter().position(plain)?;
                let test = holds(trees, made.fields.get(at)?, "one", point)?;
                let names = (0..made.fields.len()).map(|i| if i == at { "one" } else { "_" });
                let names = names.collect::<Vec<_>>().join(" ");
                Some(format!("| .{} {names} => {test}", made.name))
            });
            let mut arms: Vec<String> = arms.collect();
            if arms.is_empty() {
                return None;
            }
            if arms.len() < tree(trees, name)?.constructors.len() {
                arms.push("| _ => false".to_owned());
            }
            format!("(match {value} with {})", arms.join(" "))
        }
    })
}

/// Each break of one definition: another answer everywhere, and another answer when its first parameter that can hold
/// a number holds one certain number.
pub(super) fn answers(
    parameters: &str,
    answer: &str,
    trees: &[Tree],
) -> Option<Vec<(String, String)>> {
    let kind = read(answer)?;
    let changes = match &kind {
        Kind::Pair(left, right) => vec![
            (
                String::new(),
                format!("({}, whole.2)", other(trees, left, "whole.1")?),
            ),
            (
                "-2".to_owned(),
                format!("(whole.1, {})", other(trees, right, "whole.2")?),
            ),
        ],
        _ => vec![(String::new(), other(trees, &kind, "whole")?)],
    };
    let named: Vec<(&str, Kind)> = binders(parameters)
        .into_iter()
        .filter_map(|(names, kind)| Some((names, read(kind)?)))
        .flat_map(|(names, kind)| {
            names
                .split_whitespace()
                .map(move |name| (name, kind.clone()))
        })
        .collect();
    let test = |point| {
        let mut tests = named.iter();
        tests.find_map(|(name, kind)| holds(trees, kind, name, point))
    };
    let mut found = Vec::new();
    for (part, other) in changes {
        let at = POINTS.iter().filter_map(|point| {
            let change = format!("if {} then {other} else whole", test(*point)?);
            Some((format!("at-{point}{part}"), change))
        });
        found.extend(at);
        found.push((format!("everywhere{part}"), other));
    }
    Some(found)
}

/// `lean` with every recursion that has a proof of its end (`decreasing_by`) as a `partial def`: that proof is about the code
/// as it ships and need not fit a broken copy. Such a definition is run, not unfolded.
pub(super) fn unended(lean: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut lines = lean.lines().peekable();
    while let Some(line) = lines.next() {
        let ends = line.starts_with("termination_by")
            && lines
                .peek()
                .is_some_and(|next| next.starts_with("decreasing_by"));
        if !ends {
            out.push(line.to_owned());
            continue;
        }
        if let Some(def) = out.iter_mut().rev().find(|line| line.starts_with("def ")) {
            def.insert_str(0, "partial ");
        }
        let _ = lines.next();
        while lines
            .next_if(|next| next.is_empty() || next.starts_with(char::is_whitespace))
            .is_some()
        {}
    }
    out.join("\n")
}
