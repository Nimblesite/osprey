//! Lowering of Dart core `List`/`Iterable`, `String`, and `int.parse` members
//! onto existing Osprey stdlib builtins and `DartError` ([FLAVOR-DART-TYPES]).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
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
                "isNaN" => {
                    let v = self.lower_expr(target);
                    Some(Expr::Binary {
                        op: "!=".to_owned(),
                        left: Box::new(v.clone()),
                        right: Box::new(v),
                        position: None,
                    })
                }
                "isInfinite" => {
                    drop(self.lower_expr(target));
                    Some(Expr::Bool(false))
                }
                "isNegative" => Some(Expr::Binary {
                    op: "<".to_owned(),
                    left: Box::new(self.lower_expr(target)),
                    right: Box::new(Expr::Float(0.0)),
                    position: None,
                }),
                _ => None,
            };
        };
        if let Some(size) = size_builtin(&ty).filter(|_| SIZE_MEMBERS.contains(&field)) {
            return size_member(field, size, self.lower_expr(target));
        }
        if matches!(
            DartType::non_nullable(&ty),
            DartType::Named { name, .. } if matches!(name.as_str(), "double" | "num")
        ) {
            match field {
                "isNaN" => {
                    let v = self.lower_expr(target);
                    return Some(Expr::Binary {
                        op: "!=".to_owned(),
                        left: Box::new(v.clone()),
                        right: Box::new(v),
                        position: None,
                    });
                }
                "isFinite" => {
                    let v = self.lower_expr(target);
                    return Some(Expr::Binary {
                        op: "==".to_owned(),
                        left: Box::new(v.clone()),
                        right: Box::new(v),
                        position: None,
                    });
                }
                "isInfinite" => {
                    drop(self.lower_expr(target));
                    return Some(Expr::Bool(false));
                }
                "isNegative" => {
                    return Some(Expr::Binary {
                        op: "<".to_owned(),
                        left: Box::new(self.lower_expr(target)),
                        right: Box::new(Expr::Float(0.0)),
                        position: None,
                    });
                }
                _ => {}
            }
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
        if let [first, second] = args
            && matches!(target, DartExpr::Ident(name) if name == "math")
            && matches!(field, "min" | "max")
            && first.name.is_none()
            && second.name.is_none()
        {
            let a = self.lower_expr(&first.value);
            let b = self.lower_expr(&second.value);
            return Some(lower_min_max(a, b, field == "min", pos));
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
            "contains" => only.map(|item| {
                let list_expr = self.lower_expr(target);
                let item_expr = self.lower_expr(item);
                let is_prim = elem_ty.as_ref().is_none_or(|t| {
                    matches!(
                        t,
                        DartType::Named { name, .. }
                            if matches!(name.as_str(), "int" | "double" | "num" | "bool" | "String" | "string")
                    )
                });
                if is_prim || self.project.is_none() {
                    positional_call("listContains", vec![list_expr, item_expr])
                } else {
                    let is_key = elem_ty.as_ref().is_some_and(|t| {
                        matches!(
                            DartType::non_nullable(t),
                            DartType::Named { name, .. }
                                if matches!(name.as_str(), "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey")
                        )
                    });
                    let cmp = if is_key {
                        let key_label = |arg: Expr| Expr::Call {
                            function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                                "flutter",
                                "Foundation",
                                "keyLabel",
                            ]))),
                            arguments: vec![arg],
                            named_arguments: Vec::new(),
                        };
                        Expr::Binary {
                            op: "==".to_owned(),
                            left: Box::new(key_label(Expr::Identifier("__dart#el".to_owned()))),
                            right: Box::new(key_label(item_expr)),
                            position: None,
                        }
                    } else {
                        positional_call(
                            "identical",
                            vec![Expr::Identifier("__dart#el".to_owned()), item_expr],
                        )
                    };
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
            }),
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

    pub(super) fn lower_list_callback(&mut self, expr: &DartExpr, elem_ty: Option<&DartType>) -> Expr {
        if let (DartExpr::Lambda { params, body, pos }, Some(elem_ty)) = (expr, elem_ty)
            && let Some(first) = params.first()
            && first.ty.is_none()
        {
            let lowered_params = params.iter().map(|p| self.lower_param(p)).collect();
            let previous = self.install_parameter_types(params);
            drop(
                self.bindings
                    .insert(first.name.clone(), Some(elem_ty.clone())),
            );
            let prev_void = std::mem::replace(&mut self.returns_void, false);
            let prev_double = std::mem::replace(&mut self.returns_double, false);
            let lowered_body = self.lower_fn_body(body, false);
            self.returns_double = prev_double;
            self.returns_void = prev_void;
            self.bindings = previous;
            return Expr::Lambda {
                parameters: lowered_params,
                return_type: None,
                body: Box::new(lowered_body),
                position: Some(*pos),
            };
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
        let filtered = positional_call(
            "filterList",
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
            nullable::raise_error("Bad state: No element")
        };
        let binder = "__dart#found";
        let first = positional_call(
            "listGet",
            vec![Expr::Identifier(binder.to_owned()), Expr::Integer(0)],
        );
        let matched = Expr::Match {
            value: Box::new(first),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: "Success".to_owned(),
                        fields: vec!["value".to_owned()],
                        sub_patterns: Vec::new(),
                    },
                    body: Expr::Identifier("value".to_owned()),
                },
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: "Error".to_owned(),
                        fields: Vec::new(),
                        sub_patterns: Vec::new(),
                    },
                    body: fallback,
                },
            ],
        };
        Some(Expr::Block {
            statements: vec![Stmt::Let {
                name: binder.to_owned(),
                mutable: false,
                ty: None,
                value: filtered,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(matched)),
            position: Some(pos),
        })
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
    let length = positional_call(size, vec![receiver]);
    match field {
        "length" => Some(length),
        "isEmpty" => Some(eq_zero(length)),
        "isNotEmpty" => Some(ne_zero(length)),
        _ => None,
    }
}

