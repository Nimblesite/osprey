//! Handler environments and shared cell capture.
use super::{
    free_idents, AstNode, BTreeSet, CellSlot, Codegen, Expr, HandlerArm, HashSet, Stmt, Value,
};

/// The free identifiers an arm's body closes over, minus the arm's own
/// parameters — the names that must be captured from the enclosing scope.
pub(super) fn arm_free_idents(arm: &HandlerArm) -> impl Iterator<Item = String> + '_ {
    let mut free = BTreeSet::new();
    free_idents(&arm.body, &mut free);
    free.into_iter().filter(|n| !arm.params.contains(n))
}

/// One binding shared by every arm of a single `handle` region, captured into
/// the region's environment.
pub(super) enum ArmCap {
    /// A handler-captured mutable: the env carries the heap cell's `i8*` pointer
    /// so arms `load`/`store` the same slot — handler-owned state. `ptr` is the
    /// cell pointer in the enclosing scope (a `{pointee}*` operand).
    Cell { name: String, cell: CellSlot },
    /// Any other free variable: captured by value, closure-style.
    Val { name: String, val: Value },
}

impl ArmCap {
    /// The env-slot LLVM type: a cell travels as its `i8*` pointer, a value as
    /// its own travelling type.
    fn slot_ty(&self) -> String {
        match self {
            ArmCap::Cell { .. } => "i8*".to_string(),
            ArmCap::Val { val, .. } => val.llvm_ty(),
        }
    }
}

/// Mutable locals that an effect handler arm captures from an enclosing scope —
/// the set promoted to shared heap cells so a plain `mut` becomes a reference
/// cell the handler owns (`get`/`set` arms and the outer scope share one slot).
/// `cell_vars = {mutable bindings} ∩ {names a handler arm references freely}`.
/// Implements [EFFECTS-HANDLER-STATE].
pub(crate) fn captured_mut_vars(body: &Expr) -> HashSet<String> {
    captured_muts_from(vec![AstNode::Expression(body)])
}

/// As [`captured_mut_vars`] but over the trailing top-level statements that
/// synthesize `main` when there is no user `main`.
pub(crate) fn captured_mut_vars_in_stmts(stmts: &[&Stmt]) -> HashSet<String> {
    captured_muts_from(stmts.iter().map(|s| AstNode::Statement(s)).collect())
}

fn captured_muts_from(roots: Vec<AstNode<'_>>) -> HashSet<String> {
    let mut muts = BTreeSet::new();
    collect_muts(roots.clone(), &mut muts);
    if muts.is_empty() {
        return HashSet::new();
    }
    let mut captured = BTreeSet::new();
    scan_nodes(roots, &mut muts, &mut captured);
    muts.intersection(&captured).cloned().collect()
}

/// Linear iterative pre-pass: when a function has no `mut` bindings or
/// assignments, `captured_mut_vars` is empty without running nested
/// `free_names` walks over deep multi-shot lambda chains ([MULTI-HANDLE-MANY]).
fn collect_muts(mut pending: Vec<AstNode<'_>>, muts: &mut BTreeSet<String>) {
    while let Some(node) = pending.pop() {
        match node {
            AstNode::Expression(Expr::TypeApply { .. }) => {}
            AstNode::Expression(_) => node.for_each_child(|child| pending.push(child)),
            AstNode::Statement(s) => push_stmt_mut(s, muts, &mut pending),
        }
    }
}

fn push_stmt_mut<'a>(s: &'a Stmt, muts: &mut BTreeSet<String>, pending: &mut Vec<AstNode<'a>>) {
    match s {
        Stmt::Let {
            name,
            value,
            mutable,
            ..
        } => {
            if *mutable {
                let _ = muts.insert(name.clone());
            }
            pending.push(AstNode::Expression(value));
        }
        Stmt::Assignment { name, value, .. } => {
            let _ = muts.insert(name.clone());
            pending.push(AstNode::Expression(value));
        }
        Stmt::Expr { value, .. } => pending.push(AstNode::Expression(value)),
        _ => {}
    }
}

