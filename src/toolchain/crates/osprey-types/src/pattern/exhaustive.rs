//! Exhaustiveness and redundancy of match arms.

use super::is_result_variant;
use crate::check::Checker;
use crate::error::TypeError;
use crate::ty::names;
use crate::ty::Type;
use osprey_ast::Expr;
use osprey_ast::MatchArm;
use osprey_ast::Pattern;
use std::collections::BTreeSet;
use std::collections::HashSet;

/// An armless `match` leaves every value without an arm ([TYPE-MATCH-EXHAUSTIVE]).
const ARMLESS_MATCH: &str =
    "This match has no arms, so no value can reach one. Add its arms, or a `_` arm.";

/// Literal arms never cover a number or `string` ([TYPE-MATCH-EXHAUSTIVE]).
pub(super) const OPEN_SCALAR: &str = "does not cover every value. Add a `_` arm for the rest.";

impl Checker {
    /// Enforce exhaustiveness where it is unambiguous: `bool` needs both
    /// constructors; a known union/`Result` needs every variant; a number or
    /// `string` needs a catch-all; and an armless match covers nothing —
    /// unless a catch-all arm is present ([TYPE-MATCH-EXHAUSTIVE]).
    pub(super) fn check_exhaustive(&mut self, disc: &Type, arms: &[MatchArm]) {
        let dp = self.scrutinee(disc, arms);
        if arms
            .iter()
            .any(|a| self.is_catch_all(&a.pattern, dp.is_named(names::ANY)))
        {
            return;
        }
        match &dp {
            t if t.is_named(names::BOOL) => self.check_bool_exhaustive(arms),
            // An erased value's row is not known until run time, so no set of
            // structural arms can cover it ([TYPE-ANY], [TYPE-MATCH-EXHAUSTIVE]).
            t if t.is_named(names::ANY) => {
                self.errors.push(TypeError::new(super::ERASED_CATCH_ALL));
            }
            Type::Con { name, .. } if self.union_variants.contains_key(name) => {
                self.check_union_exhaustive(name, arms);
            }
            _ if arms.is_empty() => self.errors.push(TypeError::new(ARMLESS_MATCH)),
            t if open_scalar(t)
                && arms
                    .iter()
                    .all(|a| matches!(a.pattern, Pattern::Literal(_))) =>
            {
                self.errors
                    .push(TypeError::new(format!("This match on `{t}` {OPEN_SCALAR}")));
            }
            _ => {}
        }
    }

    /// The scrutinee's type, or the one its literal arms fix while inference
    /// has not resolved it yet.
    pub(super) fn scrutinee(&mut self, disc: &Type, arms: &[MatchArm]) -> Type {
        match self.ctx.apply(disc) {
            Type::Var(_) => literal_subject(arms).unwrap_or_else(|| self.ctx.apply(disc)),
            known => known,
        }
    }

    fn check_union_exhaustive(&mut self, name: &str, arms: &[MatchArm]) {
        let all = self.union_variants.get(name).cloned().unwrap_or_default();
        let covered: HashSet<String> = arms
            .iter()
            .filter_map(|a| self.pattern_ctor_name(&a.pattern))
            .collect();
        let missing: Vec<String> = all.into_iter().filter(|v| !covered.contains(v)).collect();
        if !missing.is_empty() {
            self.errors.push(TypeError::new(format!(
                "This match on `{name}` has no arm for {}. Add the missing arms, or a `_` arm.",
                missing.join(", ")
            )));
        }
    }

    fn check_bool_exhaustive(&mut self, arms: &[MatchArm]) {
        let mut has_true = false;
        let mut has_false = false;
        for arm in arms {
            if let Pattern::Literal(expr) = &arm.pattern
                && let Expr::Bool(b) = expr.as_ref()
            {
                has_true |= *b;
                has_false |= !*b;
            }
        }
        if !(has_true && has_false) {
            self.errors.push(TypeError::new(
                "This match on `bool` must cover both `true` and `false`. Add the missing arm.",
            ));
        }
    }

    /// Flag arms that can never run: any arm after an irrefutable (catch-all)
    /// arm, a repeated constructor/variant arm, and a structural arm an
    /// earlier structural arm shadows — a `..`-opened row covers every row
    /// extending it, and a closed row repeats only itself; arm order must
    /// never resolve that silently ([PATTERN-STRUCTURAL]). Over a concrete
    /// record scrutinee a well-typed structural arm always selects, so it also
    /// ends the reachable arms. Implements [TYPE-MATCH-EXHAUSTIVE].
    pub(super) fn check_redundant_arms(&mut self, arms: &[MatchArm], disc: &Type) {
        let concrete_row = {
            let dp = self.ctx.apply(disc);
            self.is_row_scrutinee(&dp)
        };
        let mut covered_by: Option<&str> = None;
        let mut seen: HashSet<String> = HashSet::new();
        let mut seen_rows: Vec<(BTreeSet<&str>, bool)> = Vec::new();
        for arm in arms {
            if let Some(earlier) = covered_by {
                self.errors.push(TypeError::new(format!(
                    "This match arm can never run because an earlier {earlier} already covers every case. Remove it."
                )));
                continue;
            }
            if let Some(name) = self.pattern_ctor_name(&arm.pattern)
                && !seen.insert(name.clone())
            {
                self.errors.push(TypeError::new(format!(
                    "This match arm can never run because an earlier arm already matches `{name}`. Remove it."
                )));
            }
            if let Pattern::Structural { fields, open } = &arm.pattern {
                let names: BTreeSet<&str> = fields.iter().map(|(f, _)| f.as_str()).collect();
                if let Some(shadow) = shadowing_row(&seen_rows, &names) {
                    self.errors
                        .push(TypeError::new(format!("This match arm can never run because {shadow}. Remove it, or move it above that arm.")));
                }
                seen_rows.push((names, *open));
                // A well-typed structural arm over a concrete record always
                // selects, so nothing after it can run.
                covered_by = concrete_row.then_some("structural arm");
                continue;
            }
            covered_by = self.is_irrefutable(&arm.pattern).then_some("catch-all");
        }
    }

