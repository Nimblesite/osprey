//! ML-flavor tokens. The lexer ([`super::lexer`]) emits a flat stream of these,
//! including the layout markers [`TokKind::Indent`], [`TokKind::Dedent`], and
//! [`TokKind::Newline`] derived from the offside rule ([FLAVOR-ML-LAYOUT]).

use osprey_ast::Position;

/// A lexed token with its source position.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token {
    /// What kind of token this is, with any payload.
    pub kind: TokKind,
    /// 1-based line / 0-based column where the token starts.
    pub pos: Position,
    /// Exact source bytes; synthetic layout tokens have an empty range.
    pub range: std::ops::Range<usize>,
    /// Whether this token immediately follows the previous content token with
    /// no intervening whitespace/comment. Disambiguates `xs[0]` (a *glued*
    /// postfix index) from `f [0]` (whitespace application to a list literal) —
    /// the only place ML whitespace-application overlaps bracket syntax
    /// ([FLAVOR-ML-INDEX]).
    pub glued: bool,
}

/// The kind (and payload) of an ML token.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TokKind {
    /// Integer literal.
    Int(i64),
    /// The decimal magnitude of `i64::MIN` ([`crate::I64_MIN_MAGNITUDE`]),
    /// which is one larger than `i64::MAX` and therefore a literal only as the
    /// operand of a unary minus. The parser folds `-` + this into
    /// `Int(i64::MIN)` and rejects it anywhere else ([ARITH-NEG-LITERAL]).
    IntMinMagnitude,
    /// Float literal.
    Float(f64),
    /// String literal body (raw, including `${...}` spans, escapes unresolved).
    Str(String),
    /// Identifier or keyword-as-name (lowercase var / uppercase constructor).
    Ident(String),
    /// A `(** … *)` documentation comment's raw inner text (sigil stripped).
    /// Attaches to the declaration that follows ([DOC-SIGIL-ML]).
    Doc(String),
    /// A `//!` documentation comment's raw text (sigil stripped), documenting
    /// the scope that ENCLOSES it rather than the declaration that follows.
    /// The inner sigil is spelled the same in both flavors ([DOC-SIGIL-INNER]).
    InnerDoc(String),
    /// `mut`.
    KwMut,
    /// `true`.
    KwTrue,
    /// `false`.
    KwFalse,
    /// `match`.
    KwMatch,
    /// `if` — opens a conditional expression ([FLAVOR-ML-IF]).
    KwIf,
    /// `else` — the result when no condition holds ([FLAVOR-ML-IF]).
    KwElse,
    /// `type` — introduces a union/enum/record type declaration ([FLAVOR-ML-TYPE]).
    KwType,
    /// `extern` — introduces an external (FFI) function declaration ([FLAVOR-ML-EXTERN]).
    KwExtern,
    /// `spawn` — starts a fiber, evaluating its block/expr concurrently ([FLAVOR-ML-SPAWN]).
    KwSpawn,
    /// `spawnDaemon` — starts an untimed worker `main`'s `DaemonToken` authorises ([ERR-MODEL-GAPS-DAEMON]).
    KwSpawnDaemon,
    KwTry,
    /// `effect` — introduces an algebraic effect declaration ([FLAVOR-ML-EFFECT]).
    KwEffect,
    /// `perform` — performs an effect operation ([FLAVOR-ML-EFFECT]).
    KwPerform,
    /// `handle` — installs an effect handler ([FLAVOR-ML-EFFECT]).
    KwHandle,
    /// `handler` — the handler itself, as a value ([EFFECTS-HANDLER-VALUE]).
    KwHandler,
    /// `use` — passes the rest of its block to a call as a callback ([BLOCK-USE]).
    KwUse,
    /// `resume` — resumes a suspended continuation from a handler arm ([FLAVOR-ML-EFFECT]).
    KwResume,
    /// `mask` — skips one enclosing activation of an effect ([EFFECTS-MASK]).
    KwMask,
    /// `in` — kernel body separator and contravariant type-parameter marker.
    KwIn,
    /// `await` — block on a spawned fiber's result ([FLAVOR-ML-CONCURRENCY]).
    KwAwait,
    /// `yield` — yield (optionally a value) from the current fiber ([FLAVOR-ML-CONCURRENCY]).
    KwYield,
    /// `send` — send a value on a channel ([FLAVOR-ML-CONCURRENCY]).
    KwSend,
    /// `recv` — receive a value from a channel ([FLAVOR-ML-CONCURRENCY]).
    KwRecv,
    /// `select` — choose among ready channel arms ([FLAVOR-ML-CONCURRENCY]).
    KwSelect,
    /// `import` — introduces a logical namespace/module dependency
    /// ([MODULES-IMPORT]).
    KwImport,
    /// `namespace` — introduces a file- or block-scoped namespace contribution
    /// ([MODULES-NAMESPACE]).
    KwNamespace,
    /// `module` — introduces a plain layout module ([MODULES-MODULE]).
    KwModule,
    /// `signature` — introduces a named module interface ([MODULES-SIGNATURE]).
    KwSignature,
    /// `export` — marks one declaration group as public ([MODULES-EXPORTS]).
    KwExport,
    /// `opaque` — hides an exported type representation ([MODULES-OPAQUE-TYPES]).
    KwOpaque,
    /// `state` — introduces a state-owning module; ML deliberately omits the
    /// redundant second `module` keyword ([MODULES-STATE-MODULE]).
    KwState,
    /// `as` — introduces an import alias ([MODULES-IMPORT]).
    KwAs,
    /// A reserved keyword (`do`). Carries its spelling for diagnostics.
    Reserved(String),
    /// `=`.
    Eq,
    /// `:=`.
    ColonEq,
    /// `:`.
    Colon,
    /// `::` — namespace/module/symbol qualification; `.` remains value access
    /// ([MODULES-IMPORT], [MODULES-ABI]).
    ColonColon,
    /// `->`.
    Arrow,
    /// `=>`.
    FatArrow,
    /// `\` (lambda head).
    Backslash,
    /// `(`.
    LParen,
    /// `)`.
    RParen,
    /// `[`.
    LBracket,
    /// `]`.
    RBracket,
    /// `{` — opens a structural row pattern (`{ heading, .. }`)
    /// ([PATTERN-STRUCTURAL]); braces are not an ML expression form.
    LBrace,
    /// `}`.
    RBrace,
    /// `,`.
    Comma,
    /// `|` — the union-variant separator of an inline `type` declaration
    /// ([FLAVOR-ML-UNION-INLINE]). Never an infix expression operator, and
    /// meaningless in pattern position: ML has no or-patterns.
    Pipe,
    /// `.`.
    Dot,
    /// A binary/unary operator spelled exactly as it lowers (`+`, `==`, `&&`, …).
    Op(String),
    /// Significant end-of-line within a layout region.
    Newline,
    /// Start of a more-indented region.
    Indent,
    /// Return to a less-indented region.
    Dedent,
    /// End of input.
    Eof,
}

