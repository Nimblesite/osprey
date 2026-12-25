//! Lowering of Dart core `List`/`Iterable`, `String`, and `int.parse` members
//! onto existing Osprey stdlib builtins and `DartError` ([FLAVOR-DART-TYPES]).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, MatchArm, Pattern, Position, Stmt};

impl Lowerer<'_> {
    /// Lower built-in property reads on Dart `Platform`, `List<T>`, and `String` receivers.
    pub(super) fn lower_stdlib_field(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "Platform") {
            return match field {
                "isMacOS" => Some(Expr::Bool(cfg!(target_os = "macos"))),
                "isLinux" => Some(Expr::Bool(cfg!(target_os = "linux"))),
                "isWindows" => Some(Expr::Bool(cfg!(target_os = "windows"))),
                "isIOS" => Some(Expr::Bool(cfg!(target_os = "ios"))),
                "isAndroid" => Some(Expr::Bool(cfg!(target_os = "android"))),
                _ => None,
            };
        }
        let Some(ty) = self.expression_type_hint(target) else {
            return match field {
                "hashCode" => {
                    drop(self.lower_expr(target));
                    Some(Expr::Integer(0))
                }
                _ => self.lower_float_flag_member(target, field, false),
            };
        };
        if let Some(size) = size_builtin(&ty).filter(|_| SIZE_MEMBERS.contains(&field)) {
            return size_member(field, size, self.lower_expr(target));
        }
        if let DartType::Named { name, .. } = DartType::non_nullable(&ty)
            && matches!(name.as_str(), "int" | "double")
            && let Some(member) = self.lower_number_field(target, field, &name.clone())
        {
            return Some(member);
        }
        if matches!(
            DartType::non_nullable(&ty),
            DartType::Named { name, .. } if matches!(name.as_str(), "double" | "num")
        ) && let Some(flag) = self.lower_float_flag_member(target, field, true)
        {
            return Some(flag);
        }
        if is_list_type(&ty) {
            match field {
                "first" => {
                    self.raises_null_check = true;
                    let list = self.lower_expr(target);
                    return Some(unwrap_list_element(
                        positional_call("listGet", vec![list, Expr::Integer(0)]),
                        "Bad state: No element",
                    ));
                }
                "last" => {
                    self.raises_null_check = true;
                    let list = self.lower_expr(target);
                    return Some(last_list_element(list));
                }
                _ => {}
            }
        }
        if field == "hashCode" {
            if let Some(expr) = scalar_hash_code(&ty, self.lower_expr(target)) {
                return Some(expr);
            }
            let has_custom = matches!(DartType::non_nullable(&ty), DartType::Named { name, .. }
            if self.project.is_some_and(|p| p.classes.get(name).is_some_and(|(_, c)| {
                c.methods.iter().any(|m| !m.is_static && m.is_getter && m.name == "hashCode")
            })));
            if !has_custom {
                drop(self.lower_expr(target));
                return Some(Expr::Integer(0));
            }
        }
        self.lower_core_field(target, field)
    }

    fn lower_float_flag_member(
        &mut self,
        target: &DartExpr,
        field: &str,
        include_finite: bool,
    ) -> Option<Expr> {
        let num = Expr::Identifier("__dart#num".to_owned());
        let pos = Position::default();
        match field {
            "isNaN" => {
                let v = self.lower_expr(target);
                let body = super::lower_forms::bin_op("!=", num.clone(), num, None);
                Some(self.let_block("__dart#num", v, body, pos))
            }
            // `x - x` is zero, but NaN where `x` is infinite or NaN.
            "isFinite" if include_finite => {
                let v = self.lower_expr(target);
                let gap = super::lower_forms::bin_op("-", num.clone(), num, None);
                let body = super::lower_forms::bin_op("==", gap, Expr::Float(0.0), None);
                Some(self.let_block("__dart#num", v, body, pos))
            }
            // An infinity is the one number `x` where `x == x` but `x - x` is NaN.
            "isInfinite" => {
                let v = self.lower_expr(target);
                let diff = Expr::Identifier("__dart#diff".to_owned());
                let nan = super::lower_forms::bin_op("-", num.clone(), num.clone(), None);
                let check = super::lower_forms::bin_op(
                    "&&",
                    super::lower_forms::bin_op("==", num.clone(), num, None),
                    super::lower_forms::bin_op("!=", diff.clone(), diff, None),
                    None,
                );
                let inner = self.let_block("__dart#diff", nan, check, pos);
                Some(self.let_block("__dart#num", v, inner, pos))
            }
            "isNegative" => Some(super::lower_forms::bin_op(
                "<",
                self.lower_expr(target),
                Expr::Float(0.0),
                None,
            )),
            _ => None,
        }
    }

    /// Lower `int.parse(...)` and Dart `List<T>`/`Iterable<T>` method calls.
    pub(super) fn lower_stdlib_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "int") && field == "parse" {
            let input = args.first().filter(|a| a.name.is_none())?;
            self.raises_null_check = true;
            let parsed = positional_call("parseInt", vec![self.lower_expr(&input.value)]);
            return Some(unwrap_result(
                parsed,
                "FormatException: Invalid radix-10 number",
            ));
        }
        if field == "call" {
            let func = self.lower_expr(target);
            let mut pos_args = Vec::new();
            let mut named_args = Vec::new();
            for arg in args {
                let val = self.lower_expr(&arg.value);
                if let Some(name) = &arg.name {
                    named_args.push(osprey_ast::NamedArgument {
                        name: name.clone(),
                        value: val,
                    });
                } else {
                    pos_args.push(val);
                }
            }
            return Some(Expr::Call {
                function: Box::new(func),
                arguments: pos_args,
                named_arguments: named_args,
            });
        }
        let only = match args {
            [only] if only.name.is_none() => Some(&only.value),
            _ => None,
        };
        if let Some(callback) = only.filter(|_| field == "then") {
            let receiver = self.lower_expr(target);
            let callback = self.lower_expr(callback);
            return Some(Expr::Call {
                function: Box::new(callback),
                arguments: vec![receiver],
                named_arguments: Vec::new(),
            });
        }
        let Some(ty) = self.expression_type_hint(target) else {
            return self.lower_core_call(target, field, args, pos);
        };
        if !is_list_type(&ty) {
            return self.lower_core_call(target, field, args, pos);
        }
        let elem_ty = list_element_of(&ty).cloned();
        match field {
            "where" | "map" => only.map(|callback| {
                let name = if field == "where" {
                    "filterList"
                } else {
                    "mapList"
                };
                positional_call(
                    name,
                    vec![
                        self.lower_expr(target),
                        self.lower_list_callback(callback, elem_ty.as_ref()),
                    ],
                )
            }),
            "contains" => {
                only.map(|item| self.lower_list_contains(target, item, elem_ty.as_ref(), pos))
            }
            "toList" if args.is_empty() => Some(self.lower_expr(target)),
            "sublist" => match args {
                [first, rest @ ..] if rest.len() <= 1 && args.iter().all(|a| a.name.is_none()) => {
                    let list = self.lower_expr(target);
                    let start = self.lower_expr(&first.value);
                    let end = rest.first().map(|a| self.lower_expr(&a.value));
                    Some(lower_sublist(list, start, end, pos))
                }
                _ => None,
            },
            "firstWhere" => self.lower_first_where(target, args, elem_ty.as_ref(), pos),
            _ => self.lower_core_call(target, field, args, pos),
        }
    }

    fn lower_list_contains(
        &mut self,
        target: &DartExpr,
        item: &DartExpr,
        elem_ty: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        let is_prim = elem_ty.is_none_or(|t| {
            matches!(
                t,
                DartType::Named { name, .. }
                    if matches!(name.as_str(), "int" | "double" | "num" | "bool" | "String" | "string")
            )
        });
        if is_prim || self.project.is_none() {
            let parts = [target, item].map(|part| self.lower_expr(part));
            return positional_call("listContains", parts.into());
        }
        if let Some(found) = self.equal_to(item, elem_ty, pos) {
            let call = super::built::helper("dartListAny", vec![target.clone(), found]);
            return self.lower_expr(&call);
        }
        let is_key = elem_ty.is_some_and(|t| {
            matches!(
                DartType::non_nullable(t),
                DartType::Named { name, .. }
                    if matches!(name.as_str(), "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey")
            )
        });
        if !is_key {
            return self.unlowered("`contains` of a value of this type", pos);
        }
        let [list_expr, item_expr] = [target, item].map(|part| self.lower_expr(part));
        let cmp =
            super::equality::key_label_eq(Expr::Identifier("__dart#el".to_owned()), item_expr);
        positional_call(
            "dartListAny",
            vec![
                list_expr,
                Expr::Lambda {
                    parameters: vec![osprey_ast::Parameter {
                        name: "__dart#el".to_owned(),
                        ty: None,
                        inline_constraint: false,
                    }],
                    return_type: None,
                    body: Box::new(cmp),
                    position: Some(pos),
                },
            ],
        )
    }

    pub(super) fn lower_list_callback(
        &mut self,
        expr: &DartExpr,
        elem_ty: Option<&DartType>,
    ) -> Expr {
        if let (DartExpr::Lambda { params, body, pos }, Some(elem_ty)) = (expr, elem_ty)
            && let Some(first) = params.first()
            && first.ty.is_none()
        {
            // The element type reaches the body; the parameter stays
            // unannotated, as the user wrote it.
            let mut typed = params.clone();
            if let Some(first) = typed.first_mut() {
                first.ty = Some(elem_ty.clone());
            }
            let mut lowered = self.lower_lambda(&typed, body, false, *pos);
            if let Expr::Lambda { parameters, .. } = &mut lowered
                && let Some(first) = parameters.first_mut()
            {
                first.ty = None;
            }
            return lowered;
        }
        self.lower_expr(expr)
    }

    fn lower_first_where(
        &mut self,
        target: &DartExpr,
        args: &[DartArg],
        elem_ty: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let predicate = args.iter().find(|a| a.name.is_none())?;
        let or_else = args
            .iter()
            .find(|a| a.name.as_deref() == Some("orElse"))
            .map(|a| &a.value);
        let search = match self.project {
            Some(_) => "dartListFound",
            None => "filterList",
        };
        let filtered = positional_call(
            search,
            vec![
                self.lower_expr(target),
                self.lower_list_callback(&predicate.value, elem_ty),
            ],
        );
        let fallback = if let Some(cb) = or_else {
            Expr::Call {
                function: Box::new(self.lower_expr(cb)),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            }
        } else {
            self.raises_null_check = true;
            super::faults::raise(super::faults::NO_ELEMENT)
        };
        let binder = "__dart#found";
        let first = positional_call(
            "listGet",
            vec![Expr::Identifier(binder.to_owned()), Expr::Integer(0)],
        );
        let matched = super::lower_forms::match_success(
            first,
            None,
            Expr::Identifier("value".to_owned()),
            fallback,
        );
        Some(self.let_block(binder, filtered, matched, pos))
    }
}

