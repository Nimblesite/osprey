# The canonical Osprey AST: the one tree every flavor lowers to and every later
# phase reads. Implements [TARGET-STAGES-MODELS].
#
# `src/toolchain/schemas/ast.td` is the only definition of these types. `make models`
# generates `src/toolchain/crates/osprey-ast/src/model.rs` from it; never edit the Rust.
#
# Rust conventions read by the generator (`scripts/make/rust-model.py`):
# - A `#` comment above an item is its documentation.
# - `#: derive A B` adds derives to the `Debug, Clone, PartialEq` every type has.
# - `#: default` marks the default variant; `#: crate` makes a field crate-private.
# - `#: attr X` puts the attribute `#[X]` on the next field, or on the next type when written above one.
# - `U64`, `Usize`, `Map<K, V>` and `Json` are `u64`, `usize`, `BTreeMap<K, V>` and
#   JSON text kept as written (`discipline::tree::Tree`).
# - `U32`, `Box<T>` and `Pair<A, B>` are Rust's `u32`, `Box<T>` and `(A, B)`.
#   The arguments of `Pair` are plain names.
# - A field name ending in `_` drops it: `alias` and `function` are typeDiagram
#   keywords.
# - One item per line; a positional variant is written on one line as
#   `Name { _0: A, _1: B }`.
typeDiagram
@skipTargets(rust)
alias U32 = Int
@skipTargets(rust)
type Box<T> { value: T }
@skipTargets(rust)
type Pair<A, B> { first: A second: B }

# A source position: 1-based line, 0-based column.
#: derive Copy Eq Default
type Position {
    # 1-based source line.
    line: U32
    # 0-based column within the line.
    column: U32
}

# A canonical namespace/module/member path (`Tax::Rates::standard`).
#
# Paths are structured at the flavor boundary so later phases never have to
# split source spelling or confuse qualification with value member access.
#: derive Eq Hash Default
type SymbolPath {
    # Path segments in source order. A well-formed source path is non-empty;
    # the empty value is useful for namespace-only imports.
    segments: List<String>
}

# A logical namespace label. Quotedness is preserved because quoted labels
# (notably slash labels) require an import alias before qualified use.
#: derive Eq Hash
union NamespaceName {
    # An ordinary identifier label (`billing`).
    Identifier { _0: String }
    # A quoted opaque label (`"billing/api"`). The stored value is unquoted.
    Quoted { _0: String }
}

# The namespace plus optional nested path named by an import.
#: derive Eq
type ImportTarget {
    # Logical namespace label (never a physical file path).
    namespace: NamespaceName
    # Module path inside the namespace; empty for a namespace-only import.
    path: SymbolPath
}

# One explicitly imported member and its optional local alias.
#: derive Eq
type ImportMember {
    # Exported member name.
    name: String
    # Local name introduced by `as`, when present.
    alias_: Option<String>
}

# The surface selected from an import target.
#: derive Eq
union ImportSelection {
    # Import the target namespace/module as a whole.
    Whole
    # Import only the listed exported members.
    Members { _0: List<ImportMember> }
    # Import every exported member (policy-checked in project mode).
    Wildcard
}

# A canonical import edge as contributed by one source file.
#: derive Eq
type ImportDecl {
    # Namespace/module being imported.
    target: ImportTarget
    # Alias for the whole target (`import billing::Tax as T`).
    alias_: Option<String>
    # Whole target, explicit member list, or wildcard.
    selection: ImportSelection
    # Source position of the `import` keyword.
    position: Option<Position>
}

# Whether a module owns ordinary declarations or durable private state.
#: derive Copy Eq
union ModuleKind {
    # A closed, stateless-by-default module boundary.
    Plain
    # A declared owner of durable private mutable state.
    State
}

# Visibility of a declaration inside a closed module.
#: derive Copy Eq
union Visibility {
    # Visible only inside the owning module.
    Private
    # Part of the module's public surface.
    Exported
}

# A module/signature ascription (`: StoreSig` / `: StoreSig + extra`).
#: derive Eq
type SignatureAscription {
    # Signature path being ascribed.
    path: SymbolPath
    # Whether exports beyond the signature are explicitly allowed.
    allow_extra: Bool
}