/// Every keyword spelling paired with the kind it lexes to. This is the ONE
/// list: [`keyword_or_ident`] reads it forwards and [`keyword_spelling`] reads
/// it backwards, so a keyword cannot be added to one direction only.
const KEYWORDS: &[(&str, TokKind)] = &[
    ("mut", TokKind::KwMut),
    ("true", TokKind::KwTrue),
    ("false", TokKind::KwFalse),
    ("match", TokKind::KwMatch),
    ("if", TokKind::KwIf),
    ("else", TokKind::KwElse),
    ("type", TokKind::KwType),
    ("extern", TokKind::KwExtern),
    ("spawn", TokKind::KwSpawn),
    ("spawnDaemon", TokKind::KwSpawnDaemon),
    ("try", TokKind::KwTry),
    ("effect", TokKind::KwEffect),
    ("perform", TokKind::KwPerform),
    ("handle", TokKind::KwHandle),
    ("handler", TokKind::KwHandler),
    ("use", TokKind::KwUse),
    ("resume", TokKind::KwResume),
    ("mask", TokKind::KwMask),
    ("in", TokKind::KwIn),
    ("await", TokKind::KwAwait),
    ("yield", TokKind::KwYield),
    ("send", TokKind::KwSend),
    ("recv", TokKind::KwRecv),
    ("select", TokKind::KwSelect),
    ("import", TokKind::KwImport),
    ("namespace", TokKind::KwNamespace),
    ("module", TokKind::KwModule),
    ("signature", TokKind::KwSignature),
    ("export", TokKind::KwExport),
    ("opaque", TokKind::KwOpaque),
    ("state", TokKind::KwState),
    ("as", TokKind::KwAs),
];

/// Spellings held back for a future syntax. They lex to [`TokKind::Reserved`],
/// which already carries its own text, so they stay out of [`KEYWORDS`].
/// `let` is reserved so a Default-flavor habit (`let x = 3`) is refused by
/// name instead of declaring a function called `let` with a parameter `x`.
const RESERVED: &[&str] = &["do", LET];

