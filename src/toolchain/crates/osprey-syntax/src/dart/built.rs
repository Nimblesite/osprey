//! Dart expressions the lowering writes itself, for a program construct it
//! turns into plainer ones.
use super::ast::{DartArg, DartExpr, DartFnBody, DartParam, DartType, ParamFormal};
use super::lower::Lowerer;
use osprey_ast::Position;

/// The type `List<element>`.
pub(super) fn list_of(element: DartType) -> DartType {
    DartType::Named {
        name: "List".to_owned(),
        args: vec![element],
        pos: Position::default(),
    }
}

/// The type `Map<key, value>`, where `args` are the two.
pub(super) fn map_of(args: Vec<DartType>) -> DartType {
    DartType::Named {
        name: "Map".to_owned(),
        args,
        pos: Position::default(),
    }
}

pub(super) fn ident(name: &str) -> DartExpr {
    DartExpr::Ident(name.to_owned())
}

pub(super) fn member(target: DartExpr, field: &str) -> DartExpr {
    DartExpr::Field {
        target: Box::new(target),
        field: field.to_owned(),
    }
}

pub(super) fn not(operand: DartExpr) -> DartExpr {
    DartExpr::Unary {
        op: "!".to_owned(),
        operand: Box::new(operand),
    }
}

pub(super) fn binary(op: &str, left: DartExpr, right: DartExpr) -> DartExpr {
    DartExpr::Binary {
        op: op.to_owned(),
        left: Box::new(left),
        right: Box::new(right),
        pos: Position::default(),
    }
}

pub(super) fn spread(value: DartExpr, pos: Position) -> DartExpr {
    DartExpr::Spread {
        value: Box::new(value),
        null_aware: false,
        pos,
    }
}

pub(super) fn call(callee: DartExpr, args: Vec<DartExpr>) -> DartExpr {
    let args = args.into_iter();
    DartExpr::Call {
        callee: Box::new(callee),
        type_args: Vec::new(),
        args: args.map(|value| DartArg { name: None, value }).collect(),
        pos: Position::default(),
    }
}

/// A call of a builtin or of a function of the bundled core library.
pub(super) fn helper(function: &str, args: Vec<DartExpr>) -> DartExpr {
    call(ident(function), args)
}

pub(super) fn method_call(target: DartExpr, method: &str, args: Vec<DartExpr>) -> DartExpr {
    call(member(target, method), args)
}

impl Lowerer<'_> {
    /// The function literal `params => body`. It has a site of its own, as the
    /// checker tells function literals apart by theirs.
    pub(super) fn function(
        &mut self,
        params: &[(&str, Option<DartType>)],
        body: DartExpr,
        pos: Position,
    ) -> DartExpr {
        let param = |(name, ty): &(&str, Option<DartType>)| DartParam {
            name: (*name).to_owned(),
            ty: ty.clone(),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        };
        DartExpr::Lambda {
            params: params.iter().map(param).collect(),
            body: Box::new(DartFnBody::Expr(body)),
            pos: self.next_synth_pos(pos),
        }
    }
}