# A parsed program: the sequence of top-level statements.
#: derive Default
type Program {
    # Top-level statements in source order.
    statements: List<Stmt>
    # The file's own `//!` documentation, when written. Inner scope: it
    # documents the file that contains it, not the first declaration in it
    # ([DOC-SIGIL-INNER]).
    doc: Option<DocComment>
}

# A type expression — `Result<Int, string>`, `[String]`, `fn(Int) -> Bool`.
type TypeExpr {
    # The head type name (`Result`, `Int`, the array/function marker aside).
    name: String
    # Generic arguments, e.g. `Int`/`Error` in `Result<Int, string>`.
    generic_params: List<TypeExpr>
    # Whether this is an array type `[T]`.
    is_array: Bool
    # The element type when [`is_array`](Self::is_array) is set.
    array_element: Option<Box<TypeExpr>>
    # Whether this is a function type `fn(...) -> R`.
    is_function: Bool
    # Parameter types when [`is_function`](Self::is_function) is set.
    parameter_types: List<TypeExpr>
    # Return type when [`is_function`](Self::is_function) is set.
    return_type: Option<Box<TypeExpr>>
    # Source position, when the parser recorded one.
    position: Option<Position>
}

# A function parameter with an optional type annotation.
type Parameter {
    # Parameter name.
    name: String
    # Declared type, if annotated (otherwise inferred).
    ty: Option<TypeExpr>
    # Lowering inserted a leading self-alias to check an additional written
    # inline type against a standalone signature. That alias is part of this
    # source parameter, not a separately written local binding.
    inline_constraint: Bool
}

# An `extern fn` parameter — type annotation required.
type ExternParameter {
    # Parameter name.
    name: String
    # Declared type (mandatory for externs).
    ty: TypeExpr
}

# A variant of a union type.
type TypeVariant {
    # Variant constructor name.
    name: String
    # Declared fields, in layout order.
    fields: List<TypeField>
}

# A field within a record/variant, with an optional `where` constraint.
type TypeField {
    # Field name.
    name: String
    # Field type as written (`int`, `string`, `Point`, …).
    ty: String
    # An optional `where` validation expression over the field.
    constraint: Option<Box<Expr>>
    # The closed effect row written on a function-typed field
    # (`edit: fn(string) -> A ![]`), or `None` when the row is left to
    # inference. A construction must satisfy it and a call through the field
    # trusts it. Implements [EFFECTS-FIELD-ROWS].
    effects: Option<List<EffectRef>>
}

# Declaration-site variance of a type parameter. Implements
# [TYPE-VARIANCE-DECL].
#: derive Copy Eq Default
union Variance {
    # No annotation — the parameter must match exactly.
    #: default
    Invariant
    # `out T` — the parameter may appear only in output (covariant) positions.
    Covariant
    # `in T` — the parameter may appear only in input (contravariant) positions.
    Contravariant
}

# One declared type parameter (`T`, `out T`, `in T`).
type TypeParam {
    # The parameter name.
    name: String
    # Declared variance (`Invariant` when unannotated).
    variance: Variance
}

# A reference to an effect in a function's effect row, optionally applied to
# type arguments (`!Logger`, `!State<int>`). Implements [EFFECTS-GENERIC-ROWS].
type EffectRef {
    # The effect's name.
    name: String
    # The type arguments the row instantiates the effect at (empty for a
    # bare reference to a non-generic effect, or to let inference choose).
    type_args: List<TypeExpr>
    # Source position, when the parser recorded one.
    position: Option<Position>
}

# Whether a doc comment documents the declaration that follows it (`Outer`)
# or the enclosing module/file (`Inner` — Default `//!`). Implements
# [DOC-ATTACH].
#: derive Copy Eq
union DocScope {
    # Documents the following declaration (`///`, `(** *)`).
    Outer
    # Documents the enclosing module/file (`//!`).
    Inner
}

