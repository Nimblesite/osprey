//! The ML-flavor parser: a hand-written **recursive-descent** parser with a
//! **Pratt / precedence-climbing** expression core, run over the layout-resolved
//! token stream from [`super::lexer`]. It produces the ML **concrete syntax
//! tree** ([`super::cst`]) and nothing else — every canonicalisation (currying,
//! pipe desugaring, record/block normalisation, string interpolation) is the
//! lowerer's job ([`super::lower`]). This keeps a clean parse/lower seam: the
//! parser decides *what was written*, the lowerer decides *what it means*
//! ([FLAVOR-FRONTEND], docs/specs/language/0023-LanguageFlavors.md).
//!
//! ## Design, and the authorities it follows
//!
//! The expression grammar is parsed by binding powers in one driving loop
//! ([`Parser::expr`]) rather than one routine per precedence level. This is
//! Pratt's *top-down operator precedence*; precedence climbing is the same
//! algorithm phrased with explicit minimum-binding-power, so the two names
//! describe one technique. The statement grammar is straight predictive
//! recursive descent. Layout (`Indent`/`Dedent`/`Newline`) is the offside rule,
//! resolved in the lexer and consumed here as ordinary tokens.
//!
//! References (verified 2026-06-30):
//! - V. R. Pratt, "Top Down Operator Precedence", POPL 1973, pp. 41–51.
//!   DOI <https://doi.org/10.1145/512927.512931>. The origin of binding-power
//!   expression parsing used by [`Parser::expr`].
//! - T. Norvell, "Parsing Expressions by Recursive Descent", Memorial Univ.,
//!   1999. <https://www.engr.mun.ca/~theo/Misc/exp_parsing.htm>. Establishes
//!   precedence climbing (origin: M. Richards / K. Clarke) and that it "is a
//!   special case of … Pratt parsing".
//! - A. V. Aho, M. S. Lam, R. Sethi, J. D. Ullman, *Compilers: Principles,
//!   Techniques, and Tools*, 2nd ed., 2006, ISBN 978-0-321-48681-3, ch. 4 §4.4
//!   (recursive-descent / predictive parsing) and §4.1.3–4.1.4 (error recovery:
//!   panic-mode, used by [`Parser::recover`]).
//! - P. J. Landin, "The Next 700 Programming Languages", CACM 9(3), 1966,
//!   pp. 157–166. DOI <https://doi.org/10.1145/365230.365257>. Origin of the
//!   offside rule the layout lexer implements ([FLAVOR-ML-LAYOUT]).
//! - *Haskell 2010 Report*, ch. 10 §10.3 "Layout".
//!   <https://www.haskell.org/onlinereport/haskell2010/haskellch10.html>. A
//!   concrete authoritative spec of layout-driven token insertion.

mod blocks;
mod collections;
mod conditionals;
mod declarations;
mod effect_declarations;
mod effects;
mod expressions;
mod items;
mod parameters;
mod patterns;
mod types;
mod uses;

use super::cst::{
    MlArm, MlBinder, MlClauses, MlEffectOp, MlEffectRef, MlExpr, MlExternParam, MlField,
    MlHandleArm, MlItem, MlModuleKind, MlParam, MlPattern, MlSig, MlSymbolPath, MlType,
    MlTypeField, MlTypeParam, MlVariance, MlVariant,
};
use super::lexer::lex;
use super::token::{keyword_is_no_name, keyword_spelling, TokKind, Token};
use crate::SyntaxError;
use osprey_ast::{
    Multiplicity, OperationMode, Position, Stage, CONTROL_KEYWORD, REPLAYABLE_KEYWORD,
    STATIC_STAGE_KEYWORD,
};

/// The declaration markers read off one effect-operation line, before its name
/// is known to be a name rather than another marker. Implements [MULTI-DECL].
#[derive(Default)]
struct OperationMarkers {
    mode: OperationMode,
    multiplicity: Option<Multiplicity>,
    replayable: bool,
    name: String,
    /// Where the name itself starts, after any markers.
    pos: Position,
}

/// Parse ML-flavor `source` into the ML CST plus any syntax errors. Best-effort:
/// errors never abort the parse ([FLAVOR-LOWER-CONTRACT]).
pub(crate) fn parse(source: &str) -> (Vec<MlItem>, Vec<SyntaxError>) {
    let (items, errors, _) = parse_annotations(source);
    (items, errors)
}

pub(super) fn parse_annotations(
    source: &str,
) -> (Vec<MlItem>, Vec<SyntaxError>, Vec<crate::AnnotationEdit>) {
    let (tokens, mut errors) = lex(source);
    if let Some(error) = delimiter_depth_error(&tokens) {
        errors.push(error);
        return (Vec::new(), errors, Vec::new());
    }
    let mut annotations = Vec::new();
    let items = {
        let mut parser = Parser {
            toks: &tokens,
            i: 0,
            errors: &mut errors,
            annotations: &mut annotations,
            source,
            expression_depth: 0,
            synth_seq: 0,
        };
        parser.program()
    };
    super::modules::validate(&items, &mut errors);
    (items, errors, annotations)
}

