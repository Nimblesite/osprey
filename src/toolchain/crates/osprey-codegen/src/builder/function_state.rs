//! Emitter function state.
use super::{Codegen, CodegenError, LType, Position, Result, SavedFn, MAX_OPERATION_IDS};

/// The entry point the platform's loader calls, the one symbol an executable
/// must export.
const ENTRY: &str = "main";

/// Which functions a module exposes to the linker [CODEGEN-LINKAGE].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Linkage {
    /// Every function is external, because the host calls into the module by
    /// name: the iOS, Android and Python C ABI, and the wasm web exports.
    #[default]
    Library,
    /// Only the entry point is external. Nothing outside an executable calls
    /// its other functions, so LLVM may drop a helper once it is inlined
    /// everywhere and specialise the rest.
    Executable,
}

impl Codegen {
    /// Whether nothing outside the module calls its functions by name.
    pub(crate) fn only_entry_is_external(&self) -> bool {
        matches!(self.linkage, Linkage::Executable)
    }

    /// Whether `effect.operation` is a declared `control abort` operation
    /// (including sealed `Arith`), lowered via `OspAbortCtx` with no coroutine.
    pub(crate) fn is_abort_op(&self, effect: &str, operation: &str) -> bool {
        let base = osprey_ast::effect_name::base(effect);
        self.operations.mode_of(base, operation).is_control()
            && self.operations.multiplicity_of(base, operation) == osprey_ast::Multiplicity::Abort
    }

    /// Whether `effect.operation` is a suspending `control` (`once`) operation
    /// that captures a coroutine continuation.
    pub(crate) fn is_suspending_control_op(&self, effect: &str, operation: &str) -> bool {
        let base = osprey_ast::effect_name::base(effect);
        self.operations.mode_of(base, operation).is_control()
            && self.operations.multiplicity_of(base, operation) != osprey_ast::Multiplicity::Abort
    }
}

impl Linkage {
    /// The linkage keyword `define` takes for `name`, with its trailing space.
    fn keyword(self, name: &str) -> &'static str {
        if name.ends_with("$osp") {
            return "internal ";
        }
        match self {
            Linkage::Executable if name != ENTRY => "internal ",
            _ => "",
        }
    }
}

impl Codegen {
    /// Lower `emit` where the value it gives is `discarded` or is used.
    pub(crate) fn discarding<T>(
        &mut self,
        discarded: bool,
        emit: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = std::mem::replace(&mut self.value_discarded, discarded);
        let lowered = emit(self);
        self.value_discarded = outer;
        lowered
    }

    /// A fresh, module-unique handler-function id.
    pub(crate) fn next_handler_id(&mut self) -> usize {
        let id = self.handler_count;
        self.handler_count += 1;
        id
    }

    /// The operation id `(effect_key, operation)` is interned to, allocating
    /// the next dense id on first sight. Errors once the runtime's evidence
    /// table (`OSP_MAX_OPERATION_IDS` in `effects_runtime.h`) would overflow.
    pub(crate) fn operation_id(&mut self, effect_key: &str, operation: &str) -> Result<u32> {
        let key = (effect_key.to_string(), operation.to_string());
        if let Some(id) = self.operation_ids.get(&key) {
            return Ok(*id);
        }
        let id = u32::try_from(self.operation_ids.len()).unwrap_or(u32::MAX);
        if id >= MAX_OPERATION_IDS {
            return Err(CodegenError::invalid(format!(
                "program performs more than {MAX_OPERATION_IDS} distinct effect operations"
            )));
        }
        let _ = self.operation_ids.insert(key, id);
        Ok(id)
    }

    /// A fresh id for an environment alias. Advanced only by environment
    /// capture, so a Default/ML twin pair numbers alike [FLAVOR-IR-EQUIV].
    pub(crate) fn next_env_id(&mut self) -> usize {
        let id = self.env_count;
        self.env_count += 1;
        id
    }

