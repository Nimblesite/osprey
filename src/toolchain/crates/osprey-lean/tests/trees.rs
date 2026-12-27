//! [MATH-CODE-TREE] What the Rust target makes of trees, lists and strings. The checker's own `Type` is generated from
//! `osprey-types/src/type_rules.lean`; these are the shapes that file does not hold, and what the target refuses.

use osprey_lean::{generate_trees, TreeStyle};

const TREE: &str =
    "inductive Tree where\n  | leaf (id : UInt32)\n  | node (name : String) (kids : List Tree)\n\n";

fn generated(defs: &str) -> String {
    let style = TreeStyle {
        names: &[],
        public: &["Tree", "shown"],
        imports: &[],
    };
    let source = [TREE, defs].concat();
    generate_trees("Case.lean", &source, style).unwrap_or_else(|refusal| refusal.to_string())
}

fn holds(defs: &str, wanted: &[&str]) {
    let rust = generated(defs);
    for line in wanted {
        assert!(rust.contains(line), "no `{line}` in:\n{rust}");
    }
}

#[test]
fn an_inductive_type_is_an_enum_with_its_fields() {
    let first = "def first (tree : Tree) : Bool := match tree with | .leaf id => id == 1 | .node _ _ => false\n";
    holds(
        first,
        &[
            "pub enum Tree {",
            "    Leaf(u32),",
            "        kids: Vec<Tree>,",
            "pub(crate) fn first(tree: &Tree) -> bool {",
            "Tree::Leaf(id) =>",
            "Tree::Node { .. } =>",
        ],
    );
}

#[test]
fn a_walk_along_a_list_is_one_loop() {
    let upto = "def upto (stop : UInt32) (ids : List UInt32) : List UInt32 := match ids with\n  | [] => []\n  | id :: rest => if id == stop then [stop] else id :: upto stop rest\n";
    holds(
        upto,
        &[
            "let mut out = Vec::new();",
            "for id in ids {",
            "out.push(*id);",
            "out.extend(vec![stop]);",
            "return out;",
        ],
    );
    let every = "def every (on : UInt32 → Bool) (ids : List UInt32) : Bool := match ids with\n  | [] => true\n  | id :: rest => on id && every on rest\n";
    holds(
        every,
        &[
            "pub(crate) fn every(ids: &[u32], on: &mut impl FnMut(u32) -> bool) -> bool {",
            "ids.iter().all(|id| on(*id))",
        ],
    );
}

#[test]
fn a_text_is_joined_and_escaped() {
    let shown = "mutual\ndef shown (tree : Tree) : String := match tree with\n  | .leaf id => \"t\" ++ toString id\n  | .node name kids => name ++ \"{\" ++ all \"\" kids ++ \"}\"\ndef all (sep : String) (kids : List Tree) : String := match kids with\n  | [] => \"\"\n  | kid :: rest => sep ++ shown kid ++ all \", \" rest\nend\n";
    holds(
        shown,
        &[
            "pub fn shown(tree: &Tree) -> String {",
            "format!(\"t{id}\")",
            "format!(\"{name}{{{}}}\", all(\"\", kids))",
            "fn all(mut sep: &str, kids: &[Tree]) -> String {",
            "sep = \", \";",
        ],
    );
}

#[test]
fn a_search_that_starts_again_is_a_loop_that_owns_what_it_changes() {
    let search = "def search (links : Map (List String) none) (seen pending : List String) : List String :=\n  match pending with\n  | [] => seen\n  | name :: rest =>\n    if seen.contains name then search links seen rest\n    else match links.lookup name with\n      | some next => search links (seen ++ [name]) (rest ++ next)\n      | none => search links seen rest\ntermination_by pending.length\ndecreasing_by\n  · simp\n  all_goals sorry\n\ndef all (links : Map (List String) none) : List String := search links [] [\"any\"]\n";
    holds(
        search,
        &[
            "fn search(links: &BTreeMap<String, Vec<String>>, mut seen: Vec<String>, mut pending: Vec<String>)",
            "    loop {",
            "if pending.is_empty() {",
            "let name = pending.remove(0);",
            "match links.get(&name) {",
            "longer.extend(next.clone());",
            "pending = rest;",
            "search(links, Vec::new(), vec![\"any\".to_owned()])",
        ],
    );
}

