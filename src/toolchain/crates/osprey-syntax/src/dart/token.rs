//! Lexical tokens for the Dart flavor frontend.
use osprey_ast::Position;

/// A token with its source position and byte offset.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) pos: Position,
    pub(super) start: usize,
}

/// One segment of a Dart interpolated string literal.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum StrPart {
    Text(String),
    Ident(String),
    Expr(String, Position),
}

/// A Dart comment captured during lexing for directives and doc comments.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Comment {
    pub(super) text: String,
    pub(super) is_doc: bool,
    pub(super) pos: Position,
    pub(super) start: usize,
    /// Where the code after the comment starts, past any annotations: the
    /// declaration a doc block ending here documents ([FLAVOR-DART-DOCS]).
    pub(super) documents: usize,
}

/// Token kinds covering the Dart 3 subset needed for Flutter.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum TokenKind {
    // Literals and identifiers
    Ident(String),
    IntLit(i64),
    /// The magnitude of the smallest `int`, a literal only behind a minus sign.
    IntMinMagnitude,
    FloatLit(f64),
    StrLit(String),
    Interpolated(Vec<StrPart>),

    // Keywords
    Import,
    Export,
    Library,
    Class,
    Abstract,
    Final,
    Const,
    Var,
    Void,
    Enum,
    Typedef,
    Extends,
    Implements,
    With,
    Return,
    If,
    Else,
    Switch,
    Case,
    Default,
    Break,
    For,
    While,
    True,
    False,
    Null,
    This,
    Super,
    New,
    Static,
    Required,
    As,
    In,
    Function,
    Factory,
    Get,
    Late,

    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Colon,
    Dot,
    DotDot,
    DotDotDot,
    Question,
    At,
    Arrow, // =>

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    TildeSlash, // ~/
    Percent,
    Eq,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AmpAmp,
    PipePipe,
    Bang,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PlusPlus,
    MinusMinus,
    QuestionQuestion,   // ??
    QuestionDot,        // ?. [FLAVOR-DART-NULLABLE]
    QuestionBracket,    // ?[ directly after an operand [FLAVOR-DART-NULLABLE]
    QuestionQuestionEq, // ??=
    QuestionDotDot,     // ?.. [FLAVOR-DART-NULLABLE]
    /// `%=`, `~/=`, `|=`, `&=`, `^=`, `<<=`, `>>=` or `>>>=`: the binary operator.
    OpEq(&'static str),
    Amp,   // &
    Caret, // ^
    Tilde, // ~
    /// `#name`: a Dart symbol literal.
    Symbol(String),
    Pipe,

    Eof,
}

impl TokenKind {
    /// The source word of a built-in identifier (`library`, `get`, `part`…):
    /// a keyword everywhere a type is expected, an identifier everywhere
    /// else, so it can name a member, parameter or argument.
    pub(super) fn builtin_identifier(&self) -> Option<&'static str> {
        Some(match self {
            TokenKind::Abstract => "abstract",
            TokenKind::Export => "export",
            TokenKind::Factory => "factory",
            TokenKind::Function => "Function",
            TokenKind::Get => "get",
            TokenKind::Implements => "implements",
            TokenKind::Import => "import",
            TokenKind::Late => "late",
            TokenKind::Library => "library",
            TokenKind::Required => "required",
            TokenKind::Static => "static",
            TokenKind::Typedef => "typedef",
            _ => return None,
        })
    }
}

pub(super) fn keyword(word: &str) -> Option<TokenKind> {
    Some(match word {
        "import" => TokenKind::Import,
        "export" => TokenKind::Export,
        "library" => TokenKind::Library,
        "class" => TokenKind::Class,
        "abstract" => TokenKind::Abstract,
        "final" => TokenKind::Final,
        "const" => TokenKind::Const,
        "var" => TokenKind::Var,
        "void" => TokenKind::Void,
        "enum" => TokenKind::Enum,
        "typedef" => TokenKind::Typedef,
        "extends" => TokenKind::Extends,
        "implements" => TokenKind::Implements,
        "with" => TokenKind::With,
        "return" => TokenKind::Return,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "switch" => TokenKind::Switch,
        "case" => TokenKind::Case,
        "default" => TokenKind::Default,
        "break" => TokenKind::Break,
        "for" => TokenKind::For,
        "while" => TokenKind::While,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        "null" => TokenKind::Null,
        "this" => TokenKind::This,
        "super" => TokenKind::Super,
        "new" => TokenKind::New,
        "static" => TokenKind::Static,
        "required" => TokenKind::Required,
        "as" => TokenKind::As,
        "in" => TokenKind::In,
        "Function" => TokenKind::Function,
        "factory" => TokenKind::Factory,
        "get" => TokenKind::Get,
        "late" => TokenKind::Late,
        _ => return None,
    })
}
