//! The Osprey abstract syntax tree.
//!
//! Two enums (`Stmt`, `Expr`) with struct-like variants model every statement and
//! expression form in the language. Keeping the tree to two exhaustively-matched
//! enums means the type checker and codegen get compiler-enforced totality for
//! free: adding a variant breaks every consumer until it handles the new form.

pub mod canonical;
pub mod contextual_records;
mod doc;
mod documented;
pub mod effect_name;
mod expr;
pub mod freevars;
mod generics;
mod handler_value;
pub mod json;
mod kernel;
pub mod loop_records;
pub use kernel::kernel_runtime_effects;
mod lower_static;
mod model;
mod model_json;
pub use model::*;

/// The built-in a `spawnDaemon(token) body` worker opens with: it takes
/// `main`'s `DaemonToken`, so only the token's holder can start a worker
/// allowed to run forever ([ERR-MODEL-GAPS-DAEMON]).
pub const DAEMON_GRANT: &str = "spawnDaemon";
pub mod multiplicity;
pub mod mutate;
mod pattern;
pub mod positional;
mod resume;
#[cfg(test)]
mod resume_tests;
mod signature;
pub mod span;
mod stack;
pub mod stage;
mod stage_rows;
pub mod stmt_meta;
pub mod symbol;
pub mod to_json;
mod visit;
pub use documented::Documented;
pub use handler_value::{handler_function, handler_value, Clauses};
pub use multiplicity::{OperationTable, CONTROL_KEYWORD, REPLAYABLE_KEYWORD};
pub use pattern::{row_binders, tail_binder};
pub use resume::{resumes_on_one_path, statement_value};
pub use stack::with_stack;
pub use stage::STATIC_STAGE_KEYWORD;
pub use visit::{walk_each, walk_program, walk_statement, AstNode, AstVisitor};

/// The one wording for an entry conflict [MODULES-ENTRYPOINT]. Two phases can
/// reach it — the type checker for a plain source, the project assembler for a
/// namespaced one — and a reader must not be able to tell which one spoke, so
/// the text lives here, in the crate both already depend on.
pub const ENTRY_CONFLICT: &str =
    "a top-level executable statement cannot sit beside `main`: `main` is the \
     program entry, so move the statement into it (a file-scope `let` or `mut` \
     is a declaration and stays where it is)";

impl SymbolPath {
    /// Build a path from its ordered segments.
    #[must_use]
    pub fn new(segments: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            segments: segments.into_iter().map(Into::into).collect(),
        }
    }

    /// Build a one-segment path.
    #[must_use]
    pub fn single(segment: impl Into<String>) -> Self {
        Self {
            segments: vec![segment.into()],
        }
    }

    /// Whether this path contains no segments.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The final segment, when present.
    #[must_use]
    pub fn last(&self) -> Option<&str> {
        self.segments.last().map(String::as_str)
    }
}

impl std::fmt::Display for SymbolPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.segments.join("::"))
    }
}

impl NamespaceName {
    /// The semantic label without source quotes.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Identifier(label) | Self::Quoted(label) => label,
        }
    }

    /// Whether the source used the quoted namespace form.
    #[must_use]
    pub const fn is_quoted(&self) -> bool {
        matches!(self, Self::Quoted(_))
    }
}

impl TypeExpr {
    /// A module contract supplies a type without adding a written annotation.
    /// Line zero is reserved for compiler-generated source metadata.
    #[must_use]
    pub fn as_contract_annotation(&self) -> Self {
        let mut ty = self.clone();
        ty.position = Some(Position { line: 0, column: 0 });
        ty
    }

    /// Whether this annotation was supplied by module-signature elaboration.
    #[must_use]
    pub fn is_from_contract(&self) -> bool {
        self.position.is_some_and(|position| position.line == 0)
    }

    /// Whether this names `any` anywhere: it asks for an erased value, which
    /// is stored as a box and never inferable away.
    #[must_use]
    pub fn mentions_any(&self) -> bool {
        let parts = self.generic_params.iter().chain(&self.parameter_types);
        let inner = [&self.array_element, &self.return_type];
        let inner = inner.into_iter().filter_map(|part| part.as_deref());
        self.name == "any" || parts.chain(inner).any(Self::mentions_any)
    }

    /// A bare named type like `Int` or `Ptr`.
    pub fn named(name: impl Into<String>) -> Self {
        TypeExpr {
            name: name.into(),
            generic_params: Vec::new(),
            is_array: false,
            array_element: None,
            is_function: false,
            parameter_types: Vec::new(),
            return_type: None,
            position: None,
        }
    }
}

