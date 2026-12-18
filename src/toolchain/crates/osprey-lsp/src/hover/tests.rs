use super::*;
use crate::test_support::hover;
use crate::test_support::{col_of, ADD_SRC as SRC};
use crate::testkit::shows;
const U16: PositionEncoding = PositionEncoding::Utf16;

#[test]
fn hovering_a_parameter_in_the_body_holes_it_exactly_as_the_declaration_does() {
    // The declaration and the body are two views of ONE type, so they must
    // spell it the same way. `inferred_parameter` and `displayed_type`
    // rendered with `ToString` while the declaration path went through
    // `render_with_holes`, so hovering `xs` on line 0 showed `List<_>` and
    // hovering the same `xs` on line 2 showed `List<t5>` — the artefact
    // [TYPE-RENDER-HOLES] exists to keep away from a reader, reachable by
    // moving the cursor four lines.
    let src = "fn classify(xs) = match xs {\n  [] => 0\n  [head, ...tail] => listLength(xs)\n}\nlet e = classify([1])\n";
    let in_body = hover(src, "file:///c.osp", 2, 32, U16).expect("hover over `xs` in the body");
    assert!(
        !in_body.contains("t5") && !in_body.contains("<t"),
        "a body hover must not leak an inference artefact: {in_body}"
    );
    shows(&in_body, &["List<_>"]);
}

#[test]
fn hover_uses_signature_for_functions_and_builtins() {
    // Function and built-in signature rendering from [LSP-HOVER].
    assert!(hover(SRC, "file:///a.osp", 1, 12, U16)
        .is_some_and(|m| m.contains("fn add(a: int, b: int) -> int")));
    assert!(hover("fn main() = print(1)\n", "file:///a.osp", 0, 13, U16)
        .is_some_and(|m| m.contains("print")));
}

#[test]
fn an_ml_document_is_answered_in_the_ml_flavor_end_to_end() {
    // [LSP-FLAVOR-RENDER]
    // [FLAVOR-BOUNDARY] erases the authoring surface at the AST, so every
    // editor answer used to come back in Default spelling: an ML author
    // hovering `inc` read `fn inc(x: int) -> int` — syntax their frontend
    // rejects — inside an `osprey`-fenced block the ML TextMate grammar
    // does not highlight. Re-apply the flavor at the presentation edge.
    let ml = "inc : int -> int\ninc x = x + 1\n";
    let hov = hover(ml, "file:///tour.ospml", 1, 0, U16).expect("hover");
    crate::testkit::contents(&hov, &["```osprey-ml", "inc : int -> int"], &["fn inc("]);
    // The identical program under a `.osp` path keeps the Default spelling,
    // proving the flavor — not the content — drives the rendering.
    let default_src = "fn inc(x: int) -> int = x + 1\n";
    let plain = hover(default_src, "file:///a.osp", 0, 3, U16).expect("hover");
    shows(&plain, &["```osprey\n", "fn inc(x: int) -> int"]);
}

#[test]
fn hover_on_a_let_binding_uses_the_name_and_type_form() {
    // A `let` has no signature, so hover renders the `name: type` fallback.
    let src = "let limit: int = 10\nfn main() -> Unit = print(limit)\n";
    let md = hover(src, "file:///a.osp", 0, 5, U16).expect("hover");
    shows(&md, &["limit: int"]);
}

#[test]
fn hover_on_a_local_let_shows_inferred_type_and_docs() {
    // A `let` nested in a function block, with no type annotation, hovers
    // with the type the checker inferred for it plus its `///` docs — the
    // case the top-level-only outline used to miss entirely.
    // Implements [LSP-HOVER-VARIABLES], [LSP-HOVER-DOCS]
    let src = "fn main() -> int = {\n/// The greeting text.\nlet greeting = \"hi\"\n0\n}\n";
    let md = hover(src, "file:///a.osp", 2, 6, U16).expect("hover over the `greeting` binding");
    shows(&md, &["greeting: string", "The greeting text."]);
}

#[test]
fn hover_on_a_documented_default_function_renders_its_docs() {
    // A `///` block above a function surfaces under its signature.
    // Implements [LSP-HOVER-DOCS]
    let src = "/// Doubles `x`.\nfn dbl(x: int) -> int = x * 2\n";
    let md = hover(src, "file:///a.osp", 1, 4, U16).expect("hover over `dbl`");
    shows(&md, &["fn dbl(x: int) -> int", "Doubles `x`."]);

    let src = include_str!(
        "../../../../../osprey/tests/effects/resume/resume_outer_handler_bridge.test.osp"
    );
    let (line, col) = decl_of(src, "resumeOuterHandlerBridgeCase()");
    let md = hover(
        src,
        "file:///resume_outer_handler_bridge.test.osp",
        line,
        col,
        U16,
    )
    .expect("hover over documented bridge regression");
    shows(
        &md,
        &["This case verifies outer-handler reachability before and after resume."],
    );
}

