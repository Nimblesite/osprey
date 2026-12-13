use super::Owner;
use crate::{lint_level::UNUSED_RESULT, TypeWarning};
use osprey_ast::Position;

/// The source binding form behind an unused-symbol diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusedKind {
    /// A lexical `let` or `mut` binding.
    Variable,
    /// A function or lambda parameter.
    Parameter,
    /// A match/select pattern binder.
    PatternBinding,
    /// An operation parameter in a handler arm.
    HandlerParameter,
}

impl UnusedKind {
    /// Stable diagnostic code used by compiler and editor clients.
    #[must_use]
    pub const fn rule(self) -> &'static str {
        match self {
            Self::Variable => "unused-variable",
            Self::Parameter => "unused-parameter",
            Self::PatternBinding => "unused-pattern-binding",
            Self::HandlerParameter => "unused-handler-parameter",
        }
    }
}

/// An unused binding and the source identity needed to locate its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusedSymbol {
    /// Compiler diagnostic, anchored to the owning source declaration.
    pub warning: TypeWarning,
    /// The source name, independent of the rendered message.
    pub name: String,
    /// The declaration form clients should locate.
    pub kind: UnusedKind,
    /// `let`, function/lambda, handler-arm, or top-level expression position;
    /// patterns inherit the nearest owner because they carry no AST position.
    pub owner_position: Option<Position>,
    /// Earlier binders with this owner, kind, and name, including used ones.
    /// This disambiguates repeated names in separate arms of the same owner.
    pub occurrence: usize,
}

pub(super) fn symbol(
    name: &str,
    kind: UnusedKind,
    owner: Owner<'_>,
    occurrence: usize,
) -> UnusedSymbol {
    let message = match kind {
        UnusedKind::Variable => format!("The variable `{name}` is never used. Remove it."),
        UnusedKind::Parameter => {
            format!("The parameter `{name}` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_{name}`.")
        }
        UnusedKind::PatternBinding => {
            format!("The pattern binding `{name}` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there.")
        }
        UnusedKind::HandlerParameter => format!(
            "The parameter `{name}` of handler `{}` is never used. Remove it. Only if the operation's signature requires it, rename it `_{name}`.",
            owner.name
        ),
    };
    UnusedSymbol {
        warning: TypeWarning {
            message,
            position: owner.position,
            rule: kind.rule(),
        },
        name: name.to_owned(),
        kind,
        owner_position: owner.position,
        occurrence,
    }
}

pub(super) struct Binding {
    pub(super) symbol: UnusedSymbol,
    pub(super) linkage: Option<String>,
    pub(super) used: bool,
    pub(super) failure_origin: Option<usize>,
    pub(super) failure_consumed: bool,
}

pub(super) fn mark_result_binding(symbol: &mut UnusedSymbol) {
    symbol.warning.rule = UNUSED_RESULT;
    symbol.warning.message = format!(
        "The Result `{}` is never checked. Handle it with `match` or `?:`.",
        symbol.name
    );
}

pub(super) fn mark_failure_payload(symbol: &mut UnusedSymbol) {
    symbol.warning.rule = UNUSED_RESULT;
    symbol.warning.message = format!(
        "The failure payload `{}` is never read. Bind it to `_` to discard it.",
        symbol.name
    );
}

pub(super) fn classify_failure_aliases(bindings: &mut [Binding]) {
    let consumed: Vec<bool> = bindings.iter().map(|b| b.failure_consumed).collect();
    for binding in bindings {
        if !binding.used
            && let Some(root) = binding.failure_origin
            && !consumed.get(root).copied().unwrap_or(false)
        {
            mark_failure_payload(&mut binding.symbol);
        }
    }
}