    /// Whether a concrete scrutinee exposes a field row to structural arms — a
    /// record type, or a nominal record referenced by name. The pure query
    /// behind [`Self::structural_row`], for reachability decisions.
    pub(super) fn is_row_scrutinee(&self, dp: &Type) -> bool {
        match dp {
            Type::Record { .. } => true,
            Type::Con { name, .. } => self.ctors.get(name).is_some_and(|i| i.owner_is_record),
            _ => false,
        }
    }

    /// Whether an arm absorbs every remaining case for *exhaustiveness*: a
    /// wildcard, a typed binding (a single `n: Int` arm is treated as a catch-all
    /// so it is not flagged non-exhaustive), or a genuine variable binding. A
    /// capitalised bare name is a (possibly mis-spelled) constructor attempt — not
    /// a catch-all — so the missing/unknown-variant path reports it.
    fn is_catch_all(&self, pattern: &Pattern, erased: bool) -> bool {
        match pattern {
            Pattern::Wildcard => true,
            Pattern::TypeAnnotated { .. } => !erased || Self::selects_every_erased(pattern),
            Pattern::Binding(name) => self.is_variable_binding(name),
            _ => false,
        }
    }

    /// Irrefutable patterns for *reachability*: only a wildcard or a genuine
    /// variable binding truly covers every remaining value. A typed binding is a
    /// type *test* (refutable), so it does not make later arms unreachable.
    fn is_irrefutable(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Wildcard => true,
            Pattern::Binding(name) => self.is_variable_binding(name),
            Pattern::TypeAnnotated { .. } => Self::selects_every_erased(pattern),
            _ => false,
        }
    }

    /// A bare binding is a variable unless it names a variant. Its capitals say
    /// nothing: Dart allows `var Foo`, and a flavor that reads a capitalised name
    /// as a case lowers it to a constructor ([PATTERN-CASE-NAMES]).
    fn is_variable_binding(&self, name: &str) -> bool {
        !is_result_variant(name) && !self.names_variant(name)
    }

    /// Whether a bare name selects a user variant, payload or not, as ML's
    /// upper-case patterns and codegen's `pattern_ctor` read it. The built-in
    /// `Result` variants keep their own auto-wrap rules. Implements
    /// [TYPE-MATCH-EXHAUSTIVE].
    pub(super) fn names_variant(&self, name: &str) -> bool {
        self.ctors
            .get(name)
            .is_some_and(|i| i.owner != names::RESULT)
    }

    /// The variant a pattern covers for exhaustiveness, if any: an explicit
    /// constructor, a bare built-in `Result` variant (`Success`/`Error`), or a
    /// bare user variant.
    fn pattern_ctor_name(&self, pattern: &Pattern) -> Option<String> {
        match pattern {
            Pattern::Constructor { name, .. } => Some(name.clone()),
            Pattern::Binding(name) if is_result_variant(name) || self.names_variant(name) => {
                Some(name.clone())
            }
            _ => None,
        }
    }
}

/// The description of an earlier structural arm that makes one carrying
/// `names` unreachable: an open row it extends (an open `{ x, .. }` selects
/// every row carrying `x`), or an identical closed row. Rows are compared as
/// ordered sets so the diagnostic spelling is deterministic.
fn shadowing_row(seen: &[(BTreeSet<&str>, bool)], names: &BTreeSet<&str>) -> Option<String> {
    seen.iter().find_map(|(prev, open)| {
        if *open && prev.is_subset(names) {
            let spelled = prev.iter().copied().collect::<Vec<_>>().join(", ");
            Some(format!(
                "an earlier `{{ {spelled}, .. }}` arm already covers this row"
            ))
        } else if !*open && prev == names {
            Some("an earlier arm already matches this row".to_string())
        } else {
            None
        }
    })
}

/// A number or `string`: no finite set of literal arms covers it.
pub(super) fn open_scalar(ty: &Type) -> bool {
    crate::numeric::Numeric::of_type(ty).is_some() || ty.is_named(names::STRING)
}

/// The type a literal arm (or literal or-pattern) fixes for a scrutinee
/// inference has not resolved yet (`f x = match x` with `1 | 2 => …`).
fn literal_subject(arms: &[MatchArm]) -> Option<Type> {
    arms.iter()
        .find_map(|arm| literal_pattern_type(&arm.pattern))
        .map(|name| Type::con(name, Vec::new()))
}

fn literal_pattern_type(pattern: &Pattern) -> Option<&'static str> {
    match pattern {
        Pattern::Literal(literal) => match literal.as_ref() {
            Expr::Integer(_) => Some(names::INT),
            Expr::Float(_) => Some(names::FLOAT),
            Expr::Str(_) => Some(names::STRING),
            Expr::Bool(_) => Some(names::BOOL),
            _ => None,
        },
        Pattern::Or(alternatives) => alternatives.iter().find_map(literal_pattern_type),
        _ => None,
    }
}
