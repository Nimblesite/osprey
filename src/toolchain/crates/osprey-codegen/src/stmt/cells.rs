//! Initialization and mutation of shared cells and module storage.
use super::{fn_result_type, Codegen, CodegenError, Expr, LType, Result, Value};
use crate::expr::gen_expr;

/// Declare a handler-captured plain-value `mut` as a heap cell. Result-backed
/// cells require a discriminant-bearing slot and are rejected instead of being
/// silently unwrapped.
pub(super) fn gen_cell_define(
    cg: &mut Codegen,
    name: &str,
    value: &Expr,
    position: Option<osprey_ast::Position>,
) -> Result<()> {
    // The cell is typed storage every arm reads through its declared type, so
    // a list literal is settled into a runtime list before it is stored
    // [TYPE-LIST]; the flat literal layout must never escape into it.
    let pure_rhs = !crate::arc::expr_may_mutate(cg, value);
    let v = crate::arc::with_elided_cell_pin(cg, pure_rhs, |cg| gen_expr(cg, value))?;
    let v = crate::listlit::escaping(cg, v);
    let mut v = super::bindings::fit_binding(cg, name, position, v)?;
    // Every arm that stores into the cell gave its type a part: the value it
    // starts with can be a `None` that says nothing of a later `Some`.
    if let Some(ty) = cg
        .prog
        .let_type_named(cg.source_function.as_deref(), name, position)
        .cloned()
    {
        v.fill_type(&cg.prog, ty);
    }
    if v.result_inner.is_some() {
        return Err(CodegenError::invalid(
            "mutable Result state must be handled before storage",
        ));
    }
    let fn_ty = fn_result_type(cg, value);
    let pointee = v.ty;
    let ty = pointee.as_str();
    let meta = cg.struct_meta(&[crate::meta::MetaField::of_lty(pointee)]);
    let cell = cg.malloc_struct(&format!("{{ {ty} }}"), meta);
    let ptr = cg.emit_reg(format!(
        "getelementptr {{ {ty} }}, {{ {ty} }}* {cell}, i32 0, i32 0"
    ));
    // The cell holds its own reference to the stored value [GC-ARC-PERCEUS].
    crate::arc::store_owned(cg, ty, &v.operand);
    cg.emit(format!("store {ty} {}, {ty}* {ptr}", v.operand));
    // The cell itself is a heap allocation owned by the region that declared
    // the `mut`. A handler env capturing it only DUPs it (`build_env`), so
    // without this the cell outlives every region and leaks — one per captured
    // `mut`. [GC-ARC-PERCEUS].
    let handle = if ty == "i8*" {
        ptr.clone()
    } else {
        cg.emit_reg(format!("bitcast {ty}* {ptr} to i8*"))
    };
    crate::arc::own_beyond_stmt(cg, &Value::new(handle, LType::Ptr));
    cg.forget_binding(name);
    cg.bind_cell(
        name,
        crate::builder::CellSlot {
            ptr,
            pointee,
            osp_ty: v.osp_ty,
            inferred_type: v.inferred_type,
            reified: v.reified,
        },
        true,
    );
    if let Some(ty) = fn_ty {
        cg.bind_fn_local(name, ty);
    }
    Ok(())
}

/// Reassign a cell-backed `mut`: the checker requires the exact plain cell type,
/// then codegen coerces only within that representation and stores it.
pub(super) fn gen_cell_store(cg: &mut Codegen, name: &str, value: &Expr) -> Result<()> {
    let Some(slot) = cg.cell_slots.get(name).cloned() else {
        return Err(CodegenError::unsupported(
            "reassignment of an unpromoted cell",
        ));
    };
    let pure_rhs = !crate::arc::expr_may_mutate(cg, value);
    let v = crate::arc::with_elided_cell_pin(cg, pure_rhs, |cg| gen_expr(cg, value))?;
    let v = crate::listlit::escaping(cg, v);
    let declared = slot.inferred_type.as_ref();
    let v = match declared.filter(|ty| !osprey_types::has_type_var(ty)) {
        // A list or an option of `any` holds boxes at every depth, as the value
        // the cell was declared with does [TYPE-ANY-INSIDE].
        Some(ty) => {
            let slot = crate::builder::ParamSig::of(&cg.prog, ty);
            crate::cast::coerce_semantic_param(cg, v, &slot)?
        }
        None => crate::cast::coerce_to(cg, v, slot.pointee)?,
    };
    let ty = slot.pointee.as_str();
    // Rebind order: dup the incoming value BEFORE dropping the old one, so a
    // self-assignment never frees the value it stores [GC-ARC-PERCEUS].
    crate::arc::store_owned(cg, ty, &v.operand);
    if slot.pointee.is_managed_ptr() {
        let old = cg.emit_reg(format!("load {ty}, {ty}* {}", slot.ptr));
        crate::arc::release_operand(cg, &old);
    }
    cg.emit(format!("store {ty} {}, {ty}* {}", v.operand, slot.ptr));
    Ok(())
}