/// Reject deep grouping before recursive descent builds a CST.
fn delimiter_depth_error(tokens: &[Token]) -> Option<SyntaxError> {
    let mut depth: usize = 0;
    for token in tokens {
        match token.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace | TokKind::Indent => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace | TokKind::Dedent => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        if depth > crate::MAX_SYNTAX_DEPTH {
            return Some(crate::nesting_error(token.pos));
        }
    }
    None
}

/// The `-` operator lexeme — used as both a binary subtraction operator and the
/// prefix sign of a negative literal (including in patterns, where `-N` folds
/// into a negated integer literal).
const MINUS_OP: &str = "-";

/// The Result-default operator, spelled the same in both flavors
/// ([PATTERN-RESULT-DEFAULT]). Right-associative and binding below everything
/// else, so `1 + 2 ?: 0` groups as `(1 + 2) ?: 0`.
pub(super) const ELVIS_OP: &str = "?:";
const ELVIS_BP: u8 = 1;

/// Binding powers, mirroring the Default grammar's precedence table so equal
/// programs in either flavor produce the same canonical AST (higher binds
/// tighter): default < or < and < compare < add < mul < pipe. Application
/// (whitespace) and prefix unary bind tighter still and are handled
/// structurally.
fn infix_bp(op: &str) -> Option<u8> {
    let bp = match op {
        ELVIS_OP => ELVIS_BP,
        "||" => 2,
        "&&" => 3,
        "==" | "!=" | "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        "|>" => 8,
        _ => return None,
    };
    Some(bp)
}

/// Recursive-descent + Pratt parser over the layout-resolved token slice.
pub(super) struct Parser<'t> {
    toks: &'t [Token],
    i: usize,
    errors: &'t mut Vec<SyntaxError>,
    annotations: &'t mut Vec<crate::AnnotationEdit>,
    source: &'t str,
    expression_depth: usize,
    synth_seq: usize,
}

