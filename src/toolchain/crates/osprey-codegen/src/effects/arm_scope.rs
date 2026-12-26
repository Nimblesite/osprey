//! An arm runs outside its own handler and outside every handler and `try`
//! between it and the call [EFFECTS-ARM-SCOPE]. The handler stack hides those
//! from the arm's value operations. For what the arm can abort with, the region
//! keeps the abort record's two words of its own entry beside the captures, and
//! the arm runs with them; the performer gets its own back afterwards.

use super::abort_ctx::{ctx_struct_ptr, field_ptr, is_wasm};
use super::captures::{build_env, capture_list, ArmCap, ValueEnv};
use super::scope::Target;
use super::{checked_arm_op, declare_stack, emit_handler_fn, op_sig_for, OpSig};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::LType;
use osprey_ast::HandlerArm;
use osprey_types::HandlerSite;

const HANDLERS: u32 = 6;
const ARITH_TARGET: u32 = 2;

/// The two words that name the innermost abort handler and `try`, where the
/// `handle` was entered.
#[derive(Clone)]
pub(super) struct Entered {
    handlers: String,
    arith: String,
}

impl Entered {
    /// The words of the current function, before its next handler goes in.
    pub(super) fn here(cg: &mut Codegen) -> Self {
        let ctx = ctx_struct_ptr(cg);
        let handlers = field_ptr(cg, &ctx, HANDLERS);
        let arith = field_ptr(cg, &ctx, ARITH_TARGET);
        Self {
            handlers: cg.emit_reg(format!("load i8*, i8** {handlers}")),
            arith: cg.emit_reg(format!("load i64, i64* {arith}")),
        }
    }

    pub(super) fn slots(&self) -> [(&'static str, &str); 2] {
        [("i8*", &self.handlers), ("i64", &self.arith)]
    }
}

/// A region's value arms, emitted: the symbol to install for each operation.
pub(super) struct ValueArms {
    installed: Vec<(String, String, String)>,
    scoped: bool,
}

/// Emit a function for each arm, and one around it when the arm can abort.
pub(super) fn emit(
    cg: &mut Codegen,
    effect: &str,
    arms: &[&HandlerArm],
    site: &HandlerSite,
    caps: &[ArmCap],
) -> Result<ValueArms> {
    let env_ty = super::captures::env_type(caps, false);
    let mut out = ValueArms {
        installed: Vec::with_capacity(arms.len()),
        scoped: false,
    };
    for arm in arms {
        let sig = op_sig_for(cg, effect, &arm.operation)?;
        let resolved = checked_arm_op(site, arm)?;
        let name = format!(
            "__handler_{effect}_{}_{}",
            arm.operation,
            cg.next_handler_id()
        );
        let aborts = emit_handler_fn(cg, &name, arm, &sig, resolved, caps, &env_ty)?;
        let symbol = if aborts {
            out.scoped = true;
            emit_scoped(cg, &name, &sig, caps)
        } else {
            name
        };
        out.installed
            .push((arm.operation.clone(), symbol, sig.fn_ptr_ty(cg)));
    }
    Ok(out)
}

impl ValueArms {
    /// Whether some arm needs the words of [`Entered`].
    pub(super) fn scoped(&self) -> bool {
        self.scoped
    }