# One executable example extracted from a doc comment's ```osprey``` fence.
# Implements [DOC-DOCTEST-HARNESS].
#: derive Eq
type DocExample {
    # The Osprey snippet.
    code: String
    # The flavor that its fence's label names, or none for the enclosing file's
    # [DOC-EXAMPLE-FLAVORS].
    flavor: Option<String>
    # Whether the next example shows this one in another flavor, so that both
    # print that one's output.
    twin: Bool
    # Expected stdout for the golden harness, when an `output` fence follows.
    expected_output: Option<String>
    # Compile-only (no run) for type-level examples (no `output` fence).
    run: Bool
    # On WebAssembly, require a capability refusal for this native example.
    native_only: Bool
}

# A structured documentation comment. Implements [DOC-MODEL]. Recognised
# sections lower into the typed fields; everything else stays in `body`.
# `[Symbol]` links in `summary`/`body` are left unresolved here — the LSP
# resolves them against the symbol table at hover/definition time
# ([DOC-LINK]).
#: derive Eq
type DocComment {
    # First paragraph — the one-line summary.
    summary: String
    # Full Markdown body EXCLUDING the recognised sections. Empty when the
    # doc is summary-only.
    body: String
    # `# Parameters` / `@param` — name → description, in author order.
    params: List<Pair<String, String>>
    # `# Returns` / `@return`.
    returns: Option<String>
    # `# Raises` / `# Errors` / `@raise` — effect or error name → description.
    raises: List<Pair<String, String>>
    # `# Examples` — extracted ```osprey``` fences with optional output.
    examples: List<DocExample>
    # What the `# Examples` section holds that checks nothing: an `output`
    # fence with no example before it. The doctest harness fails on each one,
    # because an expectation that is never compared must not read as a pass.
    example_problems: List<String>
    # `# See also` / `@see` — `[Symbol]` references and external links.
    see_also: List<String>
    # `# Since` / `@since` — version introduced.
    since: Option<String>
    # `# Deprecated` / `@deprecated` — present ⇒ deprecated; the reason.
    deprecated: Option<String>
    # `//!` module authorship, optional.
    author: Option<String>
    # Outer (declaration) vs inner (module) scope.
    #: crate
    scope: DocScope
}

# Whether an operation's arm supplies the operation's RESULT or receives the
# performer's continuation. Declared on the operation, never inferred from an
# arm's body: the mode is part of the operation's interface, so substituting
# one handler for another cannot change it, and unreachable code cannot
# silently reclassify an arm. Implements [EFFECTS-HANDLER-ARMS].
#: derive Copy Default Eq
union OperationMode {
    # Undecorated. The arm returns the operation's result `R`; the performer
    # continues exactly once from where it stood.
    #: default
    Value
    # Declared `control`. The arm receives the suspended remainder and returns
    # the handler's answer `B`; `resume` is legal only here.
    Control
}

# How many times a handler may answer one request. Implements [MULTI-AXIS].
#: derive Copy Default Eq
union Multiplicity {
    # Never resumes — the arm's value answers the whole `handle` region and
    # the `perform` never returns. Implements [MULTI-HANDLE-ABORT].
    Abort
    # Resumes at most once. The default. Affine, not linear:
    # dropping a continuation is always the safe direction.
    # Implements [MULTI-HANDLE-ONCE].
    #: default
    Once
    # Resumes any number of times — backtracking, search, nondeterminism.
    # Implements [MULTI-HANDLE-MANY].
    Many
}

# When an effect's operations are answered. Implements [STAGE-AXIS].
#: derive Copy Default Eq
union Stage {
    # Default runtime interpretation. Unmarked value effects also permit an
    # explicitly selected static interpretation.
    #: default
    Dynamic
    # Answered by rewriting after source type validation. Implements [STAGE-DECL].
    Static
    # A `kernel` region: discharged exactly as [`Stage::Static`] is, and
    # additionally obliged to leave a body whose residual DYNAMIC row is
    # empty — the offload boundary cannot reach a runtime handler.
    # Implements [STAGE-GPU-KERNEL], [STAGE-GPU-LEGAL].
    Kernel
}

