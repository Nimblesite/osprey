//! Dart operator declarations mapped to ordinary Osprey instance methods
//! named `operator X`, and the `<` and `==` families' dispatch to them.
use super::ast::{DartClass, DartExpr, DartFn, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Expr;

const INDEX_GET: &str = "__dart.indexGet";
const INDEX_SET: &str = "__dart.indexSet";
pub(super) const EQUALITY: &str = "operator ==";

/// The overridable operators as the token after `operator` and the name of
/// the method they become.
const OPERATORS: &[(TokenKind, &str)] = &[
    (TokenKind::Plus, "+"),
    (TokenKind::Minus, "-"),
    (TokenKind::Star, "*"),
    (TokenKind::Slash, "/"),
    (TokenKind::TildeSlash, "~/"),
    (TokenKind::Percent, "%"),
    (TokenKind::Lt, "<"),
    (TokenKind::LtEq, "<="),
    (TokenKind::Gt, ">"),
    (TokenKind::GtEq, ">="),
    (TokenKind::EqEq, "=="),
    (TokenKind::Amp, "&"),
    (TokenKind::Pipe, "|"),
    (TokenKind::Caret, "^"),
    (TokenKind::Tilde, "~"),
];

/// The method a comparison becomes when its receiver's class declares it.
fn ordering_method(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "<" => "operator <",
        "<=" => "operator <=",
        ">" => "operator >",
        ">=" => "operator >=",
        _ => return None,
    })
}