// Capture rules stay local; structural child enumeration is shared with the
// other AST passes so new expression variants have one traversal table.
fn scan_nodes(
    mut pending: Vec<AstNode<'_>>,
    muts: &mut BTreeSet<String>,
    captured: &mut BTreeSet<String>,
) {
    while let Some(node) = pending.pop() {
        match node {
            AstNode::Statement(s) => push_stmt_mut(s, muts, &mut pending),
            AstNode::Expression(e) => {
                record_captures(e, captured);
                if !matches!(e, Expr::TypeApply { .. }) {
                    node.for_each_child(|child| pending.push(child));
                }
            }
        }
    }
}

fn record_captures(e: &Expr, captured: &mut BTreeSet<String>) {
    match e {
        Expr::Handler { arms, finally, .. } => {
            for arm in arms {
                captured.extend(arm_free_idents(arm));
            }
            if let Some(cleanup) = finally {
                free_idents(cleanup, captured);
            }
        }
        Expr::Lambda {
            parameters, body, ..
        } => {
            captured.extend(crate::closure::free_names(parameters, body));
        }
        _ => {}
    }
}

/// The bindings every arm of this region captures, in stable (sorted) order: a
/// handler-captured mutable becomes a shared [`ArmCap::Cell`]; any other bound
/// free variable is captured by value. Names that resolve to nothing in scope
/// (top-level functions, constructors) need no capture — the arm resolves them
/// directly.
pub(super) fn arms_free_idents(arms: &[HandlerArm]) -> BTreeSet<String> {
    arms.iter().flat_map(arm_free_idents).collect()
}

pub(super) fn capture_list(cg: &Codegen, arms: &[HandlerArm]) -> Vec<ArmCap> {
    caps_from_names(cg, arms_free_idents(arms))
}

pub(super) fn capture_list_resuming(
    cg: &Codegen,
    arms: &[HandlerArm],
    body: &Expr,
    return_clause: Option<&Expr>,
) -> Vec<ArmCap> {
    let mut names = arms_free_idents(arms);
    free_idents(body, &mut names);
    if let Some(clause) = return_clause {
        free_idents(clause, &mut names);
    }
    caps_from_names(cg, names)
}

pub(super) fn caps_from_names(cg: &Codegen, mut names: BTreeSet<String>) -> Vec<ArmCap> {
    // An arm applying an inline lambda needs that lambda's environment too.
    names.extend(crate::closure::reach(cg, &names));
    names
        .into_iter()
        .filter_map(|name| {
            if let Some(slot) = cg.cell_slots.get(&name) {
                Some(ArmCap::Cell {
                    name,
                    cell: slot.clone(),
                })
            } else {
                cg.lookup(&name).map(|val| ArmCap::Val { name, val })
            }
        })
        .collect()
}

pub(super) struct ValueEnv {
    pub(super) pointer: String,
    unwind_slot: Option<String>,
}

impl ValueEnv {
    pub(super) fn release(&self, cg: &mut Codegen) {
        if let Some(slot) = &self.unwind_slot {
            cg.emit(format!("store i8* null, i8** {slot}"));
        }
        if self.pointer != "null" {
            crate::arc::release_operand(cg, &self.pointer);
        }
    }
}

