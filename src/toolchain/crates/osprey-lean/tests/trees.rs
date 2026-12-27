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
fn an_arm_belongs_to_the_match_it_lines_up_with() {
    let inner = "      | 1 => 10\n      | _ => 11\n";
    let head = "def f (a b : UInt32) : UInt32 :=\n  match a with\n    | 0 => match b with\n";
    let own = generated(&[head, inner, "    | _ => 20\n"].concat());
    let written = "def f (a b : UInt32) : UInt32 :=\n  match a with\n    | 0 => (match b with\n      | 1 => 10\n      | _ => 11)\n    | _ => 20\n";
    assert_eq!(own, generated(written));
    assert!(own.contains("_ => {\n            20"), "{own}");
}

/// `List (String × T)` is a sorted map in Rust. These keep it what Lean's list is.
#[test]
fn a_list_of_named_values_keeps_every_name() {
    let kept = "def renamed (to : UInt32) (entry : String × UInt32) : String × UInt32 := match entry with\n  | (name, id) =>\n    let next := to\n    if id == 0 then (name, next) else entry\n\ndef each (to : UInt32) (all : List (String × UInt32)) : List (String × UInt32) := match all with\n  | [] => []\n  | entry :: rest => renamed to entry :: each to rest\n\ndef only (id : UInt32) (all : List (String × UInt32)) : List (String × UInt32) := match all with\n  | [] => []\n  | (name, own) :: rest => if own == id then (name, own) :: only id rest else only id rest\n\ndef upto (stop : String) (all : List (String × UInt32)) : List (String × UInt32) := match all with\n  | [] => []\n  | entry :: rest => match entry with\n    | (name, id) => if name == stop then [] else (name, id) :: upto stop rest\n\ndef one (name : String) : List (String × UInt32) := [(name, 1)]\n";
    holds(
        kept,
        &[
            "all.iter().map(|entry| renamed(to, entry)).collect()",
            "out.extend([(name.clone(), *own)]);",
            "BTreeMap::from([(name.to_owned(), 1)])",
        ],
    );
}

/// Each of these once became Rust that answers something else than Lean, with nothing said.
#[test]
fn what_rust_would_answer_otherwise_is_refused() {
    let named = "List (String × UInt32)";
    let walk = |name: &str, step: &str| {
        format!("def {name} (id : UInt32) (old : {named}) : {named} := match old with\n  | [] => []\n  | (key, own) :: rest => {step}\n")
    };
    let sorted = "goes on with each entry once, under the name it has";
    let cases = [
        // Lean's `lookup` finds the first of two entries with one name, and the map keeps the last.
        (format!("def f (id : UInt32) (old : {named}) : {named} := old ++ [(\"a\", id)]\n"), "`++` joins lists of named values"),
        (format!("def f (id : UInt32) (old : {named}) : {named} :=\n  let all := old ++ old\n  all\n"), "`++` joins lists of named values"),
        (format!("def f (id : UInt32) : {named} := [(\"b\", id), (\"a\", id)]\n"), "several named values in one list"),
        (format!("def f (id : UInt32) (names : List String) : {named} := match names with\n  | [] => []\n  | name :: rest => (name, id) :: f id rest\n"), "from a list that is none"),
        (walk("f", "(\"a\", id) :: f id rest"), sorted),
        (walk("f", "(key, own) :: (key, id) :: f id rest"), sorted),
        (walk("f", "[(key, own)] ++ f id rest"), sorted),
        (walk("f", "if own == id then [(key, id)] else (key, own) :: f id rest"), sorted),
        (walk("f", "(key, own) :: f id rest").replace("| [] => []", "| [] => [(\"z\", id)]"), sorted),
        (["def g (id : UInt32) (entry : String × UInt32) : String × UInt32 := match entry with\n  | (name, own) => (\"a\", own)\n", &walk("f", "0 :: f id rest").replace("(key, own) ::", "entry ::").replace("0 ::", "g id entry ::")].concat(), sorted),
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