#[test]
fn hover_on_performed_effect_operation_shows_type_and_effect_docs() {
    let src = concat!(
        "(** Records trace markers. *)\n",
        "effect Trace\n",
        "    control mark : string => Unit\n",
        "traced : Unit -> Unit ! Trace\n",
        "traced () = perform Trace.mark \"one\"\n",
        "handled () =\n",
        "    handle Trace\n",
        "        mark label => resume ()\n",
        "    traced ()\n",
    );
    let md = hover_at(src, "file:///trace.ospml", 4, "mark");

    shows(&md, &["Trace.mark"]);
    assert!(
        md.contains("string") && md.contains("Unit"),
        "operation type: {md}"
    );
    shows(&md, &["Records trace markers."]);
    for line in [2usize, 7] {
        let site = hover_at(src, "file:///trace.ospml", line, "mark");
        shows(
            &site,
            &["Trace.mark : string => Unit", "Records trace markers."],
        );
    }
}

/// A `static effect` hovers like a dynamic one: at its declaration, where a
/// `handle static` discharges it and where a `perform` names it qualified.
/// Only dynamic effects were collected, so the name hovered nothing.
#[test]
fn static_effect_names_hover_at_declaration_handler_and_perform() {
    let src = concat!(
        "module Backends {\n",
        "    /// Tensor operations a handler answers.\n",
        "    export static effect Tensor<B> {\n",
        "        build: fn(int) -> B\n",
        "    }\n",
        "    export fn onLists(work) = {\n",
        "        handle static Tensor<List<int>> {\n",
        "            build n => [n]\n",
        "        }\n",
        "        work()\n",
        "    }\n",
        "}\n",
        "fn make() = perform Backends::Tensor.build(1)\n",
    );
    for line in [2usize, 6, 12] {
        let md = hover_at(src, "file:///t.osp", line, "Tensor");
        shows(
            &md,
            &[
                "static effect Tensor<B>",
                "Tensor operations a handler answers.",
            ],
        );
    }
    let ml = "(** Tensor operations a handler answers. *)\nstatic effect Tensor B\n    build : int => B\n";
    let md = hover_at(ml, "file:///t.ospml", 1, "Tensor");
    shows(
        &md,
        &[
            "static effect Tensor",
            "Tensor operations a handler answers.",
        ],
    );
}

/// Hover the `ask` (line 3) and `tell` (line 5) operations `src` declares:
/// `ask` must carry its own doc, not `tell`'s, and the `tell` hover comes back
/// for the caller's own assertion.
fn effect_operation_hovers(src: &str, uri: &str) -> String {
    let ask = hover_at(src, uri, 3, "ask");
    let tell = hover_at(src, uri, 5, "tell");
    crate::testkit::contents(
        &ask,
        &["Ask the operator a question"],
        &["Announce a result"],
    );
    tell
}

/// Sibling operations must hover with their OWN prose. Before
/// [DOC-EFFECT-OP] every operation was handed the owning effect's doc, so
/// `ask` and `tell` rendered identically and the hover said nothing about
/// the operation actually under the cursor.
#[test]
fn ml_effect_operations_hover_with_their_own_docs() {
    let src = concat!(
        "(** Console conversation capability. *)\n",
        "effect Prompt\n",
        "    (** Ask the operator a question and read back their answer. *)\n",
        "    ask : string => int\n",
        "    (** Announce a result without expecting a reply. *)\n",
        "    tell : string => Unit\n",
    );
    let tell = effect_operation_hovers(src, "file:///p.ospml");
    crate::testkit::contents(&tell, &["Announce a result"], &["Ask the operator"]);
}

/// The Default flavor's `///` operation docs lower to the same model.
#[test]
fn default_effect_operations_hover_with_their_own_docs() {
    let src = concat!(
        "/// Console conversation capability.\n",
        "effect Prompt {\n",
        "    /// Ask the operator a question and read back their answer.\n",
        "    ask: fn(string) -> int\n",
        "    /// Announce a result without expecting a reply.\n",
        "    tell: fn(string) -> Unit\n",
        "}\n",
    );
    let tell = effect_operation_hovers(src, "file:///p.osp");
    shows(&tell, &["Announce a result"]);
}

