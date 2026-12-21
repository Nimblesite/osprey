# The checker protocol of [TYPES-DISCIPLINE-PROTOCOL] (spec 0050), version 3:
# one JSON request line on a checker's standard input, one JSON response line
# on its standard output. Implements [VERIFY-EMBEDDING-AST] and
# [VERIFY-EFFECTS-ANYWHERE].
#
# `src/toolchain/schemas/discipline.td` is the only definition of these types. `make models`
# generates `src/toolchain/crates/osprey-project/src/discipline/protocol_model.rs` from it;
# never edit the Rust. The generator's conventions are listed at the top of
# `src/toolchain/schemas/ast.td`; `#: attr X` puts the attribute `#[X]` on the next field.
typeDiagram
@skipTargets(rust)
alias U32 = Int
@skipTargets(rust)
alias U64 = Int
@skipTargets(rust)
alias Usize = Int
@skipTargets(rust)
alias Json = String

# One comment, markers included, at the position it starts.
#: derive Eq serde::Serialize serde::Deserialize
type Comment {
    # One-based line.
    line: U32
    # Zero-based byte column.
    column: U32
    # The comment as written.
    text: String
}

# The canonical AST of a module and the comments beside it
# ([VERIFY-EMBEDDING-AST]). Every flavor lowers to this one tree, so a
# checker reads structure and positions instead of scanning source text.
#: derive Eq serde::Serialize serde::Deserialize
type Ast {
    # The program, encoded as `osprey_ast::to_json` writes it: a type of
    # `src/toolchain/schemas/ast.td` is an object of its fields, a union variant an
    # object tagged by `kind`.
    program: Json
    # Every comment of the source, in source order.
    comments: List<Comment>
}

# The module handed to a checker.
#: derive Eq serde::Serialize serde::Deserialize
type Module {
    # Path as the user spelled it, for diagnostics only.
    path: String
    # `default`, `ml`, `python` or `typescript`.
    flavor: String
    # Full source text, marker included.
    source: String
    # The module as the frontend of its flavor parsed it, or `None` when
    # that frontend reports a syntax error: such a module is written in the
    # checker's own language, and only the checker can read it.
    #: attr serde(default)
    ast: Option<Ast>
}

# The export signature of one imported module, in ML signature syntax.
#: derive Eq serde::Serialize serde::Deserialize
type Import {
    # Qualified module name.
    name: String
    # Discipline that produced the signature.
    discipline: String
    # `signature Name ...` text.
    signature: String
    # Exported items the signature leaves out, each as `kind name` (a
    # `type` or a `value` of an `hm` module, which the seam does not render
    # yet); a checker that needs one refuses the import instead of
    # trusting a signature that looks complete.
    #: attr serde(default)
    omitted: List<String>
    # The module's guarded effects, as the checker that exported it tagged
    # them ([VERIFY-EFFECTS-ANYWHERE]).
    #: attr serde(default)
    effect_disciplines: Map<String, String>
    # What the discipline that exported the module promised about its
    # exports, in that discipline's own words; empty when it promised
    # nothing. The compiler never reads it: every module that imports this
    # one is sent back to that discipline in `caller` mode, so a promise
    # holds for every caller ([TYPES-DISCIPLINE-FACTS]).
    #: attr serde(default)
    facts: String
}

# Paths a checker may use for scratch and cache; it never reads sources itself.
#: derive Eq serde::Serialize serde::Deserialize
type Options {
    # Project directory.
    project_root: String
    # Directory the checker may cache into.
    cache_dir: String
    # The compiler running the seam, so a checker that delegates to
    # `osprey --check` or `osprey --signature` uses the same build.
    compiler: String
}

# One request: the module, the signatures of what it imports, and options.
#: derive Eq serde::Serialize serde::Deserialize
type Request {
    # Protocol version.
    version: U64
    # `module`: check the module and erase it. `caller`: the module is
    # checked by another discipline; judge only its uses of the imports
    # whose `facts` this discipline wrote, and erase nothing
    # ([TYPES-DISCIPLINE-FACTS]).
    mode: String
    # The module to check.
    module: Module
    # Imported signatures in dependency order.
    imports: List<Import>
    # Scratch locations.
    options: Options
}

# One diagnostic from a checker; the compiler prefixes `code` with `<name>/`.
#: derive Eq serde::Serialize serde::Deserialize
type Diagnostic {
    # Checker-chosen code.
    code: String
    # `error`, `warning` or `info`.
    severity: String
    # One-based line, when known.
    #: attr serde(default)
    line: Option<Usize>
    # Zero-based column of the diagnostic, when known.
    #: attr serde(default)
    column: Option<Usize>
    # Message text.
    message: String
}

# The erased module a checker wrote.
#: derive Eq serde::Serialize serde::Deserialize
type Erased {
    # Flavor the erased source is written in.
    flavor: String
    # Erased source text, accepted by the HM pipeline as it is.
    source: String
}

# One response: `accepted` with a signature and an erased module, or
# `rejected` with diagnostics.
#: derive Eq serde::Serialize serde::Deserialize
type Response {
    # Protocol version.
    version: U64
    # `accepted` or `rejected`.
    result: String
    # ML `signature` blocks, one per exported module.
    #: attr serde(default)
    signature: String
    # The erased module, present when accepted.
    #: attr serde(default)
    erased: Option<Erased>
    # Diagnostics, present when rejected and allowed as warnings when accepted.
    #: attr serde(default)
    diagnostics: List<Diagnostic>
    # Files outside the request the checker read to decide (a proof
    # certificate, say), relative to the project root. A cached answer is
    # reused only while every one of them is unchanged.
    #: attr serde(default)
    dependencies: List<String>
    # Effects of this module only one discipline may handle, keyed by the
    # effect's path inside its namespace (`Module::Effect`), each naming the
    # discipline a handler's module must be checked by. The compiler never
    # reads what the names mean ([VERIFY-EFFECTS-ANYWHERE]).
    #: attr serde(default)
    effect_disciplines: Map<String, String>
    # What this discipline promises about the exports of each module it
    # signed, keyed by the module's name in `signature`, as each importer's
    # `facts` receives it ([TYPES-DISCIPLINE-FACTS]).
    #: attr serde(default)
    facts: Map<String, String>
}