/// Allocate the region's environment cell and store each capture into it,
/// returning its `i8*` handle. A capture-free region uses a
/// `null` env (the arms ignore it). A `lending` env holds its captures without
/// owning them: they outlive the region, which releases the env at its end
/// [MEM-OWNERSHIP-STATIC-CLOSURES].
/// `entered` puts the abort record's words after the captures, for the arms
/// that can abort ([`super::arm_scope`]).
pub(super) fn build_env(
    cg: &mut Codegen,
    caps: &[ArmCap],
    lending: bool,
    entered: Option<&super::arm_scope::Entered>,
) -> ValueEnv {
    if caps.is_empty() && entered.is_none() {
        return ValueEnv {
            pointer: "null".into(),
            unwind_slot: None,
        };
    }
    let env_ty = env_type(caps, entered.is_some());
    // Layout word: cell captures are `i8*` pointers to heap mut-cells, value
    // captures mark themselves by slot type ([`crate::meta`]); a lent pointer
    // is one the drop walk leaves alone.
    let mut mf: Vec<_> = caps
        .iter()
        .map(|c| crate::closure::capture_meta(&c.slot_ty(), lending))
        .collect();
    let words = entered.map(super::arm_scope::Entered::slots);
    // Neither word is a heap value: the first points into a stack frame.
    mf.extend(
        words
            .iter()
            .flatten()
            .map(|(ty, _)| crate::closure::capture_meta(ty, true)),
    );
    let meta = cg.struct_meta(&mf);
    let cell = cg.malloc_struct(&env_ty, meta);
    for (i, c) in caps.iter().enumerate() {
        let slot_ty = c.slot_ty();
        let p = cg.emit_reg(format!(
            "getelementptr {env_ty}, {env_ty}* {cell}, i32 0, i32 {i}"
        ));
        let operand = store_operand(cg, c);
        // The env's drop mask releases each captured pointer it owns [GC-ARC-PERCEUS].
        if !lending {
            crate::arc::dup_store(cg, &slot_ty, &operand);
        }
        cg.emit(format!("store {slot_ty} {operand}, {slot_ty}* {p}"));
    }
    for (i, (ty, word)) in words.into_iter().flatten().enumerate() {
        let index = caps.len() + i;
        let p = cg.emit_reg(format!(
            "getelementptr {env_ty}, {env_ty}* {cell}, i32 0, i32 {index}"
        ));
        cg.emit(format!("store {ty} {word}, {ty}* {p}"));
    }
    let pointer = cg.emit_reg(format!("bitcast {env_ty}* {cell} to i8*"));
    let unwind_slot =
        (!crate::arc::is_gc_mode() && crate::arc::program_has_control(cg)).then(|| {
            let slot = cg.hoist_arc_slot();
            cg.emit(format!("store i8* {pointer}, i8** {slot}"));
            slot
        });
    ValueEnv {
        pointer,
        unwind_slot,
    }
}

/// The environment's struct: the captures, then the two words of an arm's own
/// scope when `scoped`. Empty when it holds nothing.
pub(super) fn env_type(caps: &[ArmCap], scoped: bool) -> String {
    let mut slots: Vec<String> = caps.iter().map(ArmCap::slot_ty).collect();
    if scoped {
        slots.extend(["i8*", "i64"].map(str::to_owned));
    }
    if slots.is_empty() {
        return String::new();
    }
    format!("{{ {} }}", slots.join(", "))
}

/// The operand stored into the env slot for a capture: a cell's `i8*` pointer
/// (the heap slot, shared so arms mutate the same location), or a value's
/// operand.
pub(super) fn store_operand(cg: &mut Codegen, c: &ArmCap) -> String {
    match c {
        ArmCap::Cell { cell, .. } => {
            let ty = cell.pointee.as_str();
            let ptr = &cell.ptr;
            cg.emit_reg(format!("bitcast {ty}* {ptr} to i8*"))
        }
        ArmCap::Val { val, .. } => val.operand.clone(),
    }
}