/// An operation with no doc of its own still shows the owning effect's, so
/// adding per-operation docs never makes hover worse than it was.
#[test]
fn undocumented_operation_falls_back_to_the_effect_doc() {
    let src = concat!(
        "(** Records trace markers. *)\n",
        "effect Trace\n",
        "    mark : string => Unit\n",
    );
    let md = hover_at(src, "file:///t.ospml", 2, "mark");
    shows(&md, &["Records trace markers."]);
}

#[test]
fn ml_pipeline_hover_shows_its_native_documentation() {
    let src =
        include_str!("../../../../../osprey/tests/effects/resume/resume_lifo_audit.test.ospml");
    // The declaration is located by CONTENT, not a hard-coded line: this
    // fixture is a live regression suite that gains and loses lines.
    let (line, col) = decl_of(src, "pipeline ()");
    let md = hover(src, "file:///resume_lifo_audit.test.ospml", line, col, U16)
        .expect("hover over documented ML pipeline");

    shows(
        &md,
        &[
            "pipeline : Unit -> int",
            "This helper performs two ordered steps and combines their supplied values.",
        ],
    );
}

#[test]
fn hover_on_a_doc_link_resolves_to_the_referenced_element() {
    // A `[Symbol]` intra-doc link in a comment hovers to that symbol's own
    // docs ([DOC-LINK]) — here `[helper]` on the doc line of `main`.
    let src = "/// A helper.\n\
                   fn helper(n) = checkedAdd(n, 1)\n\
                   /// Calls [helper] to do the work.\n\
                   fn main() = helper(1)\n";
    let md = hover_at(src, "file:///a.osp", 2, "helper");
    // `helper` annotates nothing, so both slots come from the checker:
    // `n: int`, returning the `Result` that `checkedAdd` produces
    // ([ARITH-CHECKED], [LSP-HOVER-INFERRED-SIGNATURE]).
    shows(
        &md,
        &["fn helper(n: int) -> Result<int, ArithFault>", "A helper."],
    );
}

/// The annotation-free house style must still hover with real types: both
/// the parameter and the return type come from inference, in both flavors.
#[test]
fn unannotated_functions_hover_with_inferred_types() {
    let osp = "fn double(n) = n * 2\n";
    let md = hover_at(osp, "file:///d.osp", 0, "double");
    shows(&md, &["fn double(n: int) -> int"]);

    let ml = "double n = n * 2\n";
    let md = hover_at(ml, "file:///d.ospml", 0, "double");
    shows(&md, &["double : int -> int"]);
}

#[test]
fn hover_on_a_dotted_doc_link_resolves_the_owner() {
    // `[Console.emit]` resolves to the `Console` effect declaration.
    let src = "/// Emits lines.\n\
                   effect Console { emit: fn(string) -> Unit }\n\
                   /// Uses [Console.emit] to print.\n\
                   fn go() = 1\n";
    let md = hover_at(src, "file:///a.osp", 2, "Console");
    assert!(
        md.contains("Console") && md.contains("Emits lines."),
        "{md}"
    );
}

#[test]
fn hover_on_a_parameter_shows_its_type_inside_its_own_body() {
    // A parameter is not a `let`, so the binding table never held it and
    // hovering one — the most common hover in any typed body — returned
    // nothing at all. Implements [LSP-HOVER-WRITTEN].
    let annotated = hover_at(SRC, "file:///a.osp", 0, "(a, b)");
    shows(&annotated, &["a: int"]);

    // With no annotation the type still comes from the checker, which is
    // the whole point of a Hindley-Milner surface: nothing was written.
    let inferred = "fn twice(n) = n * 2\n";
    let md = hover(inferred, "file:///a.osp", 0, 14, U16).expect("hover over `n`");
    shows(&md, &["n: int"]);

    // A parameter is in scope only inside its own function: `n` must not
    // answer from `twice` while the cursor is in a later declaration.
    let two = "fn twice(n) = n * 2\nfn other() = 1\n";
    assert!(hover(two, "file:///a.osp", 1, 13, U16).is_none());

    // [LSP-HOVER-PARAM-DOCS] A parameter is documented in its function's
    // `# Parameters` section, but hovering `work` showed only its type.
    for (uri, src, call) in [
        (
            "file:///a.osp",
            "/// Runs work.\n///\n/// # Parameters\n/// - work: what runs under the handler.\nfn under(work) = work()\n",
            "work()",
        ),
        (
            "file:///a.ospml",
            "(** Runs work.\n\n    # Parameters\n    - work: what runs under the handler. *)\nunder work = work ()\n",
            "work ()",
        ),
    ] {
        let md = hover_at(src, uri, 4, call);
        shows(&md, &["what runs under the handler."]);
    }
}