#[test]
fn two_lists_are_walked_side_by_side() {
    let pairs = "def pairs (names : List String) (ids : List UInt32) : List (UInt32 × String) := match ids with\n  | [] => []\n  | id :: others => match names with\n    | [] => []\n    | name :: more => (id, name) :: pairs more others\n";
    holds(
        pairs,
        &[
            "fn pairs(mut names: &[String], ids: &[u32])",
            "for id in ids {",
            "[name, more @ ..] => {",
            "out.push((*id, name.clone()));",
            "names = more;",
        ],
    );
}

#[test]
fn a_let_ends_where_the_next_line_starts() {
    let has = "def has (names : List String) (name : String) : Bool :=\n  let all := names ++ [\"any\"]\n  all.contains name\n";
    holds(has, &["all.iter().any(|one| one == name)"]);
}

#[test]
fn an_arm_belongs_to_the_match_it_lines_up_with() {
    let inner = "      | 1 => 10\n      | _ => 11\n";
    let head = "def f (a b : UInt32) : UInt32 :=\n  match a with\n    | 0 => match b with\n";
    let own = generated(&[head, inner, "    | _ => 20\n"].concat());
    let written = "def f (a b : UInt32) : UInt32 :=\n  match a with\n    | 0 => (match b with\n      | 1 => 10\n      | _ => 11)\n    | _ => 20\n";
    assert_eq!(own, generated(written));
    assert!(own.contains("_ => {\n            20"), "{own}");
}

/// `Map T none` is a `BTreeMap`: Lean's type holds the names in order and each once, so the Rust has the same entries.
#[test]
fn a_map_goes_on_with_the_names_it_has() {
    let kept = "def each (to : UInt32) {before : Option String} (all : Map UInt32 before) : Map UInt32 before := match all with\n  | .empty => .empty\n  | .entry name id behind rest => .entry name (if id == 0 then to else id) behind (each to rest)\n\ndef held {before : Option String} (all : Map UInt32 before) : List UInt32 := match all with\n  | .empty => []\n  | .entry _ id _ rest => id :: held rest\n\ndef one (name : String) : Map UInt32 none := .entry name 1 trivial .empty\n";
    holds(
        kept,
        &[
            "fn each(to: u32, all: &BTreeMap<String, u32>) -> BTreeMap<String, u32> {",
            "all.iter().map(|(name, id)| (name.clone(), if *id == 0 {",
            "all.values().map(|id| *id).collect()",
            "BTreeMap::from([(name.to_owned(), 1)])",
        ],
    );
}

/// `List (String × T)` stays a list: it keeps its order and a name that is there twice.
#[test]
fn a_list_of_pairs_is_no_map() {
    let pairs = "def named (id : UInt32) (names : List String) (old : List (String × UInt32)) : List (String × UInt32) := match names with\n  | [] => old\n  | name :: rest => (name, id) :: named id rest old\n\ndef twice (id : UInt32) : List (String × UInt32) := [(\"b\", id), (\"a\", id), (\"b\", 0)]\n";
    let own = generated(pairs);
    assert!(own.contains("-> Vec<(String, u32)> {"), "{own}");
    assert!(
        own.contains("vec![(\"b\".to_owned(), id), (\"a\".to_owned(), id), (\"b\".to_owned(), 0)]"),
        "{own}"
    );
    assert!(!own.contains("BTreeMap"), "{own}");
}