fn eq_zero(expr: Expr) -> Expr {
    Expr::Binary {
        op: "==".to_owned(),
        left: Box::new(expr),
        right: Box::new(Expr::Integer(0)),
        position: None,
    }
}

fn ne_zero(expr: Expr) -> Expr {
    Expr::Binary {
        op: "!=".to_owned(),
        left: Box::new(expr),
        right: Box::new(Expr::Integer(0)),
        position: None,
    }
}

fn unwrap_list_element(expr: Expr, message: &str) -> Expr {
    unwrap_result(expr, message)
}

fn unwrap_result(expr: Expr, message: &str) -> Expr {
    Expr::Match {
        value: Box::new(expr),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: Expr::Identifier("value".to_owned()),
            },
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Error".to_owned(),
                    fields: Vec::new(),
                    sub_patterns: Vec::new(),
                },
                body: nullable::raise_error(message),
            },
        ],
    }
}

fn last_list_element(list: Expr) -> Expr {
    let binder = "__dart#last";
    let len = positional_call("listLength", vec![Expr::Identifier(binder.to_owned())]);
    let index = Expr::Binary {
        op: "-".to_owned(),
        left: Box::new(len),
        right: Box::new(Expr::Integer(1)),
        position: None,
    };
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

fn lower_min_max(a: Expr, b: Expr, is_min: bool, pos: Position) -> Expr {
    const LHS: &str = "__dart#minmax_a";
    const RHS: &str = "__dart#minmax_b";
    let cmp = Expr::Binary {
        op: if is_min { "<" } else { ">" }.to_owned(),
        left: Box::new(Expr::Identifier(LHS.to_owned())),
        right: Box::new(Expr::Identifier(RHS.to_owned())),
        position: Some(pos),
    };
    let chosen = crate::desugar::bool_match(
        cmp,
        Expr::Identifier(LHS.to_owned()),
        Expr::Identifier(RHS.to_owned()),
    );
    Expr::Block {
        statements: vec![
            Stmt::Let {
                name: LHS.to_owned(),
                mutable: false,
                ty: None,
                value: a,
                doc: None,
                position: None,
            },
            Stmt::Let {
                name: RHS.to_owned(),
                mutable: false,
                ty: None,
                value: b,
                doc: None,
                position: None,
            },
        ],
        value: Some(Box::new(chosen)),
        position: Some(pos),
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
    let step_body = Expr::Match {
        value: Box::new(get),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: positional_call(
                    "listPrepend",
                    vec![
                        Expr::Identifier(ACC.to_owned()),
                        Expr::Identifier("value".to_owned()),
                    ],
                ),
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                body: Expr::Identifier(ACC.to_owned()),
            },
        ],
    };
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