#[test]
fn hover_on_a_written_type_name_explains_it() {
    // Hovering the `int` in an annotation used to return nothing, because
    // no source file declares it. Implements [LSP-HOVER-WRITTEN].
    let md = hover(SRC, "file:///a.osp", 0, 11, U16).expect("hover over `int`");
    shows(&md, &["int", "64 bits, signed"]);
    // A declared type still resolves to its declaration, not to this table.
    let declared = "type Shade = Light | Dark\nfn pick(s: Shade) = s\n";
    let hovered = hover(declared, "file:///a.osp", 1, 12, U16).expect("hover over `Shade`");
    shows(&hovered, &["Shade"]);
}

#[test]
fn hover_on_a_keyword_explains_it() {
    // Pure syntactic keywords — `match`, `handle`, `in` — had no hover at
    // all, while the type/constructor tokens the highlighter colours the
    // same way (`Unit`, `Result`, `Some`) did. Every keyword must hover.
    // Implements [LSP-HOVER-KEYWORD].
    let src = "fn main() =\n\
                   handle Log { emit msg => resume msg }\n\
                   in match 1 { _ => 0 }\n";
    for (line, kw) in [(1usize, "handle"), (2, "in"), (2, "match")] {
        let md = hover_at(src, "file:///a.osp", line, kw);
        assert!(md.contains(kw), "hover for `{kw}` names it: {md}");
    }
    // [BLOCK-USE] `use` is a keyword in both flavors, so it hovers too.
    for (src, uri) in [
        (
            "fn main() = {\n    use x <- andThen(Success { value: 1 })\n    x\n}\n",
            "file:///a.osp",
        ),
        (
            "main () =\n    use x <- andThen (Success(value = 1))\n    x\n",
            "file:///a.ospml",
        ),
    ] {
        let md = hover_at(src, uri, 1, "use");
        assert!(
            md.contains("rest of its block"),
            "hover for `use` in {uri}: {md}"
        );
    }
}