    /// A fresh, module-unique id for a lifted lambda's function name.
    pub(crate) fn next_lambda_id(&mut self) -> usize {
        let id = self.lambda_count;
        self.lambda_count += 1;
        id
    }

    /// The kernel lowering this module compiles under [GPU-KERNEL-EXTRACT].
    pub(crate) fn gpu_kernels(&self) -> crate::gpu_kernel::GpuKernelMode {
        self.gpu_kernels
    }

    /// A fresh id naming an extracted GPU kernel. Advanced ONLY by extraction,
    /// so it is a pure function of AST walk order and a Default/ML twin pair
    /// numbers its kernels identically [FLAVOR-IR-EQUIV].
    pub(crate) fn next_kernel_id(&mut self) -> usize {
        let id = self.kernel_count;
        self.kernel_count += 1;
        id
    }

    /// A fresh id naming an emitted instantiation of a recursive generic
    /// function. Advanced only by specialisation, so it is a pure function of
    /// AST walk order and a Default/ML twin pair numbers alike [FLAVOR-IR-EQUIV].
    pub(crate) fn next_monofn_id(&mut self) -> usize {
        let id = self.monofn_count;
        self.monofn_count += 1;
        id
    }

    /// Start a lifted source body with its own captured mutable locals.
    pub(crate) fn enter_nested_body(&mut self, body: &osprey_ast::Expr) -> SavedFn {
        let saved = self.enter_nested_fn();
        self.cell_vars = crate::effects::captured_mut_vars(body);
        saved
    }

    /// Suspend the in-progress function and start a fresh one (a handler function
    /// emitted while lowering its enclosing `handle`). Returns the saved state to
    /// hand back to [`Codegen::exit_nested_fn`]. The new function gets its own
    /// SSA/label counters and an isolated scope stack (handlers capture nothing).
    pub(crate) fn enter_nested_fn(&mut self) -> SavedFn {
        self.ownership.enter_nested();
        let saved = SavedFn {
            expression_type: self.expression_type.take(),
            value_discarded: std::mem::take(&mut self.value_discarded),
            lines: std::mem::take(&mut self.cur_lines),
            block: std::mem::replace(&mut self.cur_block, String::from("entry")),
            regs: self.reg_count,
            labels: self.label_count,
            scopes: std::mem::take(&mut self.scopes),
            expected_lambda: self.expected_lambda.take(),
            scope_ids: std::mem::take(&mut self.scope_ids),
            iter_stages: std::mem::take(&mut self.iter_stages),
            cell_vars: std::mem::take(&mut self.cell_vars),
            cell_slots: std::mem::take(&mut self.cell_slots),
            handler_value_captures: std::mem::take(&mut self.handler_value_captures),
            resume_ctx: self.resume_ctx.take(),
            local_try: self.local_try.take(),
            abort: std::mem::take(&mut self.abort),
            arc: std::mem::replace(&mut self.arc, crate::arc::ArcLedger::new()),
            arc_slot_count: self.arc_slot_count,
            open_loops: std::mem::take(&mut self.open_loops),
            tail: std::mem::take(&mut self.tail),
            inline_lambdas: std::mem::take(&mut self.inline_lambdas),
            rodata_regs: std::mem::take(&mut self.rodata_regs),
            debug_scope: self.debug.as_ref().and_then(|d| d.current_scope),
            debug_function: self.debug.as_ref().and_then(|d| d.current_function),
            debug_position: self.debug.as_ref().and_then(|d| d.current_position),
            debug_retained_nodes: self.debug.as_ref().and_then(|d| d.current_retained_nodes),
            debug_local_ids: self
                .debug
                .as_ref()
                .map_or_default(|d| d.current_local_ids.clone()),
        };
        if let Some(debug) = self.debug.as_mut() {
            debug.clear_function();
        }
        self.reg_count = 0;
        self.label_count = 0;
        self.cur_lines = vec!["entry:".to_string()];
        self.push_scope();
        self.arc_slot_count = 0;
        saved
    }

