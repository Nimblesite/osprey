//! Type checking: validation.
use super::{names, type_name_to_type, Checker, CtorInstance, HashMap, Type, TypeError};

// [FFI-OWNERSHIP] The names the runtime's headers mark, listed by build.rs.
include!(concat!(env!("OUT_DIR"), "/ownership_names.rs"));

/// Every `extern` of a marked name, however deeply it is declared.
struct OwnedExterns(Vec<(String, Option<osprey_ast::Position>)>);

impl osprey_ast::AstVisitor for OwnedExterns {
    fn statement(&mut self, stmt: &osprey_ast::Stmt) {
        if let osprey_ast::Stmt::Extern { name, position, .. } = stmt
            && RUNTIME_OWNERSHIP.contains(&name.as_str())
        {
            self.0.push((name.clone(), *position));
        }
    }
}

fn owned_by_runtime(name: &str) -> String {
    format!("The function `{name}` takes or frees memory the runtime manages, so a program cannot declare it. Remove the extern and let the compiler manage the value.")
}

impl Checker {
    /// Reject concrete receiver/value types that their built-in runtime cannot
    /// interpret. Unresolved generalized variables remain the one inference
    /// limitation: Osprey has no type-class constraint to preserve the
    /// obligation in a polymorphic scheme.
    pub(super) fn validate_builtin_uses(&mut self) {
        let mut uses = std::mem::take(&mut self.ground_uses);
        uses.extend(self.take_builtin_uses());
        for (name, ty) in uses {
            let resolved = self.ctx.apply(&ty);
            let resolved = match self.use_sites.get(&name) {
                Some(site) => self.ctx.exposed_at(resolved, site),
                None => resolved,
            };
            let located = crate::builtin_constraints::operation_name(&name);
            let (operation, callee) = crate::builtin_constraints::split_via(located);
            let message = self
                .undecided_comparison(operation, &resolved)
                .or_else(|| self.undecided_structural_equals(operation, &resolved))
                .or_else(|| {
                    let named = |name: &str, args: &[Type]| self.named_at_use(name, args);
                    crate::builtin_constraints::invalid_use(operation, &resolved, &named)
                });
            if let Some(message) = message {
                self.errors.push(
                    TypeError::new(required_by(message, &name, callee))
                        .with_pos(crate::builtin_constraints::source_position(&name)),
                );
            }
        }
    }

    /// Reject every `extern` signature that names an anonymous record, a
    /// non-FFI-safe record (generic, opaque, empty, recursive, or holding
    /// non-C fields), a union, or a struct-by-value callback parameter
    /// ([FFI-STRUCT-VALUE]). Runs after pass one so declaration order never
    /// matters.
    pub(super) fn validate_extern_signatures(&mut self, program: &osprey_ast::Program) {
        let mut owned = OwnedExterns(Vec::new());
        osprey_ast::walk_program(program, &mut owned);
        for (name, position) in owned.0 {
            self.record_err(TypeError::new(owned_by_runtime(&name)), position);
        }
        for stmt in &program.statements {
            self.validate_extern_stmt(stmt);
        }
    }

    fn validate_extern_stmt(&mut self, stmt: &osprey_ast::Stmt) {
        match stmt {
            osprey_ast::Stmt::Extern { name, position, .. } => {
                self.validate_one_extern(name, *position);
            }
            osprey_ast::Stmt::Namespace { body, .. } => {
                for inner in body {
                    self.validate_extern_stmt(inner);
                }
            }
            _ => {}
        }
    }

    fn validate_one_extern(&mut self, name: &str, position: Option<osprey_ast::Position>) {
        let Some((params, ret)) = self.fn_sigs.get(name).cloned() else {
            return;
        };
        let lookup = |rec: &str| self.ffi_record_descriptor(rec);
        match crate::numeric::ffi::memory::declaration(name, &params, &ret, &lookup) {
            Err(msg) => return self.record_err(TypeError::new(msg), position),
            Ok(Some(_)) => return,
            Ok(None) => {}
        }
        let is_union = |ty_name: &str| self.union_variants.contains_key(ty_name);
        let errors: Vec<String> = params
            .iter()
            .chain(std::iter::once(&ret))
            .filter_map(|ty| {
                crate::numeric::ffi::extern_type_error(name, ty, false, &lookup, &is_union)
            })
            .collect();
        for msg in errors {
            self.record_err(TypeError::new(msg), position);
        }
    }

    fn ffi_record_descriptor(&self, name: &str) -> Option<crate::numeric::ffi::RecordDescriptor> {
        let info = self.ctors.get(name).filter(|c| c.owner_is_record)?;
        let empty = HashMap::new();
        let fields = info
            .fields
            .iter()
            .map(|(fname, fty)| (fname.clone(), type_name_to_type(fty, &empty)))
            .collect();
        Some(crate::numeric::ffi::RecordDescriptor {
            is_generic: !info.type_params.is_empty(),
            is_opaque: self.opaque_types.contains(name),
            fields,
        })
    }

