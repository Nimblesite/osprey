//! The lowered program as the compiler prints it: typed SSA instructions in
//! basic blocks. This is the emitter's whole input [WASM-TARGET-DIRECT-EMIT].

/// A first-class type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ty {
    Void,
    /// An integer of the given bit width.
    Int(u32),
    /// IEEE binary16, carried as its 16 bits in an `i32`.
    Half,
    F32,
    F64,
    Ptr,
    Array(u64, Box<Ty>),
    Struct(Vec<Ty>),
    /// A `%name = type` reference, resolved through [`Module::types`].
    Named(String),
}

/// An operand.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Val {
    Local(String),
    Global(String),
    Int(i128),
    Float(f64),
    /// `null`, `zeroinitializer`, `undef` and `poison`.
    Zero,
    /// A constant address computation.
    Gep(Box<GepExpr>),
    /// A constant conversion that keeps the bits.
    Cast(Box<Val>),
    /// A struct or array constant.
    Agg(Vec<Typed>),
    /// A `c"..."` string constant.
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Typed {
    pub(crate) ty: Ty,
    pub(crate) val: Val,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GepExpr {
    pub(crate) base: Ty,
    pub(crate) ptr: Val,
    pub(crate) indices: Vec<Typed>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub(crate) ret: Ty,
    pub(crate) callee: Val,
    pub(crate) args: Vec<Typed>,
    /// The number of fixed parameters when the callee is variadic.
    pub(crate) fixed: Option<usize>,
}

/// One instruction. `dst` is the SSA name it defines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Instr {
    /// `local` when the slot is only loaded and stored whole: it is then a wasm
    /// local, not memory [WASM-TARGET-DIRECT-PASSES].
    Alloca {
        dst: String,
        ty: Ty,
        local: bool,
    },
    Load {
        dst: String,
        ty: Ty,
        ptr: Val,
    },
    Store {
        value: Typed,
        ptr: Val,
    },
    Gep {
        dst: String,
        expr: GepExpr,
    },
    Cast {
        dst: String,
        op: String,
        value: Typed,
        to: Ty,
    },
    Binary {
        dst: String,
        op: String,
        ty: Ty,
        left: Val,
        right: Val,
    },
    Compare {
        dst: String,
        float: bool,
        pred: String,
        ty: Ty,
        left: Val,
        right: Val,
    },
    Select {
        dst: String,
        cond: Val,
        ty: Ty,
        then: Val,
        otherwise: Val,
    },
    Phi {
        dst: String,
        ty: Ty,
        incoming: Vec<(Val, String)>,
    },
    Call {
        dst: Option<String>,
        call: Call,
    },
    Extract {
        dst: String,
        aggregate: Val,
        index: u32,
    },
    /// `aggregate` with field `index` replaced. A pass reads the fields back
    /// where they are extracted, so none is left to write [WASM-TARGET-DIRECT-PASSES].
    Insert {
        dst: String,
        aggregate: Val,
        index: u32,
        value: Typed,
    },
    /// A float sign flip.
    Negate {
        dst: String,
        value: Typed,
    },
    Ret(Option<Typed>),
    Jump(String),
    Branch {
        cond: Val,
        then: String,
        otherwise: String,
    },
    Switch {
        value: Typed,
        default: String,
        cases: Vec<(i128, String)>,
    },
    Unreachable,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Block {
    pub(crate) label: String,
    pub(crate) instrs: Vec<Instr>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) ret: Ty,
    pub(crate) params: Vec<(Ty, String)>,
    pub(crate) blocks: Vec<Block>,
    /// The compiler marked the function `noinline`.
    pub(crate) outlined: bool,
    /// The compiler marked the function `alwaysinline`.
    pub(crate) inlined: bool,
}

