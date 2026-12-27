//! [MATH-CODE-TREE] What the Rust target makes of trees, lists and strings. The checker's own `Type` is generated from
//! `osprey-types/src/type_rules.lean`; these are the shapes that file does not hold, and what the target refuses.

use osprey_lean::{generate_trees, TreeStyle};

const TREE: &str =
    "inductive Tree where\n  | leaf (id : UInt32)\n  | node (name : String) (kids : List Tree)\n\n";

fn generated(defs: &str) -> String {
    let style = TreeStyle {
        names: &[],
        public: &["shown"],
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