pub(super) fn list_element_of(ty: &DartType) -> Option<&DartType> {
    let DartType::Named { name, args, .. } = ty else {
        return None;
    };
    matches!(name.as_str(), "List" | "Iterable" | "Set")
        .then(|| args.first())
        .flatten()
}

fn is_list_type(ty: &DartType) -> bool {
    matches!(
        ty,
        DartType::Named { name, .. } if matches!(name.as_str(), "List" | "Iterable" | "Set")
    )
}

/// Dart's `hashCode` of a scalar: an `int` is its own hash and a `bool` the
/// Dart VM's `1231` for `true` and `1237` for `false`.
fn scalar_hash_code(ty: &DartType, value: Expr) -> Option<Expr> {
    let DartType::Named { name, args, .. } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    match name.as_str() {
        "int" => Some(value),
        "bool" => Some(Expr::Match {
            value: Box::new(value),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Literal(Box::new(Expr::Bool(true))),
                    body: Expr::Integer(1231),
                },
                MatchArm {
                    pattern: Pattern::Wildcard,
                    body: Expr::Integer(1237),
                },
            ],
        }),
        _ => None,
    }
}

fn is_string_type(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if name == "String" && args.is_empty())
}

/// The members every sized Dart collection and `String` share.
const SIZE_MEMBERS: [&str; 3] = ["length", "isEmpty", "isNotEmpty"];