    /// Reject every discarded value that is not `Unit`: a bare statement runs
    /// for its effects, and `let _ =` may drop anything but a `Result`. A type
    /// variable that never resolved is left alone, since nothing proves it is
    /// not `Unit`. Implements [BLOCK-DISCARD], [ERROR-RESULT-DISCARD].
    pub(super) fn validate_discards(&mut self) {
        let discards = std::mem::take(&mut self.discards);
        for d in discards {
            let resolved = self.ctx.apply(&d.ty);
            if let Some(message) = discard_error(&resolved, d.explicit) {
                self.record_err(TypeError::new(message), d.position);
            }
        }
    }

    /// Settle every arithmetic overload left open by
    /// [`Checker::deferred_arith`], now that nothing further can constrain an
    /// operand. A site is settled only once something DECIDES it — an
    /// operand, or a result another use already pinned
    /// ([`Self::arith_site_decided`]) — because the integer default is a
    /// guess, and a guessed variable is exactly how
    /// `abs(a - b) <= atol + rtol * abs(b)` failed: the `abs` site settled
    /// first, before the subtraction feeding it, and poisoned every float use
    /// of the operand they share. When nothing new can become ready the first
    /// open site defaults, which is safe: a site nothing decides can only
    /// ever be wanted at the default. Resolving one site can constrain
    /// another's operand — `fn twice(x) = x + x` used by
    /// `fn quad(y) = twice(y) + twice(y)` — so each pass re-tests readiness.
    pub(super) fn resolve_deferred_arithmetic(&mut self) {
        self.defer_arith = false;
        let mut pending: Vec<(String, Type)> = self
            .builtin_uses
            .iter()
            .filter(|(name, _)| crate::expr::is_deferred_arith(name))
            .cloned()
            .collect();
        while !pending.is_empty() {
            let before = self.ctx.bound_count();
            self.resolve_field_uses();
            let mut settled: Vec<(String, Type)> = Vec::new();
            pending.retain(|(name, site)| {
                let ready = self.arith_site_decided(site);
                if ready {
                    settled.push((name.clone(), site.clone()));
                }
                !ready
            });
            for (name, site) in &settled {
                self.resolve_deferred_arith(name, site);
            }
            if !pending.is_empty() && self.ctx.bound_count() == before {
                let (name, site) = pending.remove(0);
                self.resolve_deferred_arith(&name, &site);
            }
        }
    }

    /// Whether something already decides this deferred site's overload: any
    /// operand, or the result another use has pinned to a concrete type. An
    /// undecided site must not guess — the integer default is only safe once
    /// nothing can still want float.
    fn arith_site_decided(&mut self, site: &Type) -> bool {
        let Type::Fun { params, ret } = self.ctx.apply(site) else {
            return false;
        };
        params
            .iter()
            .chain(std::iter::once(ret.as_ref()))
            .any(|ty| !matches!(self.ctx.apply(ty), Type::Var(_)))
    }

    /// Build the instantiated field types of a constructor against fresh type
    /// arguments. Returns (per-type-param fresh var, declared field map).
    pub(crate) fn ctor_instance(&mut self, name: &str) -> Option<CtorInstance> {
        let info = self.ctors.get(name)?;
        let owner = info.owner.clone();
        let is_record = info.owner_is_record;
        let params = info.type_params.clone();
        let raw_fields = info.fields.clone();
        let mut pmap = HashMap::new();
        let mut args = Vec::new();
        for p in &params {
            let v = self.ctx.fresh();
            drop(pmap.insert(p.clone(), v.clone()));
            args.push(v);
        }
        let fields = raw_fields
            .iter()
            .map(|(fname, fty)| (fname.clone(), type_name_to_type(fty, &pmap)))
            .collect();
        Some((args, fields, owner, is_record))
    }
}
/// The diagnostic for discarding a value of type `ty`, or `None` when that is
/// legal. `explicit` marks a `let _ =`, which needs no advice about binding it.
fn discard_error(ty: &Type, explicit: bool) -> Option<String> {
    match ty {
        // Never constrained, so nothing here proves it is not `Unit`.
        Type::Var(_) => None,
        Type::Con { name, .. } if matches!(name.as_str(), names::UNIT | names::NEVER) => None,
        // Dropping a `Result` drops its error channel, the one thing the type
        // exists to make visible.
        Type::Con { name, .. } if name == names::RESULT => Some(
            "This `Result` is thrown away, so its error is never checked. Handle it with `match` or `?:`."
                .to_owned(),
        ),
        _ if explicit => None,
        other => Some(format!(
            "This statement computes a value of type `{}` and throws it away. Use the value, or \
             remove the statement. Only if it must run for its side effects, write `let _ =` before it.",
            other.shown()
        )),
    }
}

/// A constraint's message, naming the generic function whose body needs it
/// and the constraint it places, when the error is reported at the call that
/// decided the type: "...; `show` needs a printable argument"
/// [TYPE-CONSTRAINTS].
fn required_by(message: String, key: &str, callee: Option<&str>) -> String {
    let constraint = crate::builtin_constraints::constraint_of(key);
    match (callee, constraint) {
        (Some(callee), Some((constraint, _))) => {
            format!("{message} (`{callee}` needs a {constraint} argument.)")
        }
        (Some(callee), None) => format!("{message} (Required by `{callee}`.)"),
        (None, _) => message,
    }
}