#[test]
fn hovering_a_documented_test_call_shows_that_cases_own_documentation() {
    // [TESTING-DOC-HOVER] The `test` callee resolves to a built-in whose
    // generic signature says nothing about the case being declared. Hovering
    // it must answer with the `///` block written above THAT case.
    let src = "\
fn add(a, b) = a + b

/// Addition is commutative.
///
/// # Parameters
/// - left: the first addend
///
/// # Since
/// 0.3
test(\"commutes\", fn() => expect(add(1, 2), add(2, 1)))

/// Zero is the additive identity.
test(\"identity\", fn() => expect(add(5, 0), 5))
";
    let first = hover(src, "file:///suite.test.osp", 9, 1, U16).expect("hover over `test`");
    assert!(first.starts_with("**Test:** commutes"), "{first}");
    shows(
        &first,
        &[
            "Addition is commutative.",
            "**Parameters**",
            "- `left` — the first addend",
            "**Since**",
            "0.3",
        ],
    );
    // The SECOND case's hover shows the second case's docs, not the first's.
    let second = hover(src, "file:///suite.test.osp", 12, 1, U16).expect("hover over `test`");
    assert!(second.starts_with("**Test:** identity"), "{second}");
    crate::testkit::contents(
        &second,
        &["Zero is the additive identity."],
        &["Addition is commutative."],
    );
}

#[test]
fn hovering_an_undocumented_test_call_names_the_case() {
    // [TESTING-DOC] With no doc comment there is still something better to
    // say than the built-in's signature: which case is declared here.
    let src = "test(\"bare case\", fn() => expect(1, 1))\n";
    let md = hover(src, "file:///suite.test.osp", 0, 1, U16).expect("hover over `test`");
    assert_eq!(md, "**Test:** bare case");
}

#[test]
fn hovering_an_ml_test_call_shows_its_block_documentation() {
    // [TESTING-DOC][DOC-SIGIL-ML] the ML `(** … *)` form reaches the same
    // hover through the shared doc model.
    let src = "add a b = a + b\n\n\
                   (** Addition is commutative. *)\n\
                   test \"commutes\" (\\() => check \"c\" (add 1 2) (add 2 1))\n";
    let md = hover(src, "file:///suite.test.ospml", 3, 1, U16).expect("hover over `test`");
    assert!(md.starts_with("**Test:** commutes"), "{md}");
    shows(&md, &["Addition is commutative."]);
}

#[test]
fn hovering_test_away_from_a_case_falls_back_to_the_builtin() {
    // [TESTING-DOC] the special case is line-scoped: the word `test` used
    // anywhere else still resolves through the ordinary lookup chain, so a
    // user-declared `test` binding keeps hovering as itself.
    let src = "/// A local shadow.\nlet test = 1\nprint(\"${test}\")\n";
    let md = hover(src, "file:///a.osp", 1, 5, U16).expect("hover over the binding");
    crate::testkit::contents(&md, &["test: int", "A local shadow."], &["**Test:**"]);
}

/// Hover at the first `needle` on 0-based `line`, failing with a message
/// naming the needle and line when nothing answers — the cursor placement
/// every doc-hover test repeats.
fn hover_at(src: &str, uri: &str, line: usize, needle: &str) -> String {
    let row = u32::try_from(line).unwrap_or_else(|_| panic!("line {line} does not fit"));
    hover(src, uri, row, col_of(src, line, needle), U16)
        .unwrap_or_else(|| panic!("no hover for `{needle}` on line {line} of {uri}"))
}

/// The 0-based (line, column) of a cursor sitting inside the declaration
/// whose line contains `needle`. Fixtures under `src/osprey/tests/` are live
/// regression suites, so anchoring on content keeps these hovers pinned to
/// the declaration rather than to a line number that drifts.
fn decl_of(src: &str, needle: &str) -> (u32, u32) {
    let (index, text) = src
        .lines()
        .enumerate()
        .find(|(_, text)| text.contains(needle))
        .unwrap_or_else(|| panic!("no line containing `{needle}`"));
    let at = text.find(needle).expect("needle on found line");
    let line = u32::try_from(index).expect("line fits");
    (line, u32::try_from(at).expect("column fits") + 1)
}

#[test]
fn hovering_a_namespace_or_module_name_shows_its_docs_in_both_flavors() {
    // [LSP-HOVER] [DOC-MODEL]: the Module Explorer shows this exact hover, so a
    // scope's `///` must reach it whichever flavor declared the scope.
    let ml = "(** The whole app lives here. *)\nnamespace app\n\n(** Outer groups values. *)\nmodule Outer\n    export one = 1\n\nprint \"${Outer::one}\"\n";
    let space = hover(ml, "file:///main.ospml", 1, 10, U16).expect("ML namespace hover");
    shows(&space, &["namespace app", "The whole app lives here."]);
    let module = hover(ml, "file:///main.ospml", 4, 7, U16).expect("ML module hover");
    shows(&module, &["module app::Outer", "Outer groups values."]);
    let plain = "/// The whole app lives here.\nnamespace app;\n\n/// Outer groups values.\nmodule Outer {\n    export fn one() = 1\n}\n";
    let space = hover(plain, "file:///main.osp", 1, 10, U16).expect("namespace hover");
    shows(&space, &["namespace app", "The whole app lives here."]);
    let module = hover(plain, "file:///main.osp", 4, 7, U16).expect("module hover");
    shows(&module, &["module app::Outer", "Outer groups values."]);
}

#[test]
fn hover_on_a_type_shows_its_declaration_and_its_docs() {
    // #600: hovering a type answered only `name : type`, with no fields,
    // variants or documentation, in the editor and in the Modules view.
    let src = "/// A point on the plane.\ntype Point = { x: int, y: int }\n\n\
               /// Light or dark.\ntype Shade = Light | Dark\n\n\
               fn origin() -> Point = Point { x: 0, y: 0 }\n";
    let record = hover(src, "file:///a.osp", 1, 5, U16).expect("hover over `Point`");
    shows(
        &record,
        &["Point", "x: int", "y: int", "A point on the plane."],
    );
    let union = hover(src, "file:///a.osp", 4, 5, U16).expect("hover over `Shade`");
    shows(&union, &["Shade", "Light", "Dark", "Light or dark."]);
    let used = hover(src, "file:///a.osp", 6, 16, U16).expect("hover over a use of `Point`");
    shows(&used, &["x: int", "A point on the plane."]);
    let more = "type UserId = int\ntype Opt<T> = Has { value: T } | Empty\n";
    let alias = hover(more, "file:///b.osp", 0, 5, U16).expect("hover over an alias");
    shows(&alias, &["type UserId = int"]);
    let generic = hover(more, "file:///b.osp", 1, 5, U16).expect("hover over a generic union");
    shows(&generic, &["type Opt<T> = Has { value: T } | Empty"]);
    let ml = "(** A point on the plane. *)\ntype Point =\n    x : int\n    y : int\n";
    let ml_record = hover(ml, "file:///a.ospml", 1, 5, U16).expect("hover over ML `Point`");
    shows(&ml_record, &["Point", "x", "int", "A point on the plane."]);
}