/// The builtin that counts a `List`/`Iterable`/`Set`, `String` or `Map`.
fn size_builtin(ty: &DartType) -> Option<&'static str> {
    if is_list_type(ty) {
        return Some("listLength");
    }
    if is_string_type(ty) {
        return Some("length");
    }
    matches!(ty, DartType::Named { name, .. } if name == "Map").then_some("mapLength")
}

/// `length`, `isEmpty` or `isNotEmpty` of `receiver` through its `size` builtin.
fn size_member(field: &str, size: &str, receiver: Expr) -> Option<Expr> {
    let length = positional_call(size, vec![receiver.clone()]);
    match field {
        // Dart counts UTF-16 code units ([FLAVOR-DART-STRINGS]).
        "length" if size == "length" => Some(positional_call("dartLength", vec![receiver])),
        "length" => Some(length),
        "isEmpty" => Some(eq_zero(length)),
        "isNotEmpty" => Some(ne_zero(length)),
        _ => None,
    }
}

fn eq_zero(expr: Expr) -> Expr {
    super::lower_forms::bin_op("==", expr, Expr::Integer(0), None)
}

fn ne_zero(expr: Expr) -> Expr {
    super::lower_forms::bin_op("!=", expr, Expr::Integer(0), None)
}

fn unwrap_list_element(expr: Expr, message: &str) -> Expr {
    unwrap_result(expr, message)
}

