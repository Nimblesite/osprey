//! Preserve declaration scope while specialization emits into a caller's frame.
use super::{CellSlot, Codegen, FnSig, LambdaDef};
use crate::closure::Environment;
use crate::llty::Value;
use osprey_types::Type;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Default)]
pub(crate) struct LexicalScopeState {
    scopes: Vec<HashMap<String, Value>>,
    scope_ids: Vec<usize>,
    lambdas: HashMap<String, LambdaDef>,
    inline_lambdas: HashMap<String, crate::genfn::InlineLambda>,
    lambda_envs: HashMap<String, Environment>,
    call_aliases: HashMap<String, String>,
    fn_ptr_locals: HashMap<String, FnSig>,
    fn_value_types: HashMap<String, Type>,
    cell_vars: HashSet<String>,
    inlining: HashSet<String>,
    cell_slots: HashMap<String, CellSlot>,
    handler_value_captures: HashSet<String>,
}

impl LexicalScopeState {
    pub(crate) fn child(cg: &mut Codegen) -> Self {
        let mut saved = Self::default();
        saved.swap(cg);
        saved.clone().swap(cg);
        cg.push_scope();
        saved
    }

    pub(crate) fn enter(cg: &mut Codegen) -> Self {
        let mut saved = Self {
            call_aliases: cg.file_aliases.clone(),
            inlining: cg.inlining.clone(),
            ..Self::default()
        };
        saved.swap(cg);
        cg.push_scope();
        saved
    }

    pub(crate) fn restore(mut self, cg: &mut Codegen) {
        self.swap(cg);
    }

    /// Evaluate an argument in its caller at the point the application reaches it.
    pub(crate) fn with<T>(&mut self, cg: &mut Codegen, emit: impl FnOnce(&mut Codegen) -> T) -> T {
        self.swap(cg);
        let result = emit(cg);
        self.swap(cg);
        result
    }

    fn swap(&mut self, cg: &mut Codegen) {
        std::mem::swap(&mut self.scopes, &mut cg.scopes);
        std::mem::swap(&mut self.scope_ids, &mut cg.scope_ids);
        std::mem::swap(&mut self.lambdas, &mut cg.lambdas);
        std::mem::swap(&mut self.inline_lambdas, &mut cg.inline_lambdas);
        std::mem::swap(&mut self.lambda_envs, &mut cg.lambda_envs);
        std::mem::swap(&mut self.call_aliases, &mut cg.call_aliases);
        std::mem::swap(&mut self.fn_ptr_locals, &mut cg.fn_ptr_locals);
        std::mem::swap(&mut self.fn_value_types, &mut cg.fn_value_types);
        std::mem::swap(&mut self.cell_vars, &mut cg.cell_vars);
        std::mem::swap(&mut self.inlining, &mut cg.inlining);
        std::mem::swap(&mut self.cell_slots, &mut cg.cell_slots);
        std::mem::swap(
            &mut self.handler_value_captures,
            &mut cg.handler_value_captures,
        );
    }
}

impl Codegen {
    /// A completed declaration replaces every representation of its name.
    /// The containing lexical scope restores enclosing bindings on exit.
    /// Implements [BLOCK-SCOPE] and [PATTERN-BINDING-SCOPE].
    pub(crate) fn forget_binding(&mut self, name: &str) {
        for scope in &mut self.scopes {
            drop(scope.remove(name));
        }
        drop(self.cell_slots.remove(name));
        let _ = self.handler_value_captures.remove(name);
        drop(self.call_aliases.remove(name));
        drop(self.lambdas.remove(name));
        drop(self.inline_lambdas.remove(name));
        drop(self.lambda_envs.remove(name));
        drop(self.fn_ptr_locals.remove(name));
        drop(self.fn_value_types.remove(name));
    }

    pub(crate) fn with_local_scope<T>(&mut self, emit: impl FnOnce(&mut Self) -> T) -> T {
        self.in_scope(LexicalScopeState::child, emit)
    }

    /// Caller expressions must not inherit the callee's type substitution.
    #[inline]
    pub(crate) fn with_caller_types<T>(&mut self, emit: impl FnOnce(&mut Self) -> T) -> T {
        let original = self
            .application_caller
            .take()
            .map(|caller| std::mem::replace(&mut self.prog, caller));
        let result = emit(self);
        if let Some(original) = original {
            self.application_caller = Some(std::mem::replace(&mut self.prog, original));
        }
        result
    }
}