    /// Build the region's environment and push its arms.
    pub(super) fn install(
        &self,
        cg: &mut Codegen,
        key: &str,
        instance: &str,
        caps: &[ArmCap],
        entered: Option<&Entered>,
    ) -> Result<ValueEnv> {
        let lending = cg.ownership.on;
        let env = build_env(cg, caps, lending, entered);
        let activation = cg.call("i32", "__osprey_handler_depth", "", &[]);
        for (operation, symbol, ty) in &self.installed {
            let op_id = cg.operation_id(key, operation)?.to_string();
            let fp = cg.emit_reg(format!("bitcast {ty} @{symbol} to i8*"));
            super::scope::push_handler(cg, instance, [&op_id, &fp, &env.pointer, &activation]);
        }
        Ok(env)
    }
}

/// The region's value arms, with what they capture.
pub(super) struct Siblings {
    arms: ValueArms,
    caps: Vec<ArmCap>,
    entered: Option<Entered>,
    count: usize,
}

impl Siblings {
    /// Emit the value arms before the region's own handlers go in, so that an arm
    /// which can abort finds the ones outside.
    pub(super) fn emit(
        cg: &mut Codegen,
        target: &Target,
        value_arms: &[&HandlerArm],
        site_ops: &HandlerSite,
    ) -> Result<Option<Self>> {
        if value_arms.is_empty() {
            return Ok(None);
        }
        let raw_arms: Vec<HandlerArm> = value_arms.iter().map(|&arm| arm.clone()).collect();
        let caps = capture_list(cg, &raw_arms);
        let arms = emit(cg, &target.effect, value_arms, site_ops, &caps)?;
        let entered = arms.scoped().then(|| Entered::here(cg));
        Ok(Some(Self {
            arms,
            caps,
            entered,
            count: value_arms.len(),
        }))
    }

    pub(super) fn install(
        &self,
        cg: &mut Codegen,
        key: &str,
        target: &Target,
    ) -> Result<(usize, ValueEnv)> {
        declare_stack(cg);
        let entered = self.entered.as_ref();
        let env = self
            .arms
            .install(cg, key, &target.instance, &self.caps, entered)?;
        Ok((self.count, env))
    }
}

/// The function installed for an arm that can abort: put the words of the
/// `handle` in the performer's record, run the arm, and put the performer's back.
fn emit_scoped(cg: &mut Codegen, arm_fn: &str, sig: &OpSig, caps: &[ArmCap]) -> String {
    let name = format!("{arm_fn}_scoped");
    let saved = cg.enter_nested_fn();
    cg.abort.set_param(!is_wasm(cg));
    let env_ty = super::captures::env_type(caps, true);
    let env = cg.emit_reg(format!("bitcast i8* %__env to {env_ty}*"));
    let mut params = vec![(LType::Ptr, String::from("__env"))];
    params.extend(
        sig.params
            .iter()
            .enumerate()
            .map(|(i, param)| (param.ty, format!("__arm{i}"))),
    );
    let performer = Entered::here(cg);
    let own = Entered {
        handlers: load_slot(cg, &env_ty, &env, caps.len(), "i8*"),
        arith: load_slot(cg, &env_ty, &env, caps.len() + 1, "i64"),
    };
    store_words(cg, &own);
    let mut args: Vec<String> = params.iter().map(|(ty, n)| format!("{ty} %{n}")).collect();
    if !is_wasm(cg) {
        args.insert(0, format!("i8* {}", super::abort_ctx::ctx_ptr(cg)));
    }
    let ret = sig.ret_ty();
    let answer = cg.emit_reg(format!("call {ret} @{arm_fn}({})", args.join(", ")));
    store_words(cg, &performer);
    cg.emit(format!("ret {ret} {answer}"));
    cg.exit_nested_fn(saved, &ret, &name, &params);
    name
}

fn load_slot(cg: &mut Codegen, env_ty: &str, env: &str, index: usize, ty: &str) -> String {
    let at = cg.emit_reg(format!(
        "getelementptr {env_ty}, {env_ty}* {env}, i32 0, i32 {index}"
    ));
    cg.emit_reg(format!("load {ty}, {ty}* {at}"))
}

fn store_words(cg: &mut Codegen, words: &Entered) {
    let ctx = ctx_struct_ptr(cg);
    for (field, (ty, word)) in [HANDLERS, ARITH_TARGET].into_iter().zip(words.slots()) {
        let at = field_ptr(cg, &ctx, field);
        cg.emit(format!("store {ty} {word}, {ty}* {at}"));
    }
}