impl Parser {
    /// `operator X(…)`: the method name of an operator declaration, or `None`
    /// when no operator follows `operator`. Unary minus is `operator unary-`
    /// and index access `operator []` / `operator []=`.
    pub(super) fn parse_operator_name(&mut self) -> Option<String> {
        if !self.at_word("operator") {
            return None;
        }
        let (width, operator) = match self.peek_at(1)? {
            TokenKind::Minus if self.peek_at(2) == Some(&TokenKind::LParen) => (2, "unary-"),
            TokenKind::LBracket if self.peek_at(2) == Some(&TokenKind::RBracket) => {
                if self.peek_at(3) == Some(&TokenKind::Eq) {
                    (4, "[]=")
                } else {
                    (3, "[]")
                }
            }
            token => (2, OPERATORS.iter().find(|(k, _)| k == token)?.1),
        };
        self.idx += width;
        Some(match operator {
            "[]" => INDEX_GET.to_owned(),
            "[]=" => INDEX_SET.to_owned(),
            _ => format!("operator {operator}"),
        })
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_index_operator(
        &mut self,
        receiver: &DartExpr,
        index: &DartExpr,
        value: Option<&DartExpr>,
    ) -> Option<Expr> {
        let operator = if value.is_some() {
            INDEX_SET
        } else {
            INDEX_GET
        };
        let method = self.index_operator_name(receiver, operator)?;
        let target = Box::new(self.lower_expr(receiver));
        let arguments = std::iter::once(index)
            .chain(value)
            .map(|operand| self.lower_expr(operand))
            .collect();
        Some(Expr::MethodCall {
            target,
            method,
            arguments,
            named_arguments: Vec::new(),
        })
    }

    fn index_operator_name(&self, receiver: &DartExpr, method: &str) -> Option<String> {
        let project = self.project?;
        let declared = self.expression_type_hint(receiver);
        let class = match &declared {
            Some(DartType::Named { name, .. }) => Some(name.as_str()),
            None if matches!(receiver, DartExpr::Field { .. }) => receiver_class(project, receiver),
            Some(_) | None => None,
        }?;
        let (owner, _) = project
            .instantiated_ancestors(class)
            .into_iter()
            .rev()
            .find(|(owner, _)| {
                owner
                    .methods
                    .iter()
                    .any(|candidate| !candidate.is_static && candidate.name == method)
            })?;
        if project.vtable_bases.contains_key(class) || project.vtable_root_of(class).is_some() {
            return Some(method.to_owned());
        }
        scoped_index_operator(&owner.name, method)
    }

    /// A method of `owner` lowered as its [`receiver_typed_equality`] override.
    pub(super) fn receiver_typed_equality(
        &self,
        owner: Option<&str>,
        method: &DartFn,
    ) -> Option<DartFn> {
        let project = self.project?;
        let (_, class) = project.classes.get(owner?)?;
        receiver_typed_equality(project, class, method)
    }

    /// `a == b` / `a != b` where both operands are the same class and it
    /// declares a [`receiver_typed_equality`] override, or where operands are
    /// nullable (`Option<T>`) or non-primitive comparable types.
    pub(super) fn lower_equality_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
    ) -> Option<Expr> {
        if operator != "==" && operator != "!=" {
            return None;
        }
        if matches!(left, DartExpr::Null) || matches!(right, DartExpr::Null) {
            return None;
        }
        if matches!(left, DartExpr::Ident(n) if n == "super") {
            let rhs = self.lower_expr(right);
            let eq = super::lower_forms::positional_call(
                "identical",
                vec![Expr::Identifier("this".to_owned()), rhs],
            );
            return Some(super::lower_forms::negate_if(operator == "!=", eq));
        }
        let left_ty = self.expression_type_hint(left);
        let right_ty = self.expression_type_hint(right);
        let is_float_ty = |t: &Option<DartType>| {
            t.as_ref().is_some_and(|ty| {
                matches!(ty, DartType::Named { name, .. } if matches!(name.as_str(), "double" | "num"))
            })
        };
        let is_int_lit = |e: &DartExpr| matches!(e, DartExpr::Int(_));
        if (is_float_ty(&left_ty) && is_int_lit(right))
            || (is_float_ty(&right_ty) && is_int_lit(left))
        {
            let l_expr = self.lower_numeric_arg(left, true);
            let r_expr = self.lower_numeric_arg(right, true);
            return Some(Expr::Binary {
                op: operator.to_owned(),
                left: Box::new(l_expr),
                right: Box::new(r_expr),
                position: None,
            });
        }
        let left_null = matches!(left_ty, Some(DartType::Nullable(_)));
        let right_null = matches!(right_ty, Some(DartType::Nullable(_)));
        if let Some(expr) = self.lower_nullable_equality(
            operator,
            left,
            right,
            left_ty.as_ref(),
            right_ty.as_ref(),
            left_null,
            right_null,
        ) {
            return Some(expr);
        }
        let project = self.project?;
        if let (
            Some(DartType::Named { name, args, .. }),
            Some(DartType::Named {
                name: other,
                args: other_args,
                ..
            }),
        ) = (&left_ty, &right_ty)
            && let Some((_, class)) = project.classes.get(name)
        {
            let overrides = class
                .methods
                .iter()
                .any(|method| receiver_typed_equality(project, class, method).is_some());
            if overrides && other == name && args.is_empty() && other_args.is_empty() {
                let call = Expr::MethodCall {
                    target: Box::new(self.lower_expr(left)),
                    method: self.receiver_member(left, EQUALITY),
                    arguments: vec![self.lower_expr(right)],
                    named_arguments: Vec::new(),
                };
                return Some(super::lower_forms::negate_if(operator == "!=", call));
            }
        }
        let some_ty = left_ty.or(right_ty)?;
        let named_ty = DartType::non_nullable(&some_ty).clone();
        if is_key_type(&named_ty) {
            let eq = key_label_eq(self.lower_expr(left), self.lower_expr(right));
            return Some(super::lower_forms::negate_if(operator == "!=", eq));
        }
        if let Some(helper) = if needs_structural_eq(&named_ty) {
            Some("structuralEquals")
        } else if needs_identity_eq(project, &named_ty) {
            Some("identical")
        } else {
            None
        } {
            let eq = super::lower_forms::positional_call(
                helper,
                vec![self.lower_expr(left), self.lower_expr(right)],
            );
            return Some(super::lower_forms::negate_if(operator == "!=", eq));
        }
        None
    }

