//! [MATH-CODE-REFUSALS] What the C, Rust, record, cell, LLVM and tree targets refuse, and what each says: a source
//! that a target cannot write never becomes code that means something else.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{generate_llvm, generate_trees, CStyle, Lean, TreeStyle};

type Case<'a> = (&'a str, &'a str);

const PAIR: &str = "structure Pair where\n  left : Int64\n  right : Int64\n\n";
const CELLS: &str = "def put (cells : Int64 → Int64) (slot value other : Int64) : Int64 :=\n  if other == slot then value else cells other\n\nstructure Row where\n  size : Int64\n  cells : Int64 → Int64\n\n";

/// Holds each source, behind `head`, to the refusal that `written` gives.
fn refuses(head: &str, cases: &[Case<'_>], written: impl Fn(&str) -> Result<String, String>) {
    for (source, why) in cases {
        let whole = [head, source].concat();
        let answer = written(&whole).expect_err(&whole);
        assert!(
            answer.contains(why),
            "no `{why}` in `{answer}` for:\n{whole}"
        );
    }
}

fn c(source: &str) -> Result<String, String> {
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let lean = Lean::read("Case.lean", source).and_then(|lean| lean.c(style));
    lean.map_err(|refusal| refusal.to_string())
}

fn rust(source: &str) -> Result<String, String> {
    let lean = Lean::read("Case.lean", source).and_then(|lean| lean.rust());
    lean.map_err(|refusal| refusal.to_string())
}

#[test]
fn the_c_target_refuses_what_c_cannot_hold() {
    let cases = [
        (
            "def half (x : Float) : Float := x / 2\n",
            "`half` cannot be C: it holds a `Float`",
        ),
        (
            "def one (a : Int64) : Bool := 2.5 < 3.5 && a == 1\n",
            "`Float` literal",
        ),
        (
            "structure Wide where\n  size : Float\n",
            "`size` is no word or `Bool`",
        ),
        (
            "def f (int : Int64) : Int64 := int\n",
            "`int` would be `int`, which C keeps for itself",
        ),
        (
            "def f (sizeT : Int64) : Int64 := sizeT\n",
            "`size_t`, which C keeps for itself",
        ),
        (
            "def f (a : Int64) : Int64 :=\n  let short := a\n  short\n",
            "`short` would be `short`, which C keeps for itself",
        ),
        (
            "def f (a : Int64) : Int64 :=\n  let b :=\n    let c := a + 1\n    c + c\n  b\n",
            "a `let` inside a `let` value",
        ),
        (
            "def f (a : UInt64) (cells : Int64 → Int64) : UInt64 := a\n",
            "its cells hold `Int64` and it is unsigned",
        ),
    ];
    refuses("", &cases, c);
}

#[test]
fn a_record_is_refused_where_its_fields_do_not_fit() {
    let cases = [
        (
            "structure pair where\n  a : Int64\n",
            "a record's name is a capital ASCII letter",
        ),
        (
            "structure Int64 where\n  a : Bool\n",
            "`Int64` is already a type",
        ),
        (
            "structure Pair where\n  a : Int64\n",
            "`Pair` is already a type",
        ),
        (
            "structure One :=\n  a : Int64\n",
            "a record reads `structure Name where`",
        ),
        (
            "structure None where\n\ndef f (a : Int64) : Int64 := a\n",
            "`None` has no field",
        ),
        (
            "structure Two where\n  a a : Int64\n",
            "`a` is already a field",
        ),
        (
            "structure Nest where\n  pair : Pair\n",
            "not another record",
        ),
        (
            "def f (p : Pair) : Int64 := p.middle\n",
            "this record has no field `middle`",
        ),
        (
            "def f (a : Int64) : Pair := { left := a }\n",
            "the field `right` has no value here",
        ),
        (
            "def f (a : Int64) : Pair := { left := a, left := a }\n",
            "`left` has two values here",
        ),
        (
            "def f (a : Int64) : Pair := { left := a, up := a }\n",
            "`up` is not a field of this record",
        ),
        (
            "def f (a : Int64) : Pair := { left := a, right := true }\n",
            "this field",
        ),
        (
            "def f (a : Int64) : Pair := { a with left := a }\n",
            "`with` changes a record",
        ),
        (
            "def f (a : Int64) : Int64 := { left := a, right := a }\n",
            "nothing here says which record this is",
        ),
        (
            "def f (p q : Pair) : Bool := p == q\n",
            "compare the fields of a record",
        ),
        ("def f (p : Pair) : Pair := -p\n", "the operand of `-`"),
        ("def f (p q : Pair) : Pair := min p q\n", "min"),
    ];
    refuses(PAIR, &cases, c);
    refuses(
        PAIR,
        &[("def f (a : Int64) : Int64 := a\n", "`Pair` cannot be Rust")],
        rust,
    );
}

#[test]
fn a_cell_is_written_only_in_the_record_a_definition_answers() {
    let cases = [
        (
            "def f (cells : Int64 → Int64) (a : Int64) : Int64 := (put cells a a) a\n",
            "it stores a cell anywhere but in a field",
        ),
        ("def f (cells : Int64 → Bool) (a : Int64) : Int64 := a\n", "cells are `Int64 → Int64`"),
        ("def f (cells : Int64 → Int64) : Int64 := cells true\n", "the number of a cell"),
        (
            "structure Two where\n  one : Int64 → Int64\n  two : Int64 → Int64\n\ndef f (t : Two) (a : Int64) : Two :=\n  { one := put t.one a a, two := put t.two a a }\n",
            "it stores two cells in one answer",
        ),
        (
            "structure Two where\n  one : Int64 → Int64\n  two : Int64 → Int64\n\ndef f (t : Two) (a : Int64) : Two :=\n  { t with one := put t.one a a }\n",
            "answers a second row beside it",
        ),
    ];
    refuses(CELLS, &cases, c);
    let alone = CELLS.split("structure").next().expect("the store");
    refuses(
        alone,
        &[(
            "",
            "`put` cannot be Rust: only the C target reads and writes cells",
        )],
        rust,
    );
    let row = "def f (row : Row) (a : Int64) : Row := { row with cells := put row.cells a (row.cells a + 1) }\n";
    let written = c(&[CELLS, row].concat()).expect("one store in the answer");
    let (read, write) = (
        written.find("int64_t * const cells_ = row.cells;"),
        written.find("cells_[a] = "),
    );
    assert!(
        read.is_some() && read < write,
        "the cells are read before the write:\n{written}"
    );
}

/// C changes the cells in place and Lean keeps the old row, so nothing may go on after a definition that stores.
#[test]
fn a_definition_that_stores_is_only_ever_a_whole_answer() {
    let head = [CELLS, "def set (row : Row) (a : Int64) : Row := { row with cells := put row.cells a a }\n\ndef again (row : Row) (a : Int64) : Row := if a > 0 then set row a else row\n\ndef first (row : Row) : Int64 := row.cells 0\n\ndef seen (row : Row) : Row := { row with size := row.cells 0 }\n\n"].concat();
    let stores = "changes a cell in place; make that call the whole answer";
    let cases = [
        // Lean answers the old cell here, and C would answer the new one.
        ("def f (row : Row) (a : Int64) : Int64 :=\n  let next := set row a\n  next.size + row.cells a\n", stores),
        ("def f (row : Row) (a : Int64) : Int64 := (set row a).size + first row\n", stores),
        ("def f (row : Row) (a : Int64) : Int64 := first (again row a)\n", stores),
        ("def f (row : Row) (a : Int64) : Row := set (set row a) a\n", stores),
        ("def f (row : Row) (a : Int64) : Bool := a > 0 && (again row a).size > a\n", stores),
        ("def f (row : Row) (a : Int64) : Row := { row with size := (set row a).size }\n", stores),
        ("def f (row : Row) : Int64 := (seen row).size\n", "reads a cell for a record; make that call the whole answer"),
        ("def f (row : Row) : Int64 :=\n  let next : Row := { row with size := row.cells 0 }\n  next.size\n", "it reads a cell into a record that is not its whole answer"),
    ];
    refuses(&head, &cases, c);
    let whole = "def f (row : Row) (a : Int64) : Row :=\n  let b := first row\n  if a > b then again row b else set row a\n";
    let written = c(&[&head, whole].concat()).expect("each call is a whole answer");
    for line in ["return t_again(row, b);", "return t_set(row, a);"] {
        assert!(written.contains(line), "no `{line}` in:\n{written}");
    }
}

/// A `let` takes the type of its value, whatever the value is.
#[test]
fn a_c_local_has_the_type_of_its_value() {
    let source = "def big (a : Int64) : Bool := a > 9\n\ndef f (p : Pair) (row : Int64 → Int64) (on : Bool) (a : Int64) : Int64 :=\n  let same := p\n  let left := same.left\n  let cell := row left\n  let test := big a\n  let off := !on\n  let none := false\n  let more := if off then cell else 3\n  if test && none then more + cell else cell\n";
    let written = c(&[PAIR, source].concat());
    let written = written.expect("every value has a C type");
    for local in [
        "const t_pair same = p;",
        "const int64_t left = same.left;",
        "const int64_t cell = row[left];",
        "const bool test = t_big(a);",
        "const bool off = !on;",
        "const bool none = false;",
        "const int64_t more = (off ? cell : INT64_C(3));",
    ] {
        assert!(written.contains(local), "no `{local}` in:\n{written}");
    }
}

#[test]
fn an_agreement_is_only_over_integers() {
    let agreement = |source: &str| {
        let lean = Lean::read("Case.lean", source).and_then(|lean| lean.agreement());
        lean.map(|both| both.rust)
            .map_err(|refusal| refusal.to_string())
    };
    refuses(
        PAIR,
        &[("def f (a : Int64) : Int64 := a\n", "`Pair` cannot be Rust")],
        agreement,
    );
    let float = [(
        "def half (x : Float) : Float := x / 2\n",
        "`half` cannot be Rust: it holds a `Float`",
    )];
    refuses("", &float, agreement);
}

/// The Lean side calls a definition by the name it has there: inside its namespace, or at the root when it has none.
#[test]
fn an_agreement_calls_a_definition_where_lean_has_it() {
    let double = "def double (a : Int64) : Int64 := a + a\n";
    for (head, tail, called) in [
        ("", "", "(double p0)"),
        ("namespace Other\n", "end Other\n", "(Other.double p0)"),
        (
            "namespace app.Case\n",
            "end app.Case\n",
            "(app.Case.double p0)",
        ),
    ] {
        let source = [head, double, tail].concat();
        let lean = Lean::read("Case.lean", &source).expect(&source);
        let both = lean.agreement().expect(&source);
        assert!(both.lean.starts_with("import Case\n"), "{}", both.lean);
        assert!(both.lean.contains(called), "no {called} in:\n{}", both.lean);
        assert!(both.rust.contains("generated::double(p0)"), "{}", both.rust);
    }
}

#[test]
fn a_command_that_is_no_definition_is_refused_where_it_stands() {
    let cases = [
        (
            "/-- Doc. -/\n5\n",
            "2:0: UnsupportedCommand: this does not begin a command",
        ),
        (
            "private 5\n",
            "1:8: UnsupportedCommand: this does not begin a command",
        ),
        (
            "private theorem no : True := trivial\n",
            "1:8: UnsupportedCommand: `theorem` does not begin a command",
        ),
    ];
    refuses("", &cases, c);
}

/// A blank line in a comment has none of the indentation that the other lines share.
#[test]
fn a_comment_keeps_its_blank_lines_and_its_layout() {
    let source =
        "/-- Doubles.\n\n    # Examples\n      two -/\ndef double (a : Int64) : Int64 := a + a\n";
    let written = rust(source).expect("the fragment");
    let comment: Vec<&str> = written
        .lines()
        .filter(|line| line.starts_with("///"))
        .map(str::trim_end)
        .collect();
    let wanted = ["/// Doubles.", "///", "/// # Examples", "///   two"];
    assert_eq!(comment, wanted, "{written}");
}

#[test]
fn the_llvm_target_refuses_a_source_it_cannot_read() {
    let head = "import llvm_ops\nopen Llvm\nnamespace codegen.M\n/-- Doc. -/\n@[inline] def g (a : BitVec w) : BitVec w × Bool := (a, true)\n/-- Doc. -/\n";
    let cases = [
        ("@[inline] def f (a : BitVec w) : BitVec w := g a\nend codegen.M\n", "`g` has more than one answer"),
        ("@[inline] def f (a : BitVec w) : BitVec w := near a\nend codegen.M\n", "`near` is not a parameter"),
        ("@[inline] def f (a a : BitVec w) : BitVec w := a\nend codegen.M\n", "`a` is taken or not plain ASCII"),
        ("@[inline] def sdiv (a : BitVec w) : BitVec w := a\nend codegen.M\n", "`sdiv` is taken or not plain ASCII"),
        ("@[inline] def f (a : BitVec w) : BitVec w := -a\nend codegen.M\n", "only a number takes a sign"),
        ("@[inline] def f (a : BitVec w) : BitVec w := a < a\nend codegen.M\n", "expected a Word, found a Bool"),
        ("@[inline] def f (a : BitVec w) : BitVec w := true + a\nend codegen.M\n", "the left operand is a Bool"),
        (
            "@[inline] def f (a : BitVec w) : BitVec w := BitVec.intMin 8\nend codegen.M\n",
            "a definition has one width",
        ),
        (
            "@[inline] def f (a : BitVec w) : BitVec w := 99999999999999999999\nend codegen.M\n",
            "`99999999999999999999` is not a word",
        ),
        (
            "@[inline] def f (a : BitVec w) : BitVec w := a\nend codegen.M\ndef h\n",
            "nothing may follow the namespace",
        ),
        ("@[inline] def f (a : BitVec w) : BitVec w := a\n@[inline] def h (a : BitVec w) : BitVec w := a\n", "`/-- … -/`"),
        ("@[inline] def f (a : BitVec 8) : BitVec 8 := a\n/-- Doc. -/\n@[inline] def h (a : BitVec w) : BitVec w := f a\nend codegen.M\n", "`f` is for another width"),
        ("@[inline] def (a : BitVec w) : BitVec w := a\nend codegen.M\n", "is missing here"),
    ];
    let llvm =
        |source: &str| generate_llvm("M.lean", source).map_err(|refusal| refusal.to_string());
    refuses(head, &cases, llvm);
    refuses(
        "",
        &[("namespace codegen.M\nend codegen.M\n", "expected `import`")],
        llvm,
    );
}

#[test]
fn the_tree_target_refuses_what_it_would_have_to_guess() {
    let head = "inductive Tree where\n  | leaf (id : UInt32)\n  | node (name : String) (kids : List Tree)\n\n";
    let cases = [
        ("def f (id : UInt32) : List UInt32 := [near]\n", "`near` is not known"),
        ("def f (id : UInt32) : UInt32 := (id, id)\n", "a Pair(Word, Word) stands where a Word is expected"),
        ("def f (id : UInt32) : UInt32 := (none, id)\n", "a pair stands where none is expected"),
        ("def f (id : UInt32) : UInt32 := [id]\n", "a List(Word) stands where a Word is expected"),
        ("def f (id : UInt32) : UInt32 := [none]\n", "a list stands where none is expected"),
        ("def f (id : UInt32) : Option UInt32 := .most id\n", "an `Option` is `none` or `some x`"),
        ("def f (id : UInt32) : UInt32 := fun x => x\n", "a function is only an argument"),
        ("def g (id : UInt32) : UInt32 := id\ndef f (id : UInt32) : UInt32 := g id id\n", "it calls `g` with 2 arguments"),
        (
            "def g (on : UInt32 → Bool) (id : UInt32) : Bool := on id\ndef f (id : UInt32) : Bool := g true id\n",
            "a function argument is a name or a `fun`",
        ),
        ("def f (id : UInt32) : Bool := id.contains id\n", "`contains` reads no list"),
        ("def f (id : UInt32) : Bool := near.isEmpty\n", "`isEmpty` reads what does not say its type"),
        ("def f (ids : List UInt32) : Option UInt32 := ids.lookup 1\n", "`lookup` reads a map"),
        ("def f (id : UInt32) (ids : List UInt32) : List UInt32 := id :: ids\n", "`::` stands only in a walk along a list"),
        ("def f (id : UInt32) : UInt32 := 4294967296\n", "`4294967296` is no `UInt32`"),
        ("def f (id : UInt32) : UInt32 := match near with | 1 => 2 | _ => id\n", "takes apart what does not say its type"),
        ("def f (id : UInt32) : UInt32 :=\n  let more := near\n  more\n", "the value of `more` does not say its type"),
        ("def f (id : UInt32) : UInt32 := match id with | \"a\" => 1 | _ => id\n", "a pattern does not fit"),
        ("def f (id : Option UInt32) : UInt32 := match id with | .few x => x | _ => 0\n", "an `Option` is `none` or `some x`"),
        ("def f (tree : Tree) : UInt32 := match tree with | .leaf id more => id | _ => 0\n", "`.leaf` with 2 parts is no constructor here"),
        ("def f (id : UInt32) : UInt32 := if id == 1 then 2\n", "`else` is missing here"),
        ("def f (id : UInt32) : UInt32 := (1) id\n", "only a name takes arguments"),
        ("def f (id : UInt32) : UInt32 :=\n", "a term is missing here"),
        ("def f (id : UInt32) : UInt32 := match id with | => 1\n", "a pattern is missing here"),
        ("inductive Next\n  | one\n", "write `where` after the type's name"),
        (
            "def all (ids : List UInt32) : Bool := match ids with\n  | [] => true\n  | _ :: rest => true == all rest\n",
            "it compares the answer for the rest of a list",
        ),
    ];
    let style = TreeStyle {
        names: &[],
        public: &[],
        imports: &[],
    };
    refuses(head, &cases, |source| {
        generate_trees("Case.lean", source, style).map_err(|refusal| refusal.to_string())
    });
}