/// A function the runtime module or the host supplies.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Declaration {
    pub(crate) name: String,
    pub(crate) ret: Ty,
    pub(crate) params: Vec<Ty>,
    pub(crate) variadic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Global {
    pub(crate) name: String,
    pub(crate) ty: Ty,
    /// `None` for a global the runtime module defines.
    pub(crate) init: Option<Val>,
    pub(crate) align: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Module {
    pub(crate) types: Vec<(String, Ty)>,
    pub(crate) globals: Vec<Global>,
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) functions: Vec<Function>,
}

impl Instr {
    /// Every operand, for a pass to read or rewrite.
    pub(crate) fn operands(&mut self, visit: &mut dyn FnMut(&mut Val)) {
        match self {
            Self::Alloca { .. } | Self::Jump(_) | Self::Unreachable | Self::Ret(None) => {}
            Self::Load { ptr, .. } => visit(ptr),
            Self::Store { value, ptr } => {
                visit(&mut value.val);
                visit(ptr);
            }
            Self::Gep { expr, .. } => {
                visit(&mut expr.ptr);
                expr.indices
                    .iter_mut()
                    .for_each(|index| visit(&mut index.val));
            }
            Self::Cast { value, .. }
            | Self::Negate { value, .. }
            | Self::Ret(Some(value))
            | Self::Switch { value, .. } => visit(&mut value.val),
            Self::Binary { left, right, .. } | Self::Compare { left, right, .. } => {
                visit(left);
                visit(right);
            }
            Self::Select {
                cond,
                then,
                otherwise,
                ..
            } => {
                visit(cond);
                visit(then);
                visit(otherwise);
            }
            Self::Phi { incoming, .. } => incoming.iter_mut().for_each(|(val, _)| visit(val)),
            Self::Call { call, .. } => {
                visit(&mut call.callee);
                call.args.iter_mut().for_each(|arg| visit(&mut arg.val));
            }
            Self::Extract { aggregate: val, .. } | Self::Branch { cond: val, .. } => visit(val),
            Self::Insert {
                aggregate, value, ..
            } => {
                visit(aggregate);
                visit(&mut value.val);
            }
        }
    }

    pub(crate) fn ends_block(&self) -> bool {
        matches!(
            self,
            Self::Ret(_)
                | Self::Jump(_)
                | Self::Branch { .. }
                | Self::Switch { .. }
                | Self::Unreachable
        )
    }

    /// The SSA name the instruction defines.
    pub(crate) fn dst(&mut self) -> Option<&mut String> {
        match self {
            Self::Alloca { dst, .. }
            | Self::Load { dst, .. }
            | Self::Gep { dst, .. }
            | Self::Cast { dst, .. }
            | Self::Binary { dst, .. }
            | Self::Compare { dst, .. }
            | Self::Select { dst, .. }
            | Self::Phi { dst, .. }
            | Self::Extract { dst, .. }
            | Self::Insert { dst, .. }
            | Self::Negate { dst, .. } => Some(dst),
            Self::Call { dst, .. } => dst.as_mut(),
            _ => None,
        }
    }

    /// Every block label the instruction names.
    pub(crate) fn labels(&mut self, visit: &mut dyn FnMut(&mut String)) {
        match self {
            Self::Jump(to) => visit(to),
            Self::Branch {
                then, otherwise, ..
            } => {
                visit(then);
                visit(otherwise);
            }
            Self::Switch { default, cases, .. } => {
                visit(default);
                for (_, to) in cases {
                    visit(to);
                }
            }
            Self::Phi { incoming, .. } => incoming.iter_mut().for_each(|(_, from)| visit(from)),
            _ => {}
        }
    }
}

impl Block {
    /// The labels the block's terminator can branch to, one per edge.
    pub(crate) fn successors(&self) -> Vec<&str> {
        match self.instrs.last() {
            Some(Instr::Jump(to)) => vec![to],
            Some(Instr::Branch {
                then, otherwise, ..
            }) => vec![then, otherwise],
            Some(Instr::Switch { default, cases, .. }) => cases
                .iter()
                .map(|(_, to)| to.as_str())
                .chain([default.as_str()])
                .collect(),
            _ => Vec::new(),
        }
    }
}