# An operation declared inside an `effect` block.
type EffectOperation {
    # Operation name.
    name: String
    # Whether the operation was declared `control`. This — not a search of an
    # arm's body for `resume` — decides whether an arm supplies the
    # operation's result or the handler's answer. Implements
    # [EFFECTS-HANDLER-ARMS].
    mode: OperationMode
    # The multiplicity keyword as WRITTEN, absent when the operation is
    # undecorated. Kept as an option rather than defaulted at lowering because
    # [MULTI-AXIS-STATIC] rejects a multiplicity *written* on a static
    # operation, and `once` — the default — is a legal thing to write.
    # Read the effective value through [`EffectOperation::multiplicity`].
    # Implements [MULTI-DECL].
    declared_multiplicity: Option<Multiplicity>
    # Whether performing this operation twice with the same arguments in the
    # same handler context is acceptable to the program. Declared, never
    # inferred: it is a statement about the world outside the program.
    # Implements [MULTI-REPLAY].
    replayable: Bool
    # The operation's written function type (`fn(T) -> R`).
    ty: String
    # Parsed parameters of the operation.
    parameters: List<Parameter>
    # The operation's return type as written.
    return_type: String
    # Structured documentation comment, when written ([DOC-MODEL]). An
    # operation documents ITSELF; the owning effect's doc describes the
    # capability as a whole and is only a fallback. Implements
    # [DOC-EFFECT-OP].
    doc: Option<DocComment>
    # Source position of the operation name. Implements
    # [LSP-HOVER-EFFECT-OPERATIONS].
    position: Option<Position>
}

# Whether a signature type is abstract or exposes a manifest representation.
union SignatureType {
    # No representation is visible to clients.
    Abstract
    # The public representation is the given type expression.
    Manifest { _0: TypeExpr }
}

# One typed item in an explicit module signature.
union SignatureItem {
    # An immutable exported value (`let empty: Store`).
    Value {
        # Exported value name.
        name: String
        # Declared value type.
        ty: TypeExpr
        # Source position of the item.
        position: Option<Position>
    }
    # An exported function contract.
    Function {
        # Exported function name.
        name: String
        # Declared generic binders.
        type_params: List<TypeParam>
        # Parameter types in call order (parameter names are not contractual).
        parameters: List<TypeExpr>
        # Declared result type.
        return_type: TypeExpr
        # Declared effect row.
        effects: List<EffectRef>
        # Optional open remainder of the effect row (`![Log | e]`).
        effect_tail: Option<String>
        # Whether a row was written, including the closed empty row `![]`.
        effect_row_present: Bool
        # Source position of the item.
        position: Option<Position>
    }
    # An abstract or manifest exported type contract.
    Type {
        # Exported type name.
        name: String
        # Declared generic binders.
        type_params: List<TypeParam>
        # Abstract or manifest representation.
        definition: SignatureType
        # Whether the representation stays opaque outside the module even
        # when the implementation supplies a manifest type.
        opaque: Bool
        # Source position of the item.
        position: Option<Position>
    }
    # An exported algebraic-effect contract.
    Effect {
        # Exported effect name.
        name: String
        # Declared generic binders.
        type_params: List<TypeParam>
        # Operation contracts.
        operations: List<EffectOperation>
        # Source position of the item.
        position: Option<Position>
    }
    # A nested module constrained by another signature.
    Module {
        # Nested module path.
        path: SymbolPath
        # Required signature and optional-extra policy.
        signature: SignatureAscription
        # Source position of the item.
        position: Option<Position>
    }
}

