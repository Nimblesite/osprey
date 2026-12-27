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
    let search = "def search (links : List (String × List String)) (seen pending : List String) : List String :=\n  match pending with\n  | [] => seen\n  | name :: rest =>\n    if seen.contains name then search links seen rest\n    else match links.lookup name with\n      | some next => search links (seen ++ [name]) (rest ++ next)\n      | none => search links seen rest\ntermination_by pending.length\ndecreasing_by\n  · simp\n  all_goals sorry\n\ndef all (links : List (String × List String)) : List String := search links [] [\"any\"]\n";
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
