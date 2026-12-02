//! Lowering of Dart core `List`/`Iterable`, `String`, and `int.parse` members
//! onto existing Osprey stdlib builtins and `DartError` ([FLAVOR-DART-TYPES]).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
use osprey_ast::{Expr, MatchArm, Pattern, Position, Stmt};

impl Lowerer<'_> {
    /// Lower built-in property reads on Dart `List<T>` and `String` receivers.
    pub(super) fn lower_stdlib_field(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        let ty = self.expression_type_hint(target)?;
        if is_list_type(&ty) {
            return match field {
                "length" => Some(positional_call("listLength", vec![self.lower_expr(target)])),
                "isEmpty" => Some(eq_zero(positional_call(
                    "listLength",
                    vec![self.lower_expr(target)],
                ))),
                "isNotEmpty" => Some(ne_zero(positional_call(
                    "listLength",
                    vec![self.lower_expr(target)],
                ))),
                "first" => {
                    self.raises_null_check = true;
                    let list = self.lower_expr(target);
                    Some(unwrap_list_element(
                        positional_call("listGet", vec![list, Expr::Integer(0)]),
                        "Bad state: No element",
                    ))
                }
                "last" => {
                    self.raises_null_check = true;
                    let list = self.lower_expr(target);
                    Some(last_list_element(list))
                }
                _ => None,
            };
        }
        if is_string_type(&ty) {
            return match field {
                "length" => Some(positional_call("length", vec![self.lower_expr(target)])),
                "isEmpty" => Some(eq_zero(positional_call(
                    "length",
                    vec![self.lower_expr(target)],
                ))),
                "isNotEmpty" => Some(ne_zero(positional_call(
                    "length",
                    vec![self.lower_expr(target)],
                ))),
                _ => None,
            };
        }
        None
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
        let ty = self.expression_type_hint(target)?;
        if !is_list_type(&ty) {
            return None;
        }
        let elem_ty = list_element_of(&ty).cloned();
        match field {
            "where" if args.len() == 1 && args[0].name.is_none() => Some(positional_call(
                "filterList",
                vec![
                    self.lower_expr(target),
                    self.lower_list_callback(&args[0].value, elem_ty.as_ref()),
                ],
            )),
            "map" if args.len() == 1 && args[0].name.is_none() => Some(positional_call(
                "mapList",
                vec![
                    self.lower_expr(target),
                    self.lower_list_callback(&args[0].value, elem_ty.as_ref()),
                ],
            )),
            "contains" if args.len() == 1 && args[0].name.is_none() => Some(positional_call(
                "listContains",
                vec![self.lower_expr(target), self.lower_expr(&args[0].value)],
            )),
            "toList" if args.is_empty() => Some(self.lower_expr(target)),
            "firstWhere" => self.lower_first_where(target, args, elem_ty.as_ref(), pos),
            _ => None,
        }
    }

    fn lower_list_callback(&mut self, expr: &DartExpr, elem_ty: Option<&DartType>) -> Expr {
        if let (
            DartExpr::Lambda { params, body, pos },
            Some(elem_ty),
        ) = (expr, elem_ty)
        {
            if let Some(first) = params.first() {
                if first.ty.is_none() {
                    let lowered_params = params.iter().map(|p| self.lower_param(p)).collect();
                    let previous = self.install_parameter_types(params);
                    let _ = self
                        .bindings
                        .insert(first.name.clone(), Some(elem_ty.clone()));
                    let lowered_body = self.lower_fn_body(body, false);
                    self.bindings = previous;
                    return Expr::Lambda {
                        parameters: lowered_params,
                        return_type: None,
                        body: Box::new(lowered_body),
                        position: Some(*pos),
                    };
                }
            }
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
        let fallback = match or_else {
            Some(cb) => Expr::Call {
                function: Box::new(self.lower_expr(cb)),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            },
            None => {
                self.raises_null_check = true;
                nullable::raise_error("Bad state: No element")
            }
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
    matches!(name.as_str(), "List" | "Iterable")
        .then(|| args.first())
        .flatten()
}

fn is_list_type(ty: &DartType) -> bool {
    matches!(
        ty,
        DartType::Named { name, .. } if matches!(name.as_str(), "List" | "Iterable")
    )
}

fn is_string_type(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if name == "String" && args.is_empty())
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