    #[expect(clippy::too_many_arguments)]
    fn lower_nullable_equality(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
        left_ty: Option<&DartType>,
        right_ty: Option<&DartType>,
        left_null: bool,
        right_null: bool,
    ) -> Option<Expr> {
        if !left_null && !right_null {
            return None;
        }
        let l_expr = self.lower_expr(left);
        let r_expr = self.lower_expr(right);
        let inner_ty = left_ty
            .map(DartType::non_nullable)
            .or_else(|| right_ty.map(DartType::non_nullable));
        let is_key = inner_ty.is_some_and(is_key_type);
        let use_structural = !is_key && inner_ty.is_some_and(needs_structural_eq);
        let use_identity = !is_key
            && !use_structural
            && self
                .project
                .is_some_and(|p| inner_ty.is_some_and(|t| needs_identity_eq(p, t)));
        let cmp = |a: Expr, b: Expr| {
            if is_key {
                key_label_eq(a, b)
            } else if use_structural {
                super::lower_forms::positional_call("structuralEquals", vec![a, b])
            } else if use_identity {
                super::lower_forms::positional_call("identical", vec![a, b])
            } else {
                super::lower_forms::bin_op("==", a, b, None)
            }
        };
        let eq = match (left_null, right_null) {
            (true, true) => {
                let inner = super::nullable::match_present(
                    r_expr.clone(),
                    Some(osprey_ast::Pattern::Binding("__dart#eqR".to_owned())),
                    cmp(
                        Expr::Identifier("__dart#eqL".to_owned()),
                        Expr::Identifier("__dart#eqR".to_owned()),
                    ),
                    Expr::Bool(false),
                );
                let both_null = super::nullable::match_present(
                    r_expr,
                    Some(osprey_ast::Pattern::Wildcard),
                    Expr::Bool(false),
                    Expr::Bool(true),
                );
                super::nullable::match_present(
                    l_expr,
                    Some(osprey_ast::Pattern::Binding("__dart#eqL".to_owned())),
                    inner,
                    both_null,
                )
            }
            (true, false) => super::nullable::match_present(
                l_expr,
                Some(osprey_ast::Pattern::Binding("__dart#eqL".to_owned())),
                cmp(Expr::Identifier("__dart#eqL".to_owned()), r_expr),
                Expr::Bool(false),
            ),
            (false, true) => super::nullable::match_present(
                r_expr,
                Some(osprey_ast::Pattern::Binding("__dart#eqR".to_owned())),
                cmp(l_expr, Expr::Identifier("__dart#eqR".to_owned())),
                Expr::Bool(false),
            ),
            (false, false) => return None,
        };
        Some(super::lower_forms::negate_if(operator == "!=", eq))
    }

    pub(super) fn lower_ordering_operator(
        &mut self,
        operator: &str,
        left: &DartExpr,
        right: &DartExpr,
    ) -> Option<Expr> {
        let method = ordering_method(operator)?;
        let project = self.project?;
        let hint_name =
            self.expression_type_hint(left)
                .and_then(|ty| match DartType::non_nullable(&ty) {
                    DartType::Named { name, .. } => Some(name.clone()),
                    _ => None,
                });
        let owner_name = hint_name
            .as_deref()
            .or_else(|| receiver_class(project, left))?;
        let (_, class) = project.classes.get(owner_name)?;
        if !class
            .methods
            .iter()
            .any(|method_decl| method_decl.name == method)
        {
            return None;
        }
        let method = self.receiver_member(left, method);
        Some(Expr::MethodCall {
            target: Box::new(self.lower_expr(left)),
            method,
            arguments: vec![self.lower_expr(right)],
            named_arguments: Vec::new(),
        })
    }
}

/// [FLAVOR-DART-EQUALITY] `operator ==(Object other)` on a non-generic class
/// outside a vtable family, with `other` typed as the class itself. Equality
/// dispatch reaches it only with an operand of that class, so `other is C`
/// and `other.field` are decided against the class, never an erased `any`.
pub(super) fn receiver_typed_equality(
    project: &ProjectIndex,
    class: &DartClass,
    method: &DartFn,
) -> Option<DartFn> {
    if method.name != EQUALITY
        || method.is_static
        || !class.type_params.is_empty()
        || project.vtable_family(&class.name).is_some()
    {
        return None;
    }
    let [param] = method.params.as_slice() else {
        return None;
    };
    let erased = match &param.ty {
        None => true,
        Some(DartType::Named { name, args, .. }) => name == "Object" && args.is_empty(),
        Some(_) => false,
    };
    if !erased || param.is_named || param.is_optional {
        return None;
    }
    let mut typed = method.clone();
    let typed_param = typed.params.first_mut()?;
    typed_param.ty = Some(DartType::Named {
        name: class.name.clone(),
        args: Vec::new(),
        pos: method.pos,
    });
    Some(typed)
}