    /// Finish the nested function (append it) and resume the suspended one.
    pub(crate) fn exit_nested_fn(
        &mut self,
        saved: SavedFn,
        ret: &str,
        name: &str,
        params: &[(LType, String)],
    ) {
        self.finish_function(ret, name, params);
        self.ownership.leave_nested(name);
        self.restore_function(saved);
    }

    pub(crate) fn exit_c_callback(
        &mut self,
        saved: SavedFn,
        ret: (&str, LType),
        name: &str,
        params: &[(LType, String)],
    ) {
        let signature = format!("{}{}", self.c_scalar_extension(ret.1), ret.0);
        self.finish_function_with_abi(&signature, name, params, true);
        self.ownership.leave_nested(name);
        self.restore_function(saved);
    }

    fn restore_function(&mut self, saved: SavedFn) {
        self.expression_type = saved.expression_type;
        self.value_discarded = saved.value_discarded;
        self.cur_lines = saved.lines;
        self.cur_block = saved.block;
        self.reg_count = saved.regs;
        self.label_count = saved.labels;
        self.scopes = saved.scopes;
        self.scope_ids = saved.scope_ids;
        self.expected_lambda = saved.expected_lambda;
        self.iter_stages = saved.iter_stages;
        self.cell_vars = saved.cell_vars;
        self.cell_slots = saved.cell_slots;
        self.handler_value_captures = saved.handler_value_captures;
        self.resume_ctx = saved.resume_ctx;
        self.local_try = saved.local_try;
        self.abort = saved.abort;
        self.arc = saved.arc;
        self.arc_slot_count = saved.arc_slot_count;
        self.open_loops = saved.open_loops;
        self.tail = saved.tail;
        self.inline_lambdas = saved.inline_lambdas;
        self.rodata_regs = saved.rodata_regs;
        if let Some(debug) = self.debug.as_mut() {
            debug.current_scope = saved.debug_scope;
            debug.current_function = saved.debug_function;
            debug.current_position = saved.debug_position;
            debug.current_retained_nodes = saved.debug_retained_nodes;
            debug.current_local_ids = saved.debug_local_ids;
        }
    }

    // ---- function framing ----

    /// Reset per-function state and open a fresh `entry` block + scope.
    /// Lower part of top-level source function `name` — its own body, or a
    /// generic body inlined elsewhere — so its position-keyed inferred types
    /// resolve to that function's copy (`osprey_types` `SiteTable`), then
    /// restore the enclosing function. What the ownership check reports while
    /// lowering it names `name`, not the caller it is inlined into
    /// [MEM-OWNERSHIP-STATIC].
    pub(crate) fn within_source_function<R>(
        &mut self,
        name: &str,
        lower: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let enclosing = self.source_function.replace(name.to_owned());
        let reporting = std::mem::replace(&mut self.ownership.function, name.to_owned());
        let result = lower(self);
        self.source_function = enclosing;
        self.ownership.function = reporting;
        result
    }

    pub(crate) fn begin_function(&mut self, name: &str, position: Option<Position>) {
        name.clone_into(&mut self.ownership.function);
        self.ownership.position = position;
        self.reg_count = 0;
        self.label_count = 0;
        self.cur_lines.clear();
        self.cur_block = String::from("entry");
        self.fn_ptr_locals.clear();
        self.fn_value_types.clear();
        // The beta-reduction cache is per-function too: a stale entry from an
        // earlier function must not hijack a same-named local here.
        self.lambdas.clear();
        self.inline_lambdas.clear();
        self.lambda_envs.clear();
        self.iter_stages.clear();
        // Cell-promotion is per-function; `lower` repopulates `cell_vars` from
        // this function's body before lowering it.
        self.cell_vars.clear();
        self.cell_slots.clear();
        self.handler_value_captures.clear();
        self.resume_ctx = None;
        self.local_try = None;
        self.abort = crate::effects::AbortFnState::default();
        self.arc = crate::arc::ArcLedger::new();
        self.arc_slot_count = 0;
        self.open_loops.clear();
        self.tail = crate::tco::TailState::default();
        // Register names restart here, so a previous function's rodata
        // registers would otherwise alias this one's heap values and silently
        // elide their dup/drop [GC-ARC-PERCEUS].
        self.rodata_regs.clear();
        crate::arc::forget_aliases(self);
        self.push_scope();
        self.cur_lines.push("entry:".to_string());
        if let Some(debug) = self.debug.as_mut() {
            let _ = debug.begin_function(name, position);
        }
    }