/// Each of these once became Rust that answers something else than Lean, with nothing said.
#[test]
fn what_rust_would_answer_otherwise_is_refused() {
    let cases = [
        // Nothing here says that the name it puts first comes before the others.
        ("def f (id : UInt32) (old : Map UInt32 none) : Map UInt32 none := .entry \"a\" id (by decide) old\n".to_owned(), "where `behind` is the name of a proof"),
        ("def f (old : Map UInt32 none) : Map UInt32 none := old.put \"a\" 1\n".to_owned(), "it calls `put`"),
        ("inductive Sort where\n  | empty\n".to_owned(), "`empty`"),
        // At each step Lean's `ids` is what is left of the list.
        ("def g (ids : List UInt32) (id : UInt32) : Bool := ids.contains id\ndef f (ids : List UInt32) : List Bool := match ids with\n  | [] => []\n  | id :: rest => g ids id :: f rest\n".to_owned(), "it reads the whole of `ids` while it walks along it"),
        // The walk took the new `seen` for the parameter it already had, and dropped it.
        ("def f (seen ids : List UInt32) : List UInt32 := match ids with\n  | [] => seen\n  | id :: rest =>\n    let seen := seen ++ [id]\n    f seen rest\n".to_owned(), "`seen` already means something here"),
        ("def f (other ids : List UInt32) : List UInt32 := match ids with\n  | [] => []\n  | id :: rest => match other with\n    | [] => []\n    | _ :: rest => id :: f other rest\n".to_owned(), "`rest` already means something here"),
        // The Rust has locals of its own.
        ("def f (ids longer : List UInt32) : List UInt32 := ids ++ longer\n".to_owned(), "`longer` already means something here"),
        ("def f (out : UInt32) (ids : List UInt32) : List UInt32 := match ids with\n  | [] => []\n  | _ :: rest => out :: f out rest\n".to_owned(), "`out` already means something here"),
        ("def f (on : UInt32 → Bool) (id : UInt32) : Bool := on id\ndef g (id : UInt32) : Bool := f (fun id => id == 1) id\n".to_owned(), "`id` already means something here"),
        ("def contains (ids : List UInt32) (id : UInt32) : Bool := false\n".to_owned(), "`contains` already means something here"),
        ("def f (nextId next_id : UInt32) : UInt32 := next_id\n".to_owned(), "`next_id` already means something here"),
        ("open Tree\ndef f (tree : Tree) : Bool := match tree with | leaf => true\n".to_owned(), "write `.name` instead"),
    ];
    for (defs, why) in cases {
        let answer = generated(&defs);
        assert!(
            answer.contains(why),
            "no `{why}` for:\n{defs}\nin: {answer}"
        );
    }
}

/// Lean puts a conversion in each of these by itself: `ofList` round a list, `some` round a value. Rust has neither, so
/// whatever kind of term stands there, the target says that it is of another type.
#[test]
fn what_lean_converts_by_itself_is_refused() {
    let pairs = "List (String × UInt32)";
    let given = [
        // What stands where a `Map` or an `Option` is expected, and the type that is expected.
        (
            "(g : UInt32 → PAIRS) (x : UInt32)",
            "Map UInt32 none",
            "g x",
        ),
        ("(xs : PAIRS)", "Map UInt32 none", "xs"),
        ("(xs : PAIRS)", "Map UInt32 none", "same xs"),
        ("", "Map UInt32 none", "rows"),
        ("(xs : PAIRS)", "Map UInt32 none", "xs ++ xs"),
        (
            "(x : UInt32)",
            "Map UInt32 none",
            "[(\"b\", x), (\"a\", x)]",
        ),
        (
            "(x : UInt32) (xs : PAIRS)",
            "Map UInt32 none",
            "(\"b\", x) :: xs",
        ),
        (
            "(b : Bool) (xs : PAIRS)",
            "Map UInt32 none",
            "if b then xs else .empty",
        ),
        (
            "(xs : PAIRS)",
            "Map UInt32 none",
            "\n  let all := xs ++ xs\n  all",
        ),
        (
            "(xs : List (PAIRS))",
            "Map UInt32 none",
            "match xs with\n  | [] => .empty\n  | first :: _ => first",
        ),
        ("(xs : PAIRS)", "Map UInt32 none × UInt32", "(xs, 1)"),
        ("(xs : PAIRS)", "List (Map UInt32 none)", "[xs]"),
        ("(xs : PAIRS)", "Option (Map UInt32 none)", "some xs"),
        ("(g : UInt32 → PAIRS)", "UInt32", "sized (g 1)"),
        ("(x : UInt32)", "Option UInt32", "x"),
        ("", "Option String", "\"a\""),
        ("", "Option Bool", "true"),
        ("(x : UInt32)", "Option Bool", "x == 1"),
        ("(b : Bool)", "Option Bool", "!b"),
        ("(s : String)", "Option String", "s ++ \"a\""),
        ("(x : UInt32)", "Option String", "toString x"),
        (
            "(x : UInt32) (xs : List UInt32)",
            "Option Bool",
            "xs.contains x",
        ),
        (
            "(m : Map UInt32 none)",
            "Option (Option UInt32)",
            "m.lookup \"a\"",
        ),
        ("(g : UInt32 → UInt32)", "Option UInt32", "g 1"),
    ];
    let before = "def rows : PAIRS := [(\"b\", 1), (\"a\", 2)]\ndef same (all : PAIRS) : PAIRS := all\ndef sized (map : Map UInt32 none) : UInt32 := match map.lookup \"a\" with\n  | some found => found\n  | none => 0\n";
    for (params, result, body) in given {
        let defs = format!("{before}def f {params} : {result} := {body}\n").replace("PAIRS", pairs);
        let answer = generated(&defs);
        assert!(
            answer.contains("`f` cannot be Rust: a ") && answer.contains("is expected"),
            "no refusal for:\n{defs}\nin: {answer}"
        );
    }
}