# A pattern in a match/select arm.
union Pattern {
    # `_` — matches anything, binds nothing.
    Wildcard
    # A literal pattern (int/float/string/bool).
    Literal { _0: Box<Expr> }
    # `Ctor` / `Ctor { a, b }` / `Ctor(p, ...)` constructor & destructuring forms.
    Constructor {
        # Constructor name.
        name: String
        # Bound field names (`{ a, b }` form).
        fields: List<String>
        # Positional sub-patterns (`Ctor(p, ...)`), or binders aligned with
        # `fields` for explicitly named aliases (`Ctor(field=binder)`).
        sub_patterns: List<Pattern>
    }
    # `value: Int` type-annotated binding.
    TypeAnnotated {
        # Bound name.
        name: String
        # The annotated type.
        ty: TypeExpr
    }
    # `{ name, age }` / `{ name, .. }` structural row pattern. A tuple pattern
    # `(a, b)` is the positional spelling: field names are the decimal slots
    # `"0"`, `"1"`, … ([`crate::positional_field_name`]) with the written binders.
    # Implements [PATTERN-STRUCTURAL], [PATTERN-TUPLE].
    Structural {
        # `(field name, slot pattern)` pairs in written order. A bare field
        # binds under its own name (a [`Pattern::Binding`]); `_` matches the
        # field without binding it; any other pattern tests the field's value
        # as its own `match` would ([PATTERN-NESTED]).
        fields: List<Pair<String, Pattern>>
        # Whether a trailing `..` opens the row to any value carrying at
        # least the named fields; a closed pattern selects the exact row.
        open: Bool
    }
    # `[]` / `[a, b]` / `[head, ...tail]` list destructuring. `elements` are the
    # fixed-prefix position patterns; `rest` is the optional tail binder name
    # (`...rest`), `None` for a fixed-length match. Implements
    # [TYPE-LIST-PATTERNS].
    List {
        # Patterns for the fixed-prefix element positions.
        elements: List<Pattern>
        # Tail rest-binder name, or `None` for a fixed-length pattern.
        rest: Option<String>
    }
    # A bare identifier capture.
    Binding { _0: String }
    # `A | B | C`: two or more alternatives tried left to right, the first
    # that matches supplying the bindings; every flavor lowers to this one
    # node and no frontend copies an arm. Implements [PATTERN-OR-SYNTAX],
    # [PATTERN-OR-ORDER].
    Or { _0: List<Pattern> }
}

# A named argument `name: value` in a call.
type NamedArgument {
    # Argument name.
    name: String
    # Argument value expression.
    value: Expr
}

# A part of an interpolated string — literal text or an embedded expression.
union InterpolatedPart {
    # Literal text between interpolations.
    Text { _0: String }
    # An embedded `${expr}`.
    Expr { _0: Expr }
}

# A match arm `pattern => body`.
type MatchArm {
    # The arm's pattern.
    pattern: Pattern
    # The arm body evaluated when the pattern matches.
    body: Expr
}

# What one `select` arm waits for.
union SelectOperation {
    # Receive from this channel.
    Recv { _0: Box<Expr> }
    # Send on a channel.
    Send {
        # The channel.
        channel: Box<Expr>
        # The value to send.
        value: Box<Expr>
    }
    # Give up after this many milliseconds.
    Timeout { _0: Box<Expr> }
    # Run at once when no other arm is ready.
    Default
}

# A field assignment `name: value` in an object/type constructor.
type FieldAssignment {
    # Field name.
    name: String
    # Assigned value expression.
    value: Expr
}

# A map entry `key: value` in a map literal.
type MapEntry {
    # Entry key expression.
    key: Expr
    # Entry value expression.
    value: Expr
}