impl Parser<'_> {
    /// Next monotonic synthetic binder id so lowered ASTs do not depend on
    /// source line or column numbers across formatting.
    pub(super) fn next_synth(&mut self) -> usize {
        let id = self.synth_seq;
        self.synth_seq += 1;
        id
    }
    /// Consume the separator between elements of a comma-separated list,
    /// answering whether another element follows. A trailing comma before
    /// `close` ends the list rather than demanding an element after it, so
    /// `[1, 2,]` reads as two elements.
    fn more_in_list(&mut self, close: &TokKind) -> bool {
        self.eat(&TokKind::Comma) && self.peek() != close
    }

    pub(super) fn peek(&self) -> &TokKind {
        self.toks.get(self.i).map_or(&TokKind::Eof, |t| &t.kind)
    }

    pub(super) fn peek_at(&self, ahead: usize) -> &TokKind {
        self.toks
            .get(self.i + ahead)
            .map_or(&TokKind::Eof, |t| &t.kind)
    }

    pub(super) fn pos(&self) -> Position {
        self.toks.get(self.i).map_or(Position::default(), |t| t.pos)
    }

    /// Consume the current token, discarding it (callers peek first when they
    /// need its payload).
    pub(super) fn advance(&mut self) {
        if self.i < self.toks.len() {
            self.i += 1;
        }
    }

    pub(super) fn eat(&mut self, kind: &TokKind) -> bool {
        if self.peek() == kind {
            self.i += 1;
            true
        } else {
            false
        }
    }

    pub(super) fn error(&mut self, message: impl Into<String>) {
        let position = self.pos();
        self.error_at(position, message);
    }

    pub(super) fn error_at(&mut self, position: Position, message: impl Into<String>) {
        self.errors.push(SyntaxError {
            message: message.into(),
            position,
        });
    }

    /// Panic-mode recovery (Dragon Book §4.1.4): drop tokens up to the next
    /// statement separator so one bad line cannot derail the rest.
    pub(super) fn recover(&mut self) {
        while !matches!(
            self.peek(),
            TokKind::Newline | TokKind::Dedent | TokKind::Eof
        ) {
            self.i += 1;
        }
    }

    /// The source text of tokens `start..end`, as written.
    pub(super) fn source_between(&self, start: usize, end: usize) -> String {
        let from = self.toks.get(start).map(|t| t.range.start);
        let to = end
            .checked_sub(1)
            .and_then(|last| self.toks.get(last))
            .map(|t| t.range.end);
        match (from, to) {
            (Some(from), Some(to)) => self.source.get(from..to).unwrap_or_default().to_owned(),
            _ => String::new(),
        }
    }

    /// A line indented deeper than one that opens no block: name the indent
    /// it should have, the line before it's (#607). A position the lexer
    /// already reported is not reported twice.
    pub(super) fn deeper_line(&mut self) {
        let at = self.pos();
        if self.errors.iter().any(|error| error.position == at) {
            return;
        }
        let line = usize::try_from(at.line).unwrap_or(0);
        let before = self
            .source
            .lines()
            .take(line.saturating_sub(1))
            .filter(|text| !text.trim().is_empty())
            .last()
            .map_or(0, |text| text.len() - text.trim_start().len());
        self.error_at(at, format!("This line is indented deeper than the line before it, which does not open a block. {}{before} spaces).", super::DEEPER_LINE_FIX));
    }

    /// Drop an unexpected indented block whole, through its matching dedent,
    /// so a line indented one level too deep is one error, not one per line
    /// under it (#607).
    pub(super) fn skip_block(&mut self) {
        let mut depth = 0_usize;
        loop {
            match self.peek() {
                TokKind::Eof => return,
                TokKind::Indent => depth += 1,
                TokKind::Dedent => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.i += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
    }

    pub(super) fn skip_separators(&mut self) {
        while matches!(self.peek(), TokKind::Newline) {
            self.i += 1;
        }
    }

    pub(super) fn at_block_end(&self) -> bool {
        matches!(self.peek(), TokKind::Dedent | TokKind::Eof)
    }

    // --- statements -------------------------------------------------------

    // --- expressions (Pratt) ---------------------------------------------

    // --- bodies and helpers ----------------------------------------------

    /// The name written here. A keyword there is reported once and read as
    /// that name, so the rest of the declaration still parses
    /// ([FLAVOR-ML-BIND]).
    pub(super) fn ident(&mut self) -> Option<String> {
        let name = match (self.peek(), keyword_spelling(self.peek())) {
            (TokKind::Ident(name), _) => name.clone(),
            (_, Some(word)) => {
                self.error(keyword_is_no_name(word));
                word.to_owned()
            }
            _ => {
                self.error(crate::missing_node("identifier"));
                return None;
            }
        };
        self.advance();
        Some(name)
    }

    /// Consume zero or more `::segment` suffixes after an already-consumed
    /// identifier, retaining the written qualification for canonical fields
    /// which still store type/effect/constructor names as strings.
    fn qualified_name_tail(&mut self, first: String) -> String {
        let mut segments = vec![first];
        while self.eat(&TokKind::ColonColon) {
            if let Some(segment) = self.ident() {
                segments.push(segment);
            } else {
                self.error(
                    "A name is missing after `::`. Add it, or check the code just before it.",
                );
                break;
            }
        }
        segments.join("::")
    }

    fn expect_eq(&mut self) -> bool {
        if self.eat(&TokKind::Eq) {
            true
        } else {
            self.error(crate::missing("=", ""));
            false
        }
    }
}

/// An uppercase initial marks a constructor/type name; lowercase marks a value
/// binding or variable, mirroring the Default flavor's lexical convention.
/// The name an inline record literal would construct, for the heads that can
/// carry one: a bare identifier, or a QUALIFIED PATH naming a constructor
/// reached across a module boundary (`Geo::Circle(radius = 3)`). Rendered with
/// `::` exactly as the Default flavor's `field_text` renders the name in
/// `Geo::Circle { radius: 3 }`, so both spellings reach the assembler as one
/// name ([FLAVOR-IR-EQUIV]).
///
/// Without the path arm the qualified form was parsed as APPLICATION to a
/// parenthesised group: `radius = 3` collapsed to a bare `radius` and the value
/// was dropped, so an exported union's constructors were reachable only from
/// inside their own module ([MODULES-EXPORTS], [MODULES-OPAQUE-TYPES] — which
/// singles out OPAQUE constructors as the private ones).
fn record_head(head: &MlExpr) -> Option<String> {
    match head {
        MlExpr::Ident(name) => Some(name.clone()),
        MlExpr::Path(path) => Some(path.segments.join("::")),
        _ => None,
    }
}

/// A capitalised name is a constructor; a qualified path (`lib::Done`) is one
/// when its last segment is, so another namespace's constructors can be
/// matched by their path [FLAVOR-ML-MATCH].
pub(super) fn is_constructor(name: &str) -> bool {
    name.rsplit("::")
        .next()
        .is_some_and(osprey_ast::is_constructor_name)
}

/// A parsed `handle Effect` and its arms, waiting for the region it handles.
/// The containing block supplies its remainder. Implements [EFFECTS-HANDLE-REST].
struct HandleHead {
    stage: Stage,
    effect: String,
    /// `handle E as cap`: the capability the region binds ([EFFECTS-INSTANCE]).
    capability: Option<String>,
    arms: Vec<MlHandleArm>,
    clauses: MlClauses,
    pos: Position,
}

impl HandleHead {
    fn over(self, body: MlExpr) -> MlExpr {
        MlExpr::Handle {
            stage: self.stage,
            effect: self.effect,
            capability: self.capability,
            arms: self.arms,
            clauses: self.clauses,
            body: Box::new(body),
            pos: self.pos,
        }
    }
}