/// The declared field name of positional payload slot `index`
/// ([TYPE-UNION-POSITIONAL]). A decimal string is not a valid identifier in
/// either flavor, so a positionally-declared payload can never be reached by
/// name — `t.0` does not parse — and a generated slot name can never collide
/// with a user-written field. This is the single definition of the encoding;
/// [`is_positional_field`] is its inverse.
#[must_use]
pub fn positional_field_name(index: usize) -> String {
    index.to_string()
}

/// Whether a declared field name was generated by [`positional_field_name`],
/// i.e. the owning variant declared a positional payload and its binders are
/// resolved by slot rather than by name.
#[must_use]
pub fn is_positional_field(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

pub use symbol::{is_constructor_name, is_record_constructor};

/// The expression a brace head denotes: an uppercase or qualified name
/// constructs a type carrying its fields, a lowercase one updates the record it
/// names ([TYPE-RECORD-UPDATE]). One definition for both flavors, so the
/// checker and the backend never see an update dressed as a constructor.
#[must_use]
pub fn record_expression(
    name: String,
    type_args: Vec<TypeExpr>,
    fields: Vec<FieldAssignment>,
) -> Expr {
    if is_record_constructor(&name, !type_args.is_empty()) {
        return Expr::TypeConstructor {
            name,
            type_args,
            fields,
        };
    }
    Expr::Update {
        record: name,
        fields,
    }
}

/// The canonical [`Pattern::Structural`] a tuple pattern `(a, b)` lowers to:
/// slot *i* is the decimal field [`positional_field_name`], its pattern the
/// written one. One definition for both flavors, so ML
/// `(a, b)` and Default `(a, b)` produce byte-identical AST
/// ([PATTERN-TUPLE], [FLAVOR-ML-TUPLE]).
#[must_use]
pub fn tuple_pattern(slots: Vec<Pattern>) -> Pattern {
    Pattern::Structural {
        fields: slots
            .into_iter()
            .enumerate()
            .map(|(i, slot)| (positional_field_name(i), slot))
            .collect(),
        open: false,
    }
}

/// A compiler-generated binding name that no source can spell: `$` is absent
/// from the Osprey identifier alphabet in both flavors, and is legal in an
/// unquoted LLVM identifier, so the name survives codegen unescaped. `role`
/// separates generators; `index` separates slots within one head.
#[must_use]
pub fn generated_name(role: &str, index: usize) -> String {
    format!("${role}{index}")
}

/// Marks a column as a [`generated_site`], above every column of a source.
const GENERATED_SITE: u32 = 1 << 31;
/// How many of a generated site's bits hold the column it was made from.
const WRITTEN_COLUMN_BITS: u32 = 10;
const WRITTEN_COLUMN: u32 = (1 << WRITTEN_COLUMN_BITS) - 1;
/// The last ordinal a [`generated_site`] can hold.
pub const LAST_GENERATED_ORDINAL: u32 = (GENERATED_SITE - 1) >> WRITTEN_COLUMN_BITS;

/// A site of its own for the `ordinal`th thing a frontend makes from the code
/// at `written`. The checker records types by position, so two bindings must
/// not share one; [`written_position`] leads a message back to the source.
#[must_use]
pub fn generated_site(written: Position, ordinal: u32) -> Position {
    let column = written_position(written).column.min(WRITTEN_COLUMN);
    Position {
        line: written.line,
        column: GENERATED_SITE | (ordinal << WRITTEN_COLUMN_BITS) | column,
    }
}

/// Whether `site` is one a frontend made: a [`generated_site`].
#[must_use]
pub const fn is_generated_site(site: Position) -> bool {
    site.column & GENERATED_SITE != 0
}

/// Where a reader finds `site`: the code a [`generated_site`] was made from,
/// or the position itself.
#[must_use]
pub fn written_position(site: Position) -> Position {
    Position {
        line: site.line,
        column: if is_generated_site(site) {
            site.column & WRITTEN_COLUMN
        } else {
            site.column
        },
    }
}

/// The compiler-declared arithmetic effect, in scope in every program and
/// never redeclarable. Implements [ARITH-EFFECT-OPS].
pub const ARITH_EFFECT: &str = "Arith";
/// The internal operation for each arithmetic fault kind ([ARITH-EFFECT-OPS]).
pub const ARITH_FAULT_OPERATIONS: [&str; 3] = ["overflow", "divideByZero", "remainderByZero"];
/// The generated arm parameter of `try` ([ARITH-CHECKED]).
pub const TRY_FAULT_BINDER: &str = "$arithFault";
/// The generated return-clause parameter of `try` ([ARITH-CHECKED]).
pub const TRY_VALUE_BINDER: &str = "$arithValue";

/// Whether `name` is the compiler-generated binder `base` (or its
/// `lower_static` hygiene-renamed counterpart `<base>$stageN`).
fn is_try_binder(name: &str, base: &str) -> bool {
    name == base
        || name
            .strip_prefix(base)
            .is_some_and(|suffix| suffix.starts_with("$stage"))
}

/// Whether a handler node is the compiler's own desugaring of `try` /
/// `attempt` ([ARITH-CHECKED], [ARITH-EFFECT]). Source syntax cannot spell
/// `$arithFault` or `$arithValue`, so a user-written `handle Arith` never matches.
#[must_use]
pub fn is_sealed_arith_try(
    stage: Stage,
    effect: &str,
    arms: &[HandlerArm],
    return_clause: Option<&Expr>,
) -> bool {
    stage == Stage::Dynamic
        && effect == ARITH_EFFECT
        && arms.len() == ARITH_FAULT_OPERATIONS.len()
        && arms.iter().zip(ARITH_FAULT_OPERATIONS).all(|(arm, op)| {
            arm.operation == op
                && matches!(arm.params.as_slice(), [param] if is_try_binder(param, TRY_FAULT_BINDER))
        })
        && matches!(
            return_clause,
            Some(Expr::Lambda { parameters, .. })
                if matches!(parameters.as_slice(), [param] if is_try_binder(&param.name, TRY_VALUE_BINDER))
        )
}

/// The generated payload binder of the `Success` arm that `result ?: fallback`
/// desugars to ([PATTERN-RESULT-DEFAULT]). It is named here, rather than inside
/// the desugarer that emits it, because the type checker needs to tell that
/// match apart from a hand-written one: an ordinary `Success` arm may auto-wrap
/// a plain scrutinee, whereas `?:` may not — the spec requires a `Result` on its
/// left and forbids reinterpreting a plain value as `Success`.
pub const RESULT_DEFAULT_PAYLOAD: &str = "$__osprey_result_default";

/// The generated name of an ignored `_` parameter in slot `index`
/// ([PARAM-WILDCARD]) — unspellable, so repeated `_`s in one head cannot
/// collide and none of them is referenceable from the body.
#[must_use]
pub fn wildcard_param_name(index: usize) -> String {
    generated_name("wild", index)
}

/// The generated scrutinee name of an equational clause set's column `index`,
/// used when no clause in the set spells that column with a plain identifier
/// ([FLAVOR-ML-CLAUSES]).
#[must_use]
pub fn clause_param_name(index: usize) -> String {
    generated_name("arg", index)
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test assertions: an out-of-bounds index is a test failure, not a production panic"
)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_small_program() {
        let p = Program {
            statements: vec![Stmt::Let {
                name: "x".into(),
                mutable: false,
                ty: None,
                value: Expr::Integer(1),
                doc: None,
                position: None,
            }],
            doc: None,
        };
        assert_eq!(p.statements.len(), 1);
        match &p.statements[0] {
            Stmt::Let { name, value, .. } => {
                assert_eq!(name, "x");
                assert_eq!(*value, Expr::Integer(1));
            }
            _ => panic!("expected let"),
        }
    }

    #[test]
    fn named_type_helper() {
        let t = TypeExpr::named("Ptr");
        assert_eq!(t.name, "Ptr");
        assert!(!t.is_function);
    }

    #[test]
    fn symbol_paths_report_emptiness() {
        assert!(SymbolPath::new(Vec::<String>::new()).is_empty());
        assert!(!SymbolPath::single("Bank").is_empty());
    }

    /// [TYPE-UNION-POSITIONAL]: slot names round-trip through their inverse and
    /// can never be confused with a user-written field name.
    #[test]
    fn positional_slot_names_round_trip() {
        assert_eq!(positional_field_name(0), "0");
        assert_eq!(positional_field_name(12), "12");
        assert!(is_positional_field(&positional_field_name(7)));
        assert!(!is_positional_field(""));
        assert!(!is_positional_field("left"));
        assert!(!is_positional_field("0a"));
    }

    /// [PARAM-WILDCARD], [FLAVOR-ML-CLAUSES]: generated binders are unspellable
    /// in source and separated by role, so two generators never collide.
    #[test]
    fn generated_names_are_unspellable_and_role_separated() {
        assert_eq!(generated_name("tmp", 3), "$tmp3");
        assert_eq!(wildcard_param_name(1), "$wild1");
        assert_eq!(clause_param_name(1), "$arg1");
        assert_ne!(wildcard_param_name(0), clause_param_name(0));
        assert!(!is_positional_field(&clause_param_name(0)));
    }
}