# An expression. Boxing breaks the recursive cycle; positions are attached
# where the parser records them.
union Expr {
    # Integer literal.
    Integer { _0: Int }
    # Float literal.
    Float { _0: Float }
    # String literal.
    Str { _0: String }
    # Boolean literal.
    Bool { _0: Bool }
    # Interpolated string literal (`"a ${x} b"`).
    InterpolatedStr { _0: List<InterpolatedPart> }
    # A bare identifier reference.
    Identifier { _0: String }
    # A namespace/module-qualified reference (`billing::Tax::addTax`).
    Path { _0: SymbolPath }
    # `[a, b, c]` list literal, with the source position inference keys its
    # resolved `List<T>` on ([`crate::Position`]). An EMPTY literal has no
    # element to read a representation from, so the backend can only recover
    # `T` — and with it the element-typed owner tag every later read depends
    # on — from what inference published at this position.
    List { _0: List<Expr>, _1: Option<Position> }
    # `{ k: v, ... }` map literal.
    Map { _0: List<MapEntry> }
    # `{ field: value, ... }` anonymous object literal.
    Object { _0: List<FieldAssignment> }
    # A binary operation.
    Binary {
        # Operator spelling (`+`, `==`, `&&`, …).
        op: String
        # Left operand.
        left: Box<Expr>
        # Right operand.
        right: Box<Expr>
        # Source location of the operator token.
        position: Option<Position>
    }
    # A unary operation.
    Unary {
        # Operator spelling (`-`, `!`).
        op: String
        # The operand.
        operand: Box<Expr>
    }
    # `f(args)` — positional or named (UFCS dispatch resolved later).
    Call {
        # The callee expression.
        function_: Box<Expr>
        # Positional arguments.
        arguments: List<Expr>
        # Named arguments.
        named_arguments: List<NamedArgument>
    }
    # Explicit declaration-binder arguments on a call's callee.
    # Both flavors use this node for [TYPE-GENERICS-APPLY]. Keeping the
    # application on the callee preserves ordinary and curried call nodes.
    TypeApply {
        # The named function being instantiated.
        function_: Box<Expr>
        # Written type arguments, in declaration order.
        type_args: List<TypeExpr>
        # Source position of the callee, for application diagnostics.
        position: Option<Position>
    }
    # `obj.field` field access.
    FieldAccess {
        # The record/handle expression.
        target: Box<Expr>
        # Accessed field name.
        field: String
    }
    # `obj.method(args)` method call.
    MethodCall {
        # The receiver expression.
        target: Box<Expr>
        # Method name.
        method: String
        # Positional arguments.
        arguments: List<Expr>
        # Named arguments.
        named_arguments: List<NamedArgument>
    }
    # `a[i]` index access (returns `Result`).
    Index {
        # The indexed list/map expression.
        target: Box<Expr>
        # The index/key expression.
        index: Box<Expr>
    }
    # A lambda `fn(params) => body`.
    Lambda {
        # Lambda parameters.
        parameters: List<Parameter>
        # Declared return type, if annotated.
        return_type: Option<TypeExpr>
        # Lambda body.
        body: Box<Expr>
        # Source position — the key under which inference publishes this
        # lambda's resolved function type for the code generator.
        position: Option<Position>
    }
    # A `match` expression.
    Match {
        # The scrutinee expression.
        value: Box<Expr>
        # The match arms.
        arms: List<MatchArm>
    }
    # A `{ ... }` block expression.
    Block {
        # Block statements.
        statements: List<Stmt>
        # The trailing value-expression, if any.
        value: Option<Box<Expr>>
        # Source position of the trailing expression, retained for debugging.
        position: Option<Position>
    }
    # `Type<T> { field: value }` type constructor.
    TypeConstructor {
        # Type name.
        name: String
        # Generic type arguments.
        type_args: List<TypeExpr>
        # Field assignments.
        fields: List<FieldAssignment>
    }
    # `record { field: newValue }` non-destructive update.
    Update {
        # The base record variable.
        record: String
        # Overridden field assignments.
        fields: List<FieldAssignment>
    }
    # `spawn expr` — start a fiber.
    Spawn {
        # Expression evaluated by the worker fiber.
        body: Box<Expr>
        # Relative budget in milliseconds evaluated by the caller.
        deadline: Option<Box<Expr>>
    }
    # `yield`/`yield expr` from a fiber.
    Yield { _0: Option<Box<Expr>> }
    # `await expr` — await a fiber result.
    Await { _0: Box<Expr> }
    # `channel <- value` send.
    Send {
        # Target channel expression.
        channel: Box<Expr>
        # Value to send.
        value: Box<Expr>
    }
    # `<-channel` receive.
    Recv { _0: Box<Expr> }
    # A `select` over channel operations. Each operation's operands evaluate
    # once on entry, in source order; `arms[i]` runs when `operations[i]` is
    # chosen, its pattern binding a received value. [CONCURRENCY-SELECT]
    Select {
        # What each arm waits for, parallel to `arms`.
        operations: List<SelectOperation>
        # The select arms.
        arms: List<MatchArm>
    }
    # `perform Effect.operation(args)`.
    Perform {
        # Effect name.
        effect: String
        # Operation name.
        operation: String
        # Positional arguments.
        arguments: List<Expr>
        # Named arguments.
        named_arguments: List<NamedArgument>
        # Source position — the key under which inference publishes this
        # site's instantiated operation signature. Implements
        # [EFFECTS-GENERIC-INSTANTIATION].
        position: Option<Position>
    }
    # `handle Effect op params => body ... in body`.
    Handler {
        # [`Stage::Static`] for a `handle static` region — the arms are a
        # rewrite rule, not a runtime handler. Implements
        # [STAGE-HANDLE-STATIC].
        stage: Stage
        # Handled effect name.
        effect: String
        # Per-operation handler arms.
        arms: List<HandlerArm>
        # Optional normal-completion transformation, represented as a unary
        # lambda. It executes outside this activation. [EFFECTS-HANDLER-ARMS]
        return_clause: Option<Box<Expr>>
        # Optional `finally => cleanup` clause: a `Unit` expression that runs
        # exactly once when the activation ends, after the return clause and
        # outside this activation. [EFFECTS-FINALIZATION]
        finally: Option<Box<Expr>>
        # The handled body expression.
        body: Box<Expr>
        # Source position — the key under which inference publishes this
        # handler's instantiated operation signatures. Implements
        # [EFFECTS-GENERIC-INSTANTIATION].
        position: Option<Position>
    }
    # `mask E { body }` — evaluate `body` with the activation currently
    # answering `E` (an effect, or a capability bound by `instance`) hidden,
    # so its requests reach the next one out. Implements [EFFECTS-MASK].
    Mask {
        # The masked effect or capability name.
        effect: String
        # The masked body.
        body: Box<Expr>
        # Source position — the key under which inference publishes the
        # masked effect's instantiation.
        position: Option<Position>
    }
    # `instance E` — a fresh capability identity for effect `E`, with no
    # implementation installed. Implements [EFFECTS-INSTANCE].
    Instance {
        # The effect the capability performs.
        effect: String
        # Source position — the key under which inference publishes the
        # capability's instantiation.
        position: Option<Position>
    }
    # `resume(value)` — resume the performer's delimited continuation with
    # `value` (or `Unit` when absent). Legal only inside a handler arm body.
    # Implements [EFFECTS-RESUME].
    Resume { _0: Option<Box<Expr>> }
}

