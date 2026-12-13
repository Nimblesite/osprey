//! Single-pass AST pre-scan and reverse-caller worklist for [`super::callback_boundaries`].
use super::{call_parts, walk_boundary_children, Boundary, CallSite};
use crate::effect_rows::{
    expression_name, walk_children, Analyzer, Callable, CallableEnv, Expr, IndexedCallable, Value,
};
use std::collections::{BTreeSet, VecDeque};

const SPAWN: u8 = 1 << 0;
const UNTIMED_SPAWN: u8 = 1 << 1;
const FINALLY: u8 = 1 << 2;
const ARM: u8 = 1 << 3;
const CALLBACK: u8 = 1 << 4;

/// Program-wide boundary facts gathered in one linear AST pass so
/// [`super::BoundaryContext`] walks only functions reachable from a real
/// boundary site instead of every function six times.
pub(super) struct BoundaryScan {
    pub(super) has_externs: bool,
    pub(super) has_registrar_values: bool,
    direct_mask: Vec<u8>,
    reverse_callers: Vec<Vec<usize>>,
}

impl BoundaryScan {
    pub(super) fn new(analyzer: &Analyzer<'_>) -> Self {
        let count = analyzer.index.functions.len();
        let has_externs = analyzer
            .index
            .qualified
            .values()
            .any(|callable| matches!(callable, IndexedCallable::Extern { .. }));
        let has_registrar_values = analyzer.returns.iter().flatten().any(value_has_registrar)
            || analyzer.file_scope.values.any_value(value_has_registrar);
        let mut direct_mask = vec![0_u8; count];
        let mut callers = vec![BTreeSet::new(); count];
        for (id, function) in analyzer.index.functions.iter().enumerate() {
            let mut mask = 0_u8;
            scan_expr(
                analyzer,
                &function.scope,
                id,
                function.body,
                has_externs,
                &mut mask,
                &mut callers,
            );
            if let Some(slot) = direct_mask.get_mut(id) {
                *slot = mask;
            }
        }
        let reverse_callers = callers
            .into_iter()
            .map(|set| set.into_iter().collect())
            .collect();
        Self {
            has_externs,
            has_registrar_values,
            direct_mask,
            reverse_callers,
        }
    }

    pub(super) fn seed(&self, analyzer: &Analyzer<'_>, boundary: Boundary) -> VecDeque<usize> {
        let bit = boundary_bit(boundary);
        let seed_all = matches!(boundary, Boundary::Callback | Boundary::UntimedCallback)
            && self.has_registrar_values;
        analyzer
            .index
            .functions
            .iter()
            .enumerate()
            .filter(|(id, function)| {
                !function.parameters.is_empty()
                    && (seed_all || self.direct_mask.get(*id).is_some_and(|m| m & bit != 0))
            })
            .map(|(id, _)| id)
            .collect()
    }

    pub(super) fn enqueue_callers(
        &self,
        analyzer: &Analyzer<'_>,
        fn_id: usize,
        queued: &mut BTreeSet<usize>,
        queue: &mut VecDeque<usize>,
    ) {
        for &caller in self
            .reverse_callers
            .get(fn_id)
            .map_or(&[][..], Vec::as_slice)
        {
            if analyzer
                .index
                .functions
                .get(caller)
                .is_some_and(|f| !f.parameters.is_empty())
                && queued.insert(caller)
            {
                queue.push_back(caller);
            }
        }
    }

    pub(super) fn callee_may_be_registrar(
        &self,
        analyzer: &Analyzer<'_>,
        site: &CallSite<'_>,
    ) -> bool {
        if let Expr::Identifier(name) = site.callee {
            return site.env.values.get(name).is_some_and(value_has_registrar);
        }
        self.has_registrar_values
            || expr_may_carry_registrar(
                analyzer,
                site.scope,
                site.env,
                self.has_externs,
                site.callee,
            )
    }

    pub(super) fn args_may_carry_registrar(
        &self,
        analyzer: &Analyzer<'_>,
        site: &CallSite<'_>,
    ) -> bool {
        if site.arguments.first().is_none() && site.named.is_empty() {
            return false;
        }
        self.has_registrar_values
            || site
                .arguments
                .iter()
                .chain(site.named.iter().map(|arg| &arg.value))
                .any(|arg| {
                    expr_may_carry_registrar(analyzer, site.scope, site.env, self.has_externs, arg)
                })
    }
}

fn boundary_bit(boundary: Boundary) -> u8 {
    match boundary {
        Boundary::Spawn => SPAWN,
        Boundary::UntimedSpawn => UNTIMED_SPAWN,
        Boundary::Finally => FINALLY,
        Boundary::Arm => ARM,
        Boundary::Callback | Boundary::UntimedCallback => CALLBACK,
    }
}

