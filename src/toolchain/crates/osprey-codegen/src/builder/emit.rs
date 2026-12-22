//! Emitter emit.
use super::{escape_c_string, Codegen, DebugState, LType, Value, FRAME_POINTER_ATTRS};
use std::fmt::Write as _;

impl Codegen {
    /// SSA identity survives hoisted allocas; a line index does not.
    pub(crate) fn fix_instruction(
        &mut self,
        register: &str,
        before: &str,
        after: &str,
    ) -> crate::error::Result<()> {
        let prefix = format!("  {register} = ");
        let line = self
            .cur_lines
            .iter_mut()
            .find(|line| line.starts_with(&prefix))
            .ok_or_else(|| {
                crate::error::CodegenError::invalid("instruction fixup is outside its function")
            })?;
        if !line.contains(before) {
            return Err(crate::error::CodegenError::invalid(
                "instruction fixup does not match its allocation",
            ));
        }
        *line = line.replacen(before, after, 1);
        Ok(())
    }

    // ---- SSA + block naming (function-local) ----

    pub(crate) fn fresh_reg(&mut self) -> String {
        let r = format!("%r{}", self.reg_count);
        self.reg_count += 1;
        r
    }

    pub(crate) fn fresh_label(&mut self) -> String {
        let l = format!("L{}", self.label_count);
        self.label_count += 1;
        l
    }

    pub(crate) fn cur_block(&self) -> &str {
        &self.cur_block
    }

    pub(crate) fn emission_position(&self) -> usize {
        self.cur_lines.len()
    }

    // ---- emission ----

    pub(crate) fn emit(&mut self, line: impl Into<String>) {
        let mut line = line.into();
        if let Some(id) = self.debug.as_mut().and_then(DebugState::location_id) {
            write!(line, ", !dbg !{id}").unwrap_or_default();
        }
        self.cur_lines.push(format!("  {line}"));
    }

    /// Put `line` right before the first instruction of this function that holds
    /// `anchor`, for a call whose need is known only once the rest is lowered.
    /// A missing anchor is a compiler bug: `line` would silently go missing.
    pub(crate) fn emit_before(&mut self, anchor: &str, line: &str) -> crate::error::Result<()> {
        let found = self.cur_lines.iter().position(|old| old.contains(anchor));
        let at = found.ok_or_else(|| {
            crate::error::CodegenError::invalid(format!("no `{anchor}` to put `{line}` before"))
        })?;
        self.cur_lines.insert(at, format!("  {line}"));
        Ok(())
    }

    /// Emit `r = {rhs}` to a fresh SSA register and return `r` — the ubiquitous
    /// "name the result of one instruction" step (`zext …`, `icmp …`, `fneg …`).
    /// Open a diamond on `cond`: mint the two arm labels plus the join they
    /// both reach, and emit the branch between them. Answers
    /// `(true_arm, false_arm, join)`; the caller starts whichever arm it means
    /// to fill first. Minting labels apart from the `br` that names them is how
    /// a block ends up unterminated, so the two steps are one call.
    pub(crate) fn diamond(&mut self, cond: &str) -> (String, String, String) {
        let (taken, other, join) = (self.fresh_label(), self.fresh_label(), self.fresh_label());
        self.emit(format!("br i1 {cond}, label %{taken}, label %{other}"));
        (taken, other, join)
    }

    /// Like [`Self::diamond`], marking the taken (`true`) edge cold (`!prof`).
    pub(crate) fn cold_diamond(&mut self, cond: &str) -> (String, String, String) {
        let (taken, other, join) = (self.fresh_label(), self.fresh_label(), self.fresh_label());
        let prof = self.cold_branch_suffix();
        self.emit(format!(
            "br i1 {cond}, label %{taken}, label %{other}{prof}"
        ));
        (taken, other, join)
    }

    /// Open a guarded branch on `cond`: mint the guarded block's label, then
    /// the fall-through's, emit the branch, and make the guarded block current.
    /// Answers the fall-through label. The shared "branch into the work block,
    /// continue at the fall-through" step of guarded match arms, the
    /// unhandled-effect guard, guarded list writes and drive dispatch; as with
    /// [`Self::diamond`], minting labels apart from the `br` that names them is
    /// how a block ends up unterminated, so the steps are one call.
    pub(crate) fn open_guard(&mut self, cond: &str) -> String {
        let (taken, other) = (self.fresh_label(), self.fresh_label());
        self.emit(format!("br i1 {cond}, label %{taken}, label %{other}"));
        self.start_block(&taken);
        other
    }