impl Codegen {
    // ---- scopes ----

    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.scope_ids.push(self.next_scope_id);
        self.next_scope_id = self.next_scope_id.saturating_add(1);
    }

    pub(crate) fn with_file_scope<T>(&mut self, emit: impl FnOnce(&mut Self) -> T) -> T {
        self.in_scope(LexicalScopeState::enter, emit)
    }

    /// Run `emit` in the lexical state `open` prepares, then put back what the
    /// caller had: bindings made inside never outlive the callee's frame.
    fn in_scope<T>(
        &mut self,
        open: fn(&mut Self) -> LexicalScopeState,
        emit: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = open(self);
        let result = emit(self);
        saved.restore(self);
        result
    }

    pub(crate) fn pop_scope(&mut self) {
        drop(self.scopes.pop());
        let _ = self.scope_ids.pop();
    }

    pub(crate) fn scope_id(&self) -> Option<usize> {
        self.scope_ids.last().copied()
    }

    /// The innermost binding whose value is the register `operand`.
    pub(crate) fn name_of(&self, operand: &str) -> Option<String> {
        self.scopes.iter().rev().find_map(|scope| {
            scope
                .iter()
                .filter(|(_, value)| value.operand == operand)
                .map(|(name, _)| name.clone())
                .min()
        })
    }

    /// Every in-scope binding whose operand satisfies `matches`.
    pub(crate) fn names_matching(&self, matches: impl Fn(&str) -> bool) -> Vec<String> {
        self.scopes
            .iter()
            .flat_map(|scope| scope.iter())
            .filter(|(_, value)| matches(&value.operand))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Whether a binding names `operand` as a fiber or channel handle, the one
    /// value a program may share under ownership
    /// [MEM-OWNERSHIP-STATIC-HANDLES].
    pub(crate) fn names_handle(&self, operand: &str) -> bool {
        self.scopes.iter().any(|scope| {
            scope
                .values()
                .any(|value| value.operand == operand && value.fiber_elem.is_some())
        })
    }

    pub(crate) fn bind(&mut self, name: impl Into<String>, value: Value) {
        let name = name.into();
        let _ = self.handler_value_captures.remove(&name);
        if let Some(scope) = self.scopes.last_mut() {
            drop(scope.insert(name, value));
        }
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<Value> {
        self.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }

    /// All local names currently bound across active lexical scopes.
    pub(crate) fn local_names(&self) -> impl Iterator<Item = &str> {
        self.scopes
            .iter()
            .flat_map(|s| s.keys().map(String::as_str))
    }

    /// Re-tag an already-bound name in the innermost scope that holds it. Used
    /// to record a channel's element type at the `send` that establishes it, so
    /// a later `recv` on the same binding unboxes to that type rather than to
    /// the uniform `i64` wire word ([CONCURRENCY-CHANNEL]).
    pub(crate) fn retag(&mut self, name: &str, retag: impl FnOnce(Value) -> Value) {
        if let Some(scope) = self.scopes.iter_mut().rev().find(|s| s.contains_key(name))
            && let Some(stored) = scope.remove(name)
        {
            drop(scope.insert(String::from(name), retag(stored)));
        }
    }

    /// Read a cell-backed variable: `load` its current value from the heap slot.
    /// `None` when `name` is not promoted to a cell (the caller falls back to a
    /// normal scope lookup).
    pub(crate) fn cell_read(&mut self, name: &str) -> Option<Value> {
        let slot = self.cell_slots.get(name).cloned()?;
        let ty = slot.pointee.as_str();
        let r = self.emit_reg(format!("load {ty}, {ty}* {}", slot.ptr));
        let value = slot.value(r);
        crate::arc::pin_cell_read(self, &value);
        Some(value)
    }

    /// The lambda `name` is bound to for inline application: this function's
    /// own beta-reduction cache first, then the file-scope bindings that
    /// outlive it ([`Codegen::file_lambdas`]).
    pub(crate) fn lambda_def(&self, name: &str) -> Option<&LambdaDef> {
        self.lambdas
            .get(name)
            .or_else(|| self.file_lambdas.get(name))
    }
}