pub(super) fn unwrap_result(expr: Expr, message: &str) -> Expr {
    super::lower_forms::match_success(
        expr,
        None,
        Expr::Identifier("value".to_owned()),
        super::faults::raise(message),
    )
}

fn last_list_element(list: Expr) -> Expr {
    let binder = "__dart#last";
    let len = positional_call("listLength", vec![Expr::Identifier(binder.to_owned())]);
    let index = positional_call("wrapSub", vec![len, Expr::Integer(1)]);
    let get = positional_call("listGet", vec![Expr::Identifier(binder.to_owned()), index]);
    Expr::Block {
        statements: vec![Stmt::Let {
            name: binder.to_owned(),
            mutable: false,
            ty: None,
            value: list,
            doc: None,
            position: None,
        }],
        value: Some(Box::new(unwrap_list_element(get, "Bad state: No element"))),
        position: None,
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_min_max(&mut self, a: Expr, b: Expr, is_min: bool, pos: Position) -> Expr {
        const LHS: &str = "__dart#minmax_a";
        const RHS: &str = "__dart#minmax_b";
        let cmp = super::lower_forms::bin_op(
            if is_min { "<" } else { ">" },
            Expr::Identifier(LHS.to_owned()),
            Expr::Identifier(RHS.to_owned()),
            Some(pos),
        );
        let chosen = crate::desugar::bool_match(
            cmp,
            Expr::Identifier(LHS.to_owned()),
            Expr::Identifier(RHS.to_owned()),
        );
        self.let2_block((LHS, a), (RHS, b), chosen, pos)
    }
}

fn lower_sublist(list: Expr, start: Expr, end: Option<Expr>, pos: Position) -> Expr {
    const XS: &str = "__dart#sublist_xs";
    const ACC: &str = "__dart#sublist_acc";
    const IDX: &str = "__dart#sublist_i";
    let end_expr =
        end.unwrap_or_else(|| positional_call("listLength", vec![Expr::Identifier(XS.to_owned())]));
    let get = positional_call(
        "listGet",
        vec![
            Expr::Identifier(XS.to_owned()),
            Expr::Identifier(IDX.to_owned()),
        ],
    );
    let step_body = super::lower_forms::match_success(
        get,
        None,
        positional_call(
            "listPrepend",
            vec![
                Expr::Identifier(ACC.to_owned()),
                Expr::Identifier("value".to_owned()),
            ],
        ),
        Expr::Identifier(ACC.to_owned()),
    );
    let empty_pos = Position {
        line: pos.line,
        column: pos.column.saturating_add(1),
    };
    let step = Expr::Lambda {
        parameters: vec![
            osprey_ast::Parameter {
                name: ACC.to_owned(),
                ty: None,
                inline_constraint: false,
            },
            osprey_ast::Parameter {
                name: IDX.to_owned(),
                ty: None,
                inline_constraint: false,
            },
        ],
        return_type: None,
        body: Box::new(step_body),
        position: Some(pos),
    };
    let iter = positional_call("range", vec![start, end_expr]);
    let reversed = positional_call(
        "fold",
        vec![iter, Expr::List(Vec::new(), Some(empty_pos)), step],
    );
    Expr::Block {
        statements: vec![Stmt::Let {
            name: XS.to_owned(),
            mutable: false,
            ty: None,
            value: list,
            doc: None,
            position: None,
        }],
        value: Some(Box::new(positional_call("listReverse", vec![reversed]))),
        position: Some(pos),
    }
}