fn scan_expr(
    analyzer: &Analyzer<'_>,
    scope: &[String],
    caller_id: usize,
    expr: &Expr,
    has_externs: bool,
    mask: &mut u8,
    callers: &mut [BTreeSet<usize>],
) {
    match expr {
        Expr::Spawn { deadline, .. } => {
            *mask |= SPAWN;
            if deadline.is_none() {
                *mask |= UNTIMED_SPAWN;
            }
        }
        Expr::Handler { arms, finally, .. } => {
            if !arms.is_empty() {
                *mask |= ARM;
            }
            if finally.is_some() {
                *mask |= FINALLY;
            }
        }
        Expr::Call { .. } | Expr::Pipe { .. } => {
            if let Some((callee, _, _)) = call_parts(expr)
                && let Some(callee_id) = resolved_callee_id(analyzer, scope, callee)
                && let Some(set) = callers.get_mut(callee_id)
            {
                let _ = set.insert(caller_id);
            }
        }
        _ if is_direct_registrar_expr(analyzer, scope, has_externs, expr) => {
            *mask |= CALLBACK;
        }
        _ => {}
    }
    walk_boundary_children(expr, |child| {
        scan_expr(
            analyzer,
            scope,
            caller_id,
            child,
            has_externs,
            mask,
            callers,
        );
    });
}

fn resolved_callee_id(analyzer: &Analyzer<'_>, scope: &[String], callee: &Expr) -> Option<usize> {
    let name = match callee {
        Expr::Path(path) => path.to_string(),
        _ => expression_name(callee)?.to_owned(),
    };
    analyzer.index.resolve(scope, &name)
}

fn is_direct_registrar_expr(
    analyzer: &Analyzer<'_>,
    scope: &[String],
    has_externs: bool,
    expr: &Expr,
) -> bool {
    match expr {
        Expr::Identifier(name) => {
            crate::builtins::is_c_callback_slot(name, 1)
                || (has_externs && analyzer.index.extern_totality(scope, name).is_some())
        }
        Expr::Path(path) => {
            has_externs
                && analyzer
                    .index
                    .extern_totality(scope, &path.to_string())
                    .is_some()
        }
        _ => false,
    }
}

fn expr_may_carry_registrar(
    analyzer: &Analyzer<'_>,
    scope: &[String],
    env: &CallableEnv,
    has_externs: bool,
    expr: &Expr,
) -> bool {
    let direct = is_direct_registrar_expr(analyzer, scope, has_externs, expr)
        || matches!(expr, Expr::Identifier(name) if env.values.get(name).is_some_and(value_has_registrar));
    if direct {
        return true;
    }
    let mut found = false;
    walk_children(expr, |child| {
        if !found && expr_may_carry_registrar(analyzer, scope, env, has_externs, child) {
            found = true;
        }
    });
    found
}

pub(super) fn is_lambda_call(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Call { function, .. } | Expr::Pipe { right: function, .. }
            if matches!(function.as_ref(), Expr::Lambda { .. })
    )
}

fn value_has_registrar(value: &Value) -> bool {
    !value.c_registrar.is_empty()
        || value.nested().any(value_has_registrar)
        || value.callable.as_ref().is_some_and(callable_has_registrar)
}

fn callable_has_registrar(callable: &Callable) -> bool {
    match callable {
        Callable::Known(known) => known.returned.as_deref().is_some_and(value_has_registrar),
        Callable::Alternatives(choices) => choices.iter().any(callable_has_registrar),
        Callable::Parameter { .. } | Callable::Unknown => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::effect_rows_tests::diagnostics;

    #[test]
    fn boundary_scan_tracks_qualified_extern_and_forwarded_helper_paths() {
        let forwarded_src = r"
effect Ping { control ping: fn() -> int }
module Native {
    extern fn reg(cb: fn() -> int) -> int
    fn relay(cb: fn() -> int) -> int = Native::reg(cb)
}
fn forward(cb: fn() -> int) -> int = Native::relay(cb)
fn bad() -> int !Ping = perform Ping.ping()
fn main() -> int = forward(bad)
";
        let errors = diagnostics(forwarded_src);
        assert!(
            errors.iter().any(|err| err.message.contains("Ping.ping")),
            "expected C-callback boundary error through qualified path: {errors:?}"
        );

        let passed_reg_src = r"
effect Ping { control ping: fn() -> int }
module Native {
    extern fn reg(cb: fn() -> int) -> int
}
fn apply(r: fn(fn() -> int) -> int, cb: fn() -> int) -> int = r(cb)
fn bad() -> int !Ping = perform Ping.ping()
fn main() -> int = apply(Native::reg, bad)
";
        let passed_errors = diagnostics(passed_reg_src);
        assert!(
            passed_errors
                .iter()
                .any(|err| err.message.contains("Ping.ping")),
            "expected C-callback error for passed qualified extern registrar: {passed_errors:?}"
        );
    }
}
