//! What a name means: a local, a definition of the source, polymorphic `min`/`max`,
//! or one of Lean's `Float`/`Int64` functions with the Osprey callee that computes
//! the exact same value.

use crate::model::{function, int64_function, Expr, Ty};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};

/// Polymorphic Lean order operations supported over `Float` and `Int64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PolyOp {
    Min,
    Max,
}

impl PolyOp {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
        }
    }

    pub(crate) const fn float_callee(self) -> &'static str {
        match self {
            Self::Min => "leanMin",
            Self::Max => "leanMax",
        }
    }
}

/// What a name at the head of an application is.
pub(crate) enum Head {
    /// A value: nothing may be applied to it.
    Value(Expr, Ty, Option<i64>),
    /// A function awaiting arguments, with any receiver already bound.
    Function(Function),
    /// Lean's polymorphic `min` or `max` over `Float` or `Int64`.
    Polymorphic(PolyOp),
}

pub(crate) struct Function {
    pub(crate) callee: String,
    pub(crate) bound: Vec<Expr>,
    pub(crate) params: Vec<Ty>,
    pub(crate) result: Ty,
}

impl Function {
    /// A function with every argument bound is a value.
    pub(crate) fn head(self) -> Head {
        if self.params.is_empty() {
            return Head::Value(Expr::Call(self.callee, self.bound), self.result, None);
        }
        Head::Function(self)
    }
}

impl Reader<'_> {
    /// What `name` means: a local, a definition, `min`/`max`, `Float.f`, `Int64.f`, or `value.f`.
    pub(crate) fn resolve(&mut self, place: (usize, usize), name: &str) -> Result<Head, Refusal> {
        if let Some((_, ty)) = self.locals.iter().find(|(local, _)| local == name) {
            return Ok(Head::Value(Expr::Name(name.to_owned()), *ty, None));
        }
        if let Some(head) = self.defined(name) {
            return Ok(head);
        }
        if name == "min" {
            return Ok(Head::Polymorphic(PolyOp::Min));
        }
        if name == "max" {
            return Ok(Head::Polymorphic(PolyOp::Max));
        }
        let opened = self.opened.iter().any(|opened| opened == name);
        if let Some(method) = name.strip_prefix("Float.").or(opened.then_some(name)) {
            let function = float_function(place, method, Vec::new())?;
            return self.called(place, function);
        }
        if let Some(method) = name.strip_prefix("Int64.") {
            let function = int64_method(place, method, Vec::new())?;
            return self.called(place, function);
        }
        let Some((receiver, method)) = name.rsplit_once('.') else {
            let fix = format!("`{name}` is not defined above; definitions are read in order");
            return Err(Refusal::at(Code::UnknownName, place, fix));
        };
        match self.resolve(place, receiver)? {
            Head::Value(term, ty, _) => self.member(place, method, term, ty),
            Head::Function(function) => Err(arity(place, &function.callee, function.params.len())),
            Head::Polymorphic(op) => Err(arity(place, op.name(), 2)),
        }
    }

    /// A `Float`/`Int64` function as a head, noting every builtin its generated body calls.
    pub(crate) fn called(
        &mut self,
        place: (usize, usize),
        function: Function,
    ) -> Result<Head, Refusal> {
        self.uses_builtin(place, &function.callee)?;
        for helper_builtin in helper_builtins(&function.callee) {
            self.uses_builtin(place, helper_builtin)?;
        }
        Ok(function.head())
    }

    /// A definition of this file, by its name or its namespace-qualified name.
    fn defined(&self, name: &str) -> Option<Head> {
        let local = self
            .namespace
            .as_deref()
            .and_then(|namespace| name.strip_prefix(namespace)?.strip_prefix('.'))
            .unwrap_or(name);
        let def = self.defs.iter().find(|def| def.name == local)?;
        let (callee, params) = (def.name.clone(), def.params.clone());
        Some(
            Function {
                callee,
                bound: Vec::new(),
                params,
                result: def.result,
            }
            .head(),
        )
    }
}

/// Osprey builtins invoked inside a private parity helper emitted by `emit.rs`.
pub(crate) fn helper_builtins(callee: &str) -> &'static [&'static str] {
    match callee {
        "leanRound" => &["floor", "ceil"],
        "leanFloatToInt64" => &["floatToInt", "satSub"],
        "leanInt64Div" => &["intDiv", "wrapSub"],
        "leanShiftLeft" => &["shiftLeft", "bitAnd"],
        "leanShiftRight" => &["shiftRight", "bitAnd"],
        _ => &[],
    }
}

pub(crate) fn arity(place: (usize, usize), callee: &str, wanted: usize) -> Refusal {
    let message = format!("`{callee}` takes exactly {wanted} argument(s), all on its line");
    Refusal::at(Code::ArityMismatch, place, message)
}

/// `receiver.method`: Lean's `Float.method receiver` or `Int64.method receiver`.
pub(crate) fn method_of(
    place: (usize, usize),
    method: &str,
    receiver: Expr,
    ty: Ty,
) -> Result<Function, Refusal> {
    match ty {
        Ty::Float => float_function(place, method, vec![receiver]),
        Ty::Int64 => int64_method(place, method, vec![receiver]),
        Ty::Bool | Ty::UInt64 | Ty::Record(_) | Ty::Cells => Err(Refusal::at(
            Code::TypeMismatch,
            place,
            "the receiver of a method is `Float` or `Int64`, found `Bool` or `UInt64`",
        )),
    }
}

/// Lean's `Float.<method>` with `bound` as its leading arguments.
pub(crate) fn float_function(
    place: (usize, usize),
    method: &str,
    bound: Vec<Expr>,
) -> Result<Function, Refusal> {
    applied(place, ("Float", method), Ty::Float, function(method), bound)
}

/// Lean's `Int64.<method>` with `bound` as its leading arguments.
pub(crate) fn int64_method(
    place: (usize, usize),
    method: &str,
    bound: Vec<Expr>,
) -> Result<Function, Refusal> {
    let found = int64_function(method);
    applied(place, ("Int64", method), Ty::Int64, found, bound)
}

fn no_function(place: (usize, usize), owner: &str, method: &str) -> Refusal {
    let message = format!(
        "no Osprey operation computes the same value as `{owner}.{method}`; write the formula with the functions of [MATH-CODE-MEANING]"
    );
    Refusal::at(Code::UnsupportedFunction, place, message)
}

/// The Osprey operation `found` for Lean's `owner.method`, whose arguments are all `param`.
fn applied(
    place: (usize, usize),
    (owner, method): (&str, &str),
    param: Ty,
    found: Option<(&str, usize, Ty)>,
    bound: Vec<Expr>,
) -> Result<Function, Refusal> {
    let Some((callee, count, result)) = found else {
        return Err(no_function(place, owner, method));
    };
    let params = vec![param; count.saturating_sub(bound.len())];
    Ok(Function {
        callee: callee.to_owned(),
        bound,
        params,
        result,
    })
}