impl ProjectIndex {
    /// Whether `==` between two objects of `class` runs its own `==`.
    pub(super) fn compares_itself(&self, class: &str) -> bool {
        self.classes.get(class).is_some_and(|(_, class)| {
            let mut methods = class.methods.iter();
            methods.any(|method| receiver_typed_equality(self, class, method).is_some())
        })
    }
}

pub(super) fn scoped_index_operator(class: &str, method: &str) -> Option<String> {
    matches!(method, INDEX_GET | INDEX_SET).then(|| format!("{class}_{method}"))
}

fn receiver_class<'a>(project: &'a ProjectIndex, expr: &'a DartExpr) -> Option<&'a str> {
    match expr {
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Ident(name) if project.classes.contains_key(name) => Some(name),
            _ => None,
        },
        DartExpr::Field { target, field } => {
            let DartExpr::Ident(owner) = target.as_ref() else {
                return None;
            };
            let (_, class) = project.classes.get(owner)?;
            let declared = class
                .fields
                .iter()
                .find(|f| f.is_static && f.name == *field)?
                .ty
                .as_ref()?;
            let DartType::Named { name, .. } = declared else {
                return None;
            };
            Some(name)
        }
        _ => None,
    }
}

fn is_structural_leaf(ty: &DartType) -> bool {
    matches!(
        ty,
        DartType::Named { name, .. }
            if matches!(
                name.as_str(),
                "int" | "double" | "num" | "bool" | "String" | "string"
            )
    )
}

fn is_key_type(ty: &DartType) -> bool {
    let DartType::Named { name, .. } = DartType::non_nullable(ty) else {
        return false;
    };
    matches!(
        name.as_str(),
        "Key" | "ValueKey" | "GlobalKey" | "UniqueKey" | "LocalKey" | "GlobalObjectKey"
    )
}

pub(super) fn key_label_eq(a: Expr, b: Expr) -> Expr {
    let key_label = |arg: Expr| Expr::Call {
        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
            "flutter",
            "Foundation",
            "keyLabel",
        ]))),
        arguments: vec![arg],
        named_arguments: Vec::new(),
    };
    super::lower_forms::bin_op("==", key_label(a), key_label(b), None)
}

fn needs_identity_eq(project: &ProjectIndex, ty: &DartType) -> bool {
    let DartType::Named { name, args, .. } = DartType::non_nullable(ty) else {
        return false;
    };
    if matches!(name.as_str(), "List" | "Set" | "Iterable") {
        return args.first().is_some_and(|e| !is_structural_leaf(e));
    }
    if matches!(
        name.as_str(),
        "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap"
    ) {
        return args.get(1).is_some_and(|v| !is_structural_leaf(v));
    }
    project.vtable_family(name).is_some()
        || matches!(
            name.as_str(),
            "Object"
                | "dynamic"
                | "RouteInformation"
                | "RouteMatchList"
                | "GoRouterState"
                | "GoException"
                | "Completer"
                | "Level"
                | "LinkTarget"
                | "FlutterView"
        )
}

fn needs_structural_eq(ty: &DartType) -> bool {
    let DartType::Named { name, args, .. } = DartType::non_nullable(ty) else {
        return false;
    };
    match name.as_str() {
        "Uri" | "AdaptiveWindowType" | "Duration" | "Size" | "Offset" | "EdgeInsets" => true,
        "List" | "Set" | "Iterable" => args.first().is_some_and(is_structural_leaf),
        "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => {
            args.get(1).is_some_and(is_structural_leaf)
        }
        _ => false,
    }
}