/// Reassign a file-scope binding through its module global. The checker allows
/// the write only inside a handler arm, which is exactly where the enclosing
/// frame is out of reach.
pub(super) fn gen_global_store(cg: &mut Codegen, name: &str, value: &Expr) -> Result<()> {
    let pure_rhs = !crate::arc::expr_may_mutate(cg, value);
    let v = crate::arc::with_elided_cell_pin(cg, pure_rhs, |cg| gen_expr(cg, value))?;
    crate::globals::assign(cg, name, v)
}

#[cfg(test)]
mod tests {
    use osprey_ast::{Expr, Position, Program, Stmt};

    fn force_shared_let_positions(stmts: &mut [Stmt], shared: Position) {
        for stmt in stmts {
            match stmt {
                Stmt::Function { body, .. } | Stmt::Expr { value: body, .. } => {
                    force_shared_expr(body, shared);
                }
                Stmt::Let {
                    position, value, ..
                } => {
                    *position = Some(shared);
                    force_shared_expr(value, shared);
                }
                Stmt::Assignment { value, .. } => force_shared_expr(value, shared),
                _ => {}
            }
        }
    }

    fn force_shared_expr(expr: &mut Expr, shared: Position) {
        match expr {
            Expr::Block {
                statements, value, ..
            } => {
                force_shared_let_positions(statements, shared);
                if let Some(tail) = value {
                    force_shared_expr(tail, shared);
                }
            }
            Expr::Handler { arms, body, .. } => {
                for arm in arms {
                    force_shared_expr(&mut arm.body, shared);
                }
                force_shared_expr(body, shared);
            }
            _ => {}
        }
    }

    /// Two `let` bindings in one function that share a synthetic source position
    /// (e.g. a mutable list cell and an inner `int` binding inside its handler arm)
    /// must keep distinct types so the cell stays a pointer-tracked `{ i8* }`
    /// and never degrades to `ptrtoint`/`i64` with an immediate ARC UAF (#662).
    #[test]
    fn shared_synthetic_let_position_keeps_list_cell_pointer_tracked() {
        let src = "effect Store {\n\
                     alloc: fn(int) -> int\n\
                   }\n\
                   fn run() -> Unit = {\n\
                     mut store: List<int> = []\n\
                     handle Store {\n\
                       alloc init => {\n\
                         let id = listLength(store)\n\
                         store = listAppend(store, init)\n\
                         id\n\
                       }\n\
                     }\n\
                     let _a = perform Store.alloc(1)\n\
                     let _b = perform Store.alloc(2)\n\
                     print(\"${listLength(store)}\")\n\
                   }\n\
                   run()\n";
        let parsed = osprey_syntax::parse_program(src);
        assert!(
            parsed.errors.is_empty(),
            "parse failed: {:?}",
            parsed.errors
        );
        let mut program: Program = parsed.program;
        let shared = Position { line: 4, column: 1 };
        force_shared_let_positions(&mut program.statements, shared);
        let ir = match crate::compile_program(&program) {
            Ok(ir) => ir,
            Err(e) => panic!("compile failed: {e}"),
        };
        let run_ir = ir
            .split_once("define internal i64 @run()")
            .and_then(|(_, rest)| rest.split_once("\n}\n").map(|(body, _)| body))
            .unwrap_or_else(|| panic!("missing @run in IR:\n{ir}"));
        assert!(
            run_ir.contains("{ i8* }") && run_ir.contains("store i8* %r0, i8**"),
            "@run must allocate and store a pointer cell {{ i8* }}:\n{run_ir}"
        );
        assert!(
            !run_ir.contains("ptrtoint i8*"),
            "@run must never coerce List cell to i64 via ptrtoint:\n{run_ir}"
        );
        let arm_ir = ir
            .split_once("@__handler_Store_alloc_")
            .and_then(|(_, rest)| rest.split_once("\n}\n").map(|(body, _)| body))
            .unwrap_or_else(|| panic!("missing alloc handler arm in IR:\n{ir}"));
        assert!(
            arm_ir.contains("load i8*, i8**") && arm_ir.contains("store i8*"),
            "alloc arm must load/store i8* cell:\n{arm_ir}"
        );
        assert!(
            arm_ir.contains("@osp_release("),
            "alloc arm must release previous list when updating cell:\n{arm_ir}"
        );
    }
}