    /// Like [`Self::open_guard`], marking the taken branch cold (`!prof !0`).
    pub(crate) fn open_cold_guard(&mut self, cond: &str) -> String {
        let (taken, other) = (self.fresh_label(), self.fresh_label());
        let prof = self.cold_branch_suffix();
        self.emit(format!(
            "br i1 {cond}, label %{taken}, label %{other}{prof}"
        ));
        self.start_block(&taken);
        other
    }

    pub(crate) fn emit_reg(&mut self, rhs: impl std::fmt::Display) -> String {
        let r = self.fresh_reg();
        self.emit(format!("{r} = {rhs}"));
        r
    }

    /// Start a new basic block and make it current (its label becomes the
    /// predecessor recorded for any `phi` that follows).
    pub(crate) fn start_block(&mut self, label: &str) {
        self.cur_lines.push(format!("{label}:"));
        self.cur_block = label.to_string();
    }

    /// Snapshot the current block label, then branch to `end` — the predecessor
    /// a `phi` at `end` reads back. Closes a one-arm path of a Result/match split.
    pub(crate) fn snapshot_to(&mut self, end: &str) -> String {
        let block = self.cur_block.clone();
        self.emit(format!("br label %{end}"));
        block
    }

    /// Whether a lowered call already declared the runtime function `symbol`.
    pub(crate) fn declares(&self, symbol: &str) -> bool {
        let call = format!("@{symbol}(");
        self.externs.iter().any(|decl| decl.contains(&call))
    }

    pub(crate) fn add_extern(&mut self, decl: impl Into<String>) {
        let decl = decl.into();
        if decl.contains("@__osprey_arith_last_site(") && self.abort_mod.arith_trace_file.is_some()
        {
            return;
        }
        let _ = self.externs.insert(decl);
    }

    pub(crate) fn remove_extern(&mut self, decl: &str) {
        let _ = self.externs.remove(decl);
    }

    /// Append a module-level global definition: closure cells, counter
    /// globals, the fiber-result table.
    pub(crate) fn add_global(&mut self, def: impl Into<String>) {
        self.globals.push(def.into());
    }

    /// The shared immortal handle for a nullary union variant with tag `tag`,
    /// interning it on first use. The `private global` bakes the exact
    /// `{ i64 meta, i32 rc, u32 size }` ARC header (`memory_arc.c`) ahead of a
    /// one-word `{ i64 tag }` body: rc = -1 makes every dup/drop a no-op, so
    /// the block is never freed and needs no registry slot. The returned
    /// operand is a constant `getelementptr`+`bitcast` to the body — not a
    /// `%`-register — so `arc::managed` treats it as borrowed and emits no
    /// retain/release around it, exactly the immortal contract. [GC-ARC-PERCEUS]
    pub(crate) fn nullary_singleton(&mut self, name: &str, tag: i64) -> String {
        if let Some(handle) = self.nullary_singletons.get(name) {
            return handle.clone();
        }
        // meta = KIND_RAW (a tag-only body has no managed children); rc = -1
        // (immortal); size = 8 (the lone i64 tag). Layout matches OspArcHdr so
        // arc_hdr(body) = body - 16 recovers these fields.
        let global = format!("@{name}.sgl");
        let ty = "{ i64, i32, i32, i64 }";
        self.globals.push(format!(
            "{global} = private global {ty} {{ i64 {raw}, i32 -1, i32 8, i64 {tag} }}, align 16",
            raw = crate::meta::KIND_RAW
        ));
        let handle = format!(
            "bitcast (i64* getelementptr inbounds ({ty}, {ty}* {global}, i64 0, i32 3) to i8*)"
        );
        drop(
            self.nullary_singletons
                .insert(name.to_string(), handle.clone()),
        );
        handle
    }