    /// Open a debug scope for a nested function whose body is user-written code.
    ///
    /// [`enter_nested_fn`](Self::enter_nested_fn) clears the debug scope, and for
    /// the synthetic trampolines (suspend, drive, fn-value forwarders) that is
    /// what we want — a `DISubprogram` there would surface compiler-invented
    /// frames the author never wrote. A handler arm is the opposite case: its
    /// body is source someone can set a breakpoint in. Without a scope,
    /// `location_id` returns `None` for every instruction in it, so the arm's
    /// lines never reach the line table and a breakpoint there can never bind —
    /// the arm runs but the debugger sails past it. [DEBUGGER-DBG-DECLARE]
    pub(crate) fn begin_nested_debug(&mut self, name: &str, position: Option<Position>) {
        if let Some(debug) = self.debug.as_mut() {
            let _ = debug.begin_function(name, position);
        }
    }

    /// Render the in-progress function and append it to the module. `ret` is the
    /// already-rendered LLVM return type (`i64`, `{ i1, i8 }*`, …).
    /// Keep the function just finished out of line, off the hot path, and
    /// preserving caller registers (`preserve_mostcc`) so hot arithmetic loops
    /// do not spill callee-saved registers around cold fault calls.
    pub(crate) fn mark_last_function_cold(&mut self) {
        if let Some(function) = self.funcs.last_mut() {
            let with_cc = if function.starts_with("define internal ") {
                function.replacen("define internal ", "define internal preserve_mostcc ", 1)
            } else {
                function.replacen("define ", "define preserve_mostcc ", 1)
            };
            *function = with_cc.replacen(" #0", " cold noinline #0", 1);
        }
    }

    /// Take the in-progress function's emitted IR lines during function close.
    pub(crate) fn take_cur_lines(&mut self) -> Vec<String> {
        std::mem::take(&mut self.cur_lines)
    }

    pub(crate) fn finish_function(&mut self, ret: &str, name: &str, params: &[(LType, String)]) {
        self.finish_function_with_abi(ret, name, params, false);
    }

    fn finish_function_with_abi(
        &mut self,
        ret: &str,
        name: &str,
        params: &[(LType, String)],
        c_boundary: bool,
    ) {
        let (lines, prepend_ctx, append_swift_err, actual_ret) =
            crate::effects::finish_function_abort(self, ret, c_boundary);
        self.cur_lines = crate::arc::instrument_unwind(self, self.arc_slot_count, lines);
        let mut rendered: Vec<String> = Vec::with_capacity(
            params.len() + usize::from(prepend_ctx) + usize::from(append_swift_err),
        );
        if prepend_ctx {
            rendered.push(String::from("i8* %__ctx"));
        }
        rendered.extend(params.iter().map(|(ty, n)| {
            let extension = if c_boundary {
                self.c_scalar_extension(*ty)
            } else {
                ""
            };
            format!("{ty} {extension}%{n}")
        }));
        if append_swift_err {
            rendered.push(String::from("i8** swifterror %__arith_err"));
        }
        let param_list = rendered.join(", ");
        let body = std::mem::take(&mut self.cur_lines).join("\n");
        let dbg = self
            .debug
            .as_ref()
            .and_then(|d| d.current_function)
            .map_or_else(String::new, |id| format!(" !dbg !{id}"));
        self.funcs.push(format!(
            "define {}{actual_ret} @{name}({param_list}) #0{dbg} {{\n{body}\n}}",
            self.linkage.keyword(name)
        ));
        self.pop_scope();
        if let Some(debug) = self.debug.as_mut() {
            debug.finish_function();
            debug.clear_function();
        }
    }
}