# One arm of a `handle ... in` expression (`ast` handler arm).
type HandlerArm {
    # The handled operation name.
    operation: String
    # The operation parameter names bound in the body.
    params: List<String>
    # The arm body.
    body: Expr
    # Source position of the operation name. Implements
    # [LSP-IMPLEMENTATIONS-EFFECT-HANDLERS].
    position: Option<Position>
}

# A declaration inside a closed module, with its public-surface metadata.
type ModuleItem {
    # Private by default; `export` makes the item public.
    visibility: Visibility
    # Representation-hiding marker for exported type declarations.
    opaque: Bool
    # The underlying declaration.
    declaration: Box<Stmt>
}

# A statement: every top-level declaration and binding form, plus bare
# expressions.
union Stmt {
    # An import edge to a logical namespace/module surface.
    Import { _0: ImportDecl }
    # A block-scoped or file-scoped logical namespace contribution.
    Namespace {
        # Opaque logical namespace label.
        name: NamespaceName
        # Statements contributed to the namespace. For a file-scoped
        # declaration this contains the declarations following the semicolon.
        body: List<Stmt>
        # `true` for `namespace name;`, `false` for a brace block.
        file_scoped: Bool
        # The `///` documenting the namespace from outside ([DOC-MODEL]).
        doc: Option<DocComment>
        # The `//!` documenting the namespace from inside its own body. A
        # namespace can carry both at once — they describe the same scope
        # from opposite sides ([DOC-SIGIL-INNER]).
        inner_doc: Option<DocComment>
        # Source position of the `namespace` keyword.
        position: Option<Position>
    }
    # `let`/`mut` binding.
    Let {
        # Bound name.
        name: String
        # Whether declared `mut`.
        mutable: Bool
        # Declared type, if annotated.
        ty: Option<TypeExpr>
        # The bound value expression.
        value: Expr
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
    # Reassignment of a `mut` binding.
    Assignment {
        # Target name.
        name: String
        # The new value expression.
        value: Expr
        # Source position, if recorded.
        position: Option<Position>
    }
    # A function definition.
    Function {
        # Function name.
        name: String
        # Declared type parameters (`fn map<T, U>`). Implements
        # [TYPE-GENERICS-FN].
        type_params: List<TypeParam>
        # Declared parameters.
        parameters: List<Parameter>
        # Declared return type, if annotated.
        return_type: Option<TypeExpr>
        # Declared effect row (`!Effect` / `![State<int>, Log]` annotations).
        effects: List<EffectRef>
        # Optional open remainder of the effect row (`![Log | e]`).
        effect_tail: Option<String>
        # Whether a row was written, including the closed empty row `![]`.
        effect_row_present: Bool
        # Function body expression.
        body: Expr
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
    # An `extern fn` declaration (FFI).
    Extern {
        # External symbol name.
        name: String
        # Declared parameters (all typed).
        parameters: List<ExternParameter>
        # Declared return type, if any.
        return_type: Option<TypeExpr>
        # Explicit closed empty row declaring foreign termination [ERR-MODEL-GAPS-EXTERN].
        terminates: Bool
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
    # A record/union `type` declaration.
    Type {
        # Type name.
        name: String
        # Generic type parameters, with declared variance.
        type_params: List<TypeParam>
        # Variants (one for a record, many for a union).
        variants: List<TypeVariant>
        # Manifest alias representation (`type UserId = int`), when this is a
        # type alias rather than a record/union declaration.
        alias_: Option<TypeExpr>
        # An optional validation function name (`where`-constrained type).
        validation_func: Option<String>
        # Whether the representation is hidden outside the declaring module
        # ([MODULES-OPAQUE-TYPES]). Project assembly sets it on the flattened
        # declaration from the item's `export opaque` marker or an ascribed
        # signature's abstract type; a parser leaves it false because the
        # marker lives on the [`ModuleItem`].
        opaque: Bool
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
    # An `effect` declaration listing its operations.
    Effect {
        # When the effect's operations are answered: [`Stage::Static`] rewrites
        # them away before type checking, [`Stage::Dynamic`] (the default, and
        # every effect written without `static`) dispatches them at runtime.
        # Implements [STAGE-DECL].
        stage: Stage
        # Effect name.
        name: String
        # Declared type parameters (`effect State<T>`). Implements
        # [EFFECTS-GENERIC-DECL].
        type_params: List<TypeParam>
        # Declared operations.
        operations: List<EffectOperation>
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
    # A closed `module` / `state module` implementation boundary.
    Module {
        # Possibly nested module path.
        path: SymbolPath
        # Plain module or durable-state owner.
        kind: ModuleKind
        # Explicit signature ascription, when present.
        signature: Option<SignatureAscription>
        # Declarations and their module-local visibility metadata.
        body: List<ModuleItem>
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # The `//!` documenting the module from inside its own body, which
        # coexists with the outer `doc` above ([DOC-SIGIL-INNER]).
        inner_doc: Option<DocComment>
        # Source position of the `module` keyword (or leading `state`).
        position: Option<Position>
    }
    # An explicit interface contract for modules.
    Signature {
        # Signature name.
        name: String
        # Typed public-surface items.
        items: List<SignatureItem>
        # Structured documentation comment, when written ([DOC-MODEL]).
        doc: Option<DocComment>
        # Source position of the `signature` keyword.
        position: Option<Position>
    }
    # A bare expression statement.
    Expr {
        # The expression being evaluated for side effects.
        value: Expr
        # Structured documentation comment, when written ([DOC-MODEL]). A
        # `test("name", …)` case is an expression statement, so this is the
        # field that carries a test's documentation ([TESTING-DOC]).
        doc: Option<DocComment>
        # Source position, if recorded.
        position: Option<Position>
    }
}