/// Allocate a coroutine handler env with slot 0 holding the host's opaque
/// `OspAbortCtx*` so body, drive, arm, and `return_clause` propagate aborts cleanly.
pub(super) fn build_resuming_env(cg: &mut Codegen, caps: &[ArmCap]) -> (String, String) {
    let mut tys = vec![String::from("i8*")];
    tys.extend(caps.iter().map(ArmCap::slot_ty));
    let env_ty = format!("{{ {} }}", tys.join(", "));
    let mut mf = vec![crate::meta::MetaField::PtrOpaque];
    mf.extend(
        caps.iter()
            .map(|c| crate::closure::capture_meta(&c.slot_ty(), false)),
    );
    let meta = cg.struct_meta(&mf);
    let cell = cg.malloc_struct(&env_ty, meta);
    let ctx = super::abort_ctx::ctx_ptr(cg);
    let p0 = cg.emit_reg(format!(
        "getelementptr {env_ty}, {env_ty}* {cell}, i32 0, i32 0"
    ));
    cg.emit(format!("store i8* {ctx}, i8** {p0}"));
    for (i, c) in caps.iter().enumerate() {
        let slot = i + 1;
        let slot_ty = c.slot_ty();
        let p = cg.emit_reg(format!(
            "getelementptr {env_ty}, {env_ty}* {cell}, i32 0, i32 {slot}"
        ));
        let operand = store_operand(cg, c);
        crate::arc::dup_store(cg, &slot_ty, &operand);
        cg.emit(format!("store {slot_ty} {operand}, {slot_ty}* {p}"));
    }
    let env = cg.emit_reg(format!("bitcast {env_ty}* {cell} to i8*"));
    (env, env_ty)
}

pub(super) fn reload_resuming_env(cg: &mut Codegen, caps: &[ArmCap], env_ty: &str) {
    cg.abort.set_env(!super::abort_ctx::is_wasm(cg));
    if caps.is_empty() {
        return;
    }
    let env = cg.emit_reg(format!("bitcast i8* %__env to {env_ty}*"));
    for (i, c) in caps.iter().enumerate() {
        let slot = i + 1;
        let slot_ty = c.slot_ty();
        let p = cg.emit_reg(format!(
            "getelementptr {env_ty}, {env_ty}* {env}, i32 0, i32 {slot}"
        ));
        let loaded = cg.emit_reg(format!("load {slot_ty}, {slot_ty}* {p}"));
        bind_capture(cg, c, loaded);
    }
}

/// Inside an arm function: cast `%__env` back to the region's struct and rebuild
/// each capture — a [`ArmCap::Cell`] as a live cell slot (so reads `load` and
/// reassignments `store` the shared heap location), a value by binding its
/// reloaded register.
pub(super) fn reload_env(cg: &mut Codegen, caps: &[ArmCap], env_ty: &str) {
    if caps.is_empty() {
        return;
    }
    let env = cg.emit_reg(format!("bitcast i8* %__env to {env_ty}*"));
    for (i, c) in caps.iter().enumerate() {
        let slot_ty = c.slot_ty();
        let p = cg.emit_reg(format!(
            "getelementptr {env_ty}, {env_ty}* {env}, i32 0, i32 {i}"
        ));
        let loaded = cg.emit_reg(format!("load {slot_ty}, {slot_ty}* {p}"));
        bind_capture(cg, c, loaded);
    }
}

fn bind_capture(cg: &mut Codegen, c: &ArmCap, loaded: String) {
    match c {
        ArmCap::Cell { name, cell } => bind_cell_capture(cg, name, cell, &loaded),
        ArmCap::Val { name, val } => {
            // Quarantine lost cell identity: an SSA rebind of this capture
            // silently discards writes. Local shadows replace this marker.
            let mut v = val.clone();
            v.operand = loaded;
            cg.emit_debug_local(name, &v);
            cg.bind(name.clone(), v);
            let _ = cg.handler_value_captures.insert(name.clone());
        }
    }
}

fn bind_cell_capture(cg: &mut Codegen, name: &str, cell: &CellSlot, loaded: &str) {
    let ptr = cg.emit_reg(format!("bitcast i8* {loaded} to {}*", cell.pointee));
    cg.bind_cell(
        name,
        CellSlot {
            ptr,
            ..cell.clone()
        },
        false,
    );
}