/// The Default-flavor binding keyword, which ML-flavor Osprey does not use.
const LET: &str = "let";

/// Why a reserved `word` cannot be written, and what to write instead.
pub(crate) fn reserved(word: &str) -> String {
    if word == LET {
        return "ML-flavor Osprey has no `let`. Remove it and bind the value as `name = value`."
            .to_owned();
    }
    format!("`{word}` is reserved for future ML-flavor syntax. Use another name.")
}

/// Why a keyword cannot name a binding ([FLAVOR-ML-BIND]).
pub(crate) fn keyword_cannot_name(word: &str) -> String {
    reserved_word(word, "name a binding")
}

/// Why a keyword cannot stand where only a name can ([FLAVOR-ML-BIND]).
pub(crate) fn keyword_is_no_name(word: &str) -> String {
    reserved_word(word, "be a name here")
}

/// A keyword `word` written in a place it `cannot` fill.
fn reserved_word(word: &str, cannot: &str) -> String {
    format!("`{word}` is a reserved word, so it cannot {cannot}. Choose another name.")
}

/// What a lambda parameter typed without parentheses reports
/// ([FLAVOR-ML-LAMBDA-TYPED-PARAM]).
pub(crate) fn typed_lambda_param(name: &str, ty: &str) -> String {
    format!("A typed lambda parameter needs parentheses. Write `\\({name} : {ty}) =>`.")
}

/// Map a bare identifier spelling to its keyword/reserved kind, or treat it as
/// an ordinary identifier.
pub(crate) fn keyword_or_ident(text: &str) -> TokKind {
    if RESERVED.contains(&text) {
        return TokKind::Reserved(text.to_owned());
    }
    match KEYWORDS.iter().find(|(spelling, _)| *spelling == text) {
        Some((_, kind)) => kind.clone(),
        None => TokKind::Ident(text.to_owned()),
    }
}

/// The spelling a keyword token was lexed from — the inverse of
/// [`keyword_or_ident`].
///
/// A word reserved for one syntactic position is still an ordinary NAME in a
/// position where only a name can appear. Effect operation names are such a
/// position (`effect Chan { send : T => Unit }`), the same contextual rule
/// [`super::parser::Parser::operation_markers`] already applies to `abort` /
/// `once` / `many`. Implements [FLAVOR-ML-EFFECT-OP-NAME].
pub(crate) fn keyword_spelling(kind: &TokKind) -> Option<&'static str> {
    KEYWORDS
        .iter()
        .find(|(_, candidate)| candidate == kind)
        .map(|(spelling, _)| *spelling)
}

/// How a diagnostic names `kind` to a reader: its source spelling in
/// backticks, or what a layout token stands for.
pub(crate) fn described(kind: &TokKind) -> String {
    let spelled = match kind {
        TokKind::Newline => return "the end of the line".to_owned(),
        TokKind::Indent => return "an indented line".to_owned(),
        TokKind::Dedent => return "the end of an indented block".to_owned(),
        TokKind::Eof => return "the end of the file".to_owned(),
        TokKind::Str(_) => return "a string".to_owned(),
        TokKind::Doc(_) | TokKind::InnerDoc(_) => return "a doc comment".to_owned(),
        TokKind::Int(value) => value.to_string(),
        TokKind::IntMinMagnitude => crate::I64_MIN_MAGNITUDE.to_owned(),
        TokKind::Float(value) => value.to_string(),
        TokKind::Ident(text) | TokKind::Reserved(text) | TokKind::Op(text) => text.clone(),
        other => punctuation(other)
            .or_else(|| keyword_spelling(other))
            .unwrap_or("?")
            .to_owned(),
    };
    format!("`{spelled}`")
}

const fn punctuation(kind: &TokKind) -> Option<&'static str> {
    Some(match kind {
        TokKind::Eq => "=",
        TokKind::ColonEq => ":=",
        TokKind::Colon => ":",
        TokKind::ColonColon => "::",
        TokKind::Arrow => "->",
        TokKind::FatArrow => "=>",
        TokKind::Backslash => "\\",
        TokKind::LParen => "(",
        TokKind::RParen => ")",
        TokKind::LBracket => "[",
        TokKind::RBracket => "]",
        TokKind::LBrace => "{",
        TokKind::RBrace => "}",
        TokKind::Comma => ",",
        TokKind::Pipe => "|",
        TokKind::Dot => ".",
        _ => return None,
    })
}