    /// Write the exact constant words to the existing fresh list allocation.
    pub(crate) fn copy_f64_list_constants(&mut self, data: &str, values: &[Value]) -> bool {
        const MIN_BULK_WORDS: usize = 32;
        if values.len() < MIN_BULK_WORDS || !values.iter().all(is_f64_immediate) {
            return false;
        }
        let name = format!("@.f64.list.{}", self.globals.len());
        let array = format!("[{} x double]", values.len());
        let words = values
            .iter()
            .map(|value| format!("double {}", value.operand))
            .collect::<Vec<_>>()
            .join(", ");
        self.add_global(format!(
            "{name} = private unnamed_addr constant {array} [{words}], align 8"
        ));
        self.add_extern("declare void @llvm.memcpy.p0i8.p0i8.i64(i8*, i8*, i64, i1)");
        let bytes = values.len() * 8;
        self.emit(format!("call void @llvm.memcpy.p0i8.p0i8.i64(i8* {data}, i8* bitcast ({array}* {name} to i8*), i64 {bytes}, i1 false)"));
        true
    }

    /// Intern a string literal as a private global and return an `i8*` pointing
    /// at its first byte. Literals containing embedded NUL bytes are copied
    /// into an `OSP_MEM_STRING` allocation so `osp_mem_string_length` preserves
    /// the full byte length ([PORT-STRING-NUL-CODEGEN], OF-15).
    pub(crate) fn string_constant(&mut self, text: &str) -> Value {
        let (escaped, len) = escape_c_string(text);
        let name = format!("@.str.{}", self.glob_count);
        self.glob_count += 1;
        self.globals.push(format!(
            "{name} = private unnamed_addr constant [{len} x i8] c\"{escaped}\""
        ));
        let reg = self.emit_reg(format!(
            "getelementptr [{len} x i8], [{len} x i8]* {name}, i64 0, i64 0"
        ));
        if text.contains('\0') {
            let byte_len = text.len().to_string();
            let owned = self.call(
                "i8*",
                "osp_string_from_bytes",
                "i8*, i64",
                &[&reg, &byte_len],
            );
            let value = Value::new(owned, LType::Str);
            crate::arc::own(self, &value);
            return value;
        }
        let _ = self.rodata_regs.insert(reg.clone());
        Value::new(reg, LType::Str)
    }

    /// Emit a `, !prof !N` cold-branch metadata suffix biasing the true edge
    /// (`abort` / `fault`) away from the hot path (`1 : 1048575`).
    pub(crate) fn cold_branch_suffix(&mut self) -> String {
        let id = if let Some(id) = self.abort_mod.cold_prof_id {
            id
        } else {
            let id = if let Some(debug) = self.debug.as_mut() {
                let id = debug.alloc_id();
                debug.dynamic.push((
                    id,
                    format!("!{id} = !{{!\"branch_weights\", i32 1, i32 1048575}}"),
                ));
                id
            } else {
                0
            };
            self.abort_mod.cold_prof_id = Some(id);
            id
        };
        format!(", !prof !{id}")
    }

    /// Assemble the final module text: header, externals, globals, functions.
    pub(crate) fn render(&self) -> String {
        let mut out = String::from("; Generated by osprey-rs (Rust LLVM-text backend)\n\n");
        if let Some(debug) = &self.debug {
            write!(out, "source_filename = \"{}\"\n\n", debug.source_filename())
                .unwrap_or_default();
        }
        for decl in &self.externs {
            out.push_str(decl);
            out.push('\n');
        }
        out.push('\n');
        for g in &self.globals {
            out.push_str(g);
            out.push('\n');
        }
        out.push('\n');
        out.push_str(&self.funcs.join("\n\n"));
        out.push('\n');
        if let Some(init) = self.cov_render_init() {
            out.push('\n');
            out.push_str(&init);
            out.push('\n');
        }
        out.push_str(FRAME_POINTER_ATTRS);
        out.push('\n');
        if let Some(debug) = &self.debug {
            out.push('\n');
            out.push_str(&debug.compile_units());
            out.push('\n');
            out.push_str(&debug.module_flags());
            out.push('\n');
            out.push_str(&debug.ident());
            out.push('\n');
            for line in debug.metadata_lines() {
                out.push_str(&line);
                out.push('\n');
            }
        } else if let Some(id) = self.abort_mod.cold_prof_id {
            out.push('\n');
            writeln!(out, "!{id} = !{{!\"branch_weights\", i32 1, i32 1048575}}")
                .unwrap_or_default();
        }
        out
    }
}

fn is_f64_immediate(value: &Value) -> bool {
    value.ty == LType::F64
        && value.result_inner.is_none()
        && (value.operand.parse::<f64>().is_ok_and(f64::is_finite)
            || value.operand.strip_prefix("0x").is_some_and(|bits| {
                bits.len() == 16 && bits.bytes().all(|byte| byte.is_ascii_hexdigit())
            }))
}