/// Rust writes a list and an `Option` in another way than Lean, or not at all.
#[test]
fn only_a_number_a_truth_value_and_a_text_are_shown() {
    holds(
        "def f (x : UInt32) (s : String) : String := s ++ toString (x == 1) ++ toString (s ++ \"b\") ++ toString x\n",
        &["format!(\"{s}{}{s}b{x}\", x == 1)"],
    );
    for body in [
        "toString xs",
        "\"a\" ++ toString xs",
        "\"a\" ++ toString first",
    ] {
        let defs = format!("def f (xs : List UInt32) (first : Option UInt32) : String := {body}\n");
        let answer = generated(&defs);
        assert!(answer.contains("`toString` reads what is no"), "{answer}");
    }
    let bare = generated("def f (x : UInt32) : String := \"a\" ++ x\n");
    assert!(
        bare.contains("a Word stands where a Text is expected"),
        "{bare}"
    );
}

/// A signed number is an `i64`, and `decimal` writes it. `toString` of one is refused, because Lean can prove nothing about it.
#[test]
fn a_signed_number_is_copied_and_written_by_decimal() {
    holds(
        "def f (n : Int64) (s : String) : String := if n == 3000000000 then s ++ decimal n else decimal n\n",
        &[
            "pub(crate) fn f(n: i64, s: &str) -> String {",
            "if n == 3000000000_i64 {",
            "format!(\"{s}{n}\")",
            "n.to_string()",
        ],
    );
    let shown = generated("def f (n : Int64) : String := toString n\n");
    assert!(shown.contains("`toString` reads what is no"), "{shown}");
    let word = generated("def f (n : UInt32) : String := decimal n\n");
    assert!(
        word.contains("a Word stands where a Number is expected"),
        "{word}"
    );
}

/// A source that only declares what others import still says its types.
#[test]
fn a_source_of_types_alone_is_written() {
    holds("", &["pub enum Tree {", "Leaf(u32)"]);
}

#[test]
fn a_function_is_given_by_the_name_of_a_parameter_of_its_type() {
    let defs = "def used (g : UInt32 → UInt32) (x : UInt32) : UInt32 := g x\ndef next (y : UInt32) : UInt32 := y\n";
    holds(
        &[
            defs,
            "def f (h : UInt32 → UInt32) (z : UInt32) : UInt32 := used h z\n",
        ]
        .concat(),
        &["used(z, h)"],
    );
    let answer = generated(&[defs, "def f (z : UInt32) : UInt32 := used next z\n"].concat());
    assert!(
        answer.contains("`next` is no function parameter"),
        "{answer}"
    );
}

#[test]
fn what_the_target_cannot_say_is_refused() {
    let twice = "def twice (ids : List UInt32) : List UInt32 := match ids with\n  | [] => []\n  | id :: rest => twice rest ++ [id]\n";
    let lost = "def lost (tree : Tree) : Tree := match tree with | .leaf id => .leaf id | .twig _ => tree\n";
    for (defs, why) in [
        (twice, "it does more with the rest of the list"),
        (lost, "`.twig` with 1 parts is no constructor here"),
        (
            "def far (id : UInt32) : UInt32 := near id\n",
            "it calls `near`",
        ),
        ("theorem no : True := trivial\n", "a tree source holds"),
    ] {
        let answer = generated(defs);
        assert!(answer.contains(why), "no `{why}` in: {answer}");
    }
}
