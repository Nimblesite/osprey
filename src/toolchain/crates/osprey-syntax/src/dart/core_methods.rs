//! The members of Dart's `List`, `Iterable`, `Set`, `Map` and `Uri`
//! ([FLAVOR-DART-CORE]).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, Parameter, Position, Stmt};

impl Lowerer<'_> {
    /// Extended stdlib property reads (`reversed`, `single`, `firstOrNull`,
    /// `lastOrNull`, `Map.keys`, `Map.values`).
    pub(super) fn lower_core_field(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        let ty = self.expression_type_hint(target)?;
        let DartType::Named { name, .. } = DartType::non_nullable(&ty) else {
            return None;
        };
        if let Some(refused) = self.refuse_unsupported(name, field, Position::default()) {
            return Some(refused);
        }
        match (name.as_str(), field) {
            ("List" | "Iterable" | "Set", "reversed") => Some(positional_call(
                "listReverse",
                vec![self.lower_expr(target)],
            )),
            ("List" | "Iterable" | "Set", "single") => {
                self.raises_null_check = true;
                let list = self.lower_expr(target);
                let one = unwrap_list_item(
                    positional_call("dartListAtMostOne", vec![list]),
                    "Bad state: Too many elements",
                );
                Some(unwrap_list_item(
                    positional_call("listGet", vec![one, Expr::Integer(0)]),
                    "Bad state: No element",
                ))
            }
            ("List" | "Iterable" | "Set", "firstOrNull") if self.project.is_some() => Some(
                positional_call("dartListFirstOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "singleOrNull") if self.project.is_some() => Some(
                positional_call("dartListSingleOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "lastOrNull") if self.project.is_some() => Some(
                positional_call("dartListLastOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "iterator") if self.project.is_some() => Some(
                positional_call("dartIterator", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "nonNulls") if self.project.is_some() => Some(
                positional_call("dartListNonNulls", vec![self.lower_expr(target)]),
            ),
            (
                "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey"
                | "GlobalObjectKey",
                "currentContext" | "currentState",
            ) => {
                drop(self.lower_expr(target));
                Some(nullable::null_expr())
            }
            (
                "Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey"
                | "GlobalObjectKey",
                "value",
            ) if self.project.is_some() => Some(Expr::Call {
                function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                    "flutter",
                    "Foundation",
                    "keyLabel",
                ]))),
                arguments: vec![self.lower_expr(target)],
                named_arguments: Vec::new(),
            }),
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "keys") => {
                Some(self.lower_map_keys(target))
            }
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "values") => {
                Some(positional_call("mapValues", vec![self.lower_expr(target)]))
            }
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "entries")
                if self.project.is_some() =>
            {
                Some(self.lower_map_entries(target))
            }
            _ => None,
        }
    }

    /// `target.field(args)` as a method of a core class. A receiver of no known
    /// type has only the ones every caller can mean.
    pub(super) fn lower_core_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        if let Some(expr) = self.lower_untyped_call(target, field, args, pos) {
            return Some(expr);
        }
        let Some(ty) = self.expression_type_hint(target) else {
            return match (field, args) {
                ("where", [only]) => Some(positional_call(
                    "filterList",
                    vec![self.lower_expr(target), self.lower_expr(&only.value)],
                )),
                ("map", [only]) => Some(positional_call(
                    "mapList",
                    vec![self.lower_expr(target), self.lower_expr(&only.value)],
                )),
                ("toList", []) => Some(self.lower_expr(target)),
                ("replaceFirst" | "trimLeft" | "trimRight", _) => {
                    self.lower_string_call(target, field, args, pos)
                }
                _ => self.refuse_unknown_write(target, field, pos),
            };
        };
        let DartType::Named { name, args: of, .. } = ty.non_nullable() else {
            return None;
        };
        if let Some(refused) = self.refuse_unsupported(name, field, pos) {
            return Some(refused);
        }
        match name.as_str() {
            "List" | "Iterable" | "Set" => {
                self.lower_list_extra_call(target, field, args, of.first(), pos)
            }
            "String" => self.lower_string_call(target, field, args, pos),
            "Map" | "HashMap" | "LinkedHashMap" => self.lower_map_call(target, field, args, pos),
            "Uri" => self.lower_uri_call(target, field, args, pos),
            "int" | "double" => self.lower_number_call(target, field, args, name),
            _ => None,
        }
    }

    /// `items.whereType<T>()`: the items that are a `T`, as `T`s.
    pub(super) fn lower_where_type(
        &mut self,
        items: &DartExpr,
        method: &str,
        type_args: &[DartType],
        pos: Position,
    ) -> Option<Expr> {
        const ITEM: &str = "__dart#typed";
        let ("whereType", [wanted]) = (method, type_args) else {
            return None;
        };
        let ty = self.expression_type_hint(items)?;
        let element = super::stdlib_methods::list_element_of(&ty)?.clone();
        let item = || Box::new(DartExpr::Ident(ITEM.to_owned()));
        let test = DartExpr::Is {
            expr: item(),
            ty: wanted.clone(),
            negated: false,
            pos,
        };
        let cast = DartExpr::Cast {
            expr: item(),
            ty: wanted.clone(),
            pos,
        };
        let [test, cast] =
            [test, cast].map(|body| self.function(&[(ITEM, Some(element.clone()))], body, pos));
        let kept = super::built::method_call(items.clone(), "where", vec![test]);
        Some(self.lower_expr(&super::built::method_call(kept, "map", vec![cast])))
    }

    /// The core methods that need no type of their receiver.
    fn lower_untyped_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match (field, args) {
            // A `Future` is its value ([FLAVOR-DART-ASYNC]).
            ("then", [DartArg { name: None, value }]) => {
                let receiver = self.lower_expr(target);
                let callback = self.lower_expr(value);
                Some(Expr::Call {
                    function: Box::new(callback),
                    arguments: vec![receiver],
                    named_arguments: Vec::new(),
                })
            }
            ("cast", []) => Some(self.lower_expr(target)),
            ("compareTo", _) if self.project.is_some() => self.lower_compare_to(target, args, pos),
            ("indexWhere", [only]) if self.project.is_some() => {
                let operands = [target, &only.value].map(|operand| self.lower_expr(operand));
                Some(positional_call("dartListIndexOfBy", operands.into()))
            }
            ("firstWhereOrNull", [only]) if self.project.is_some() => {
                let operands = [target, &only.value].map(|operand| self.lower_expr(operand));
                let filtered = positional_call("filterList", operands.into());
                Some(positional_call("dartListFirstOrNull", vec![filtered]))
            }
            // `dart:developer` writes to a debugger, never to the program's output.
            ("log", _) if matches!(target, DartExpr::Ident(name) if name == "developer") => {
                Some(unit_expr(pos))
            }
            _ => None,
        }
    }

    fn lower_list_extra_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        elem_ty: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let first_pos = args.iter().find(|a| a.name.is_none()).map(|a| &a.value);
        match field {
            "indexOf" => match args {
                [DartArg { name: None, value }] => self
                    .lower_index_of(target, value, elem_ty, pos)
                    .or_else(|| Some(self.unlowered("`indexOf` of a value of this type", pos))),
                _ => None,
            },
            "union" | "intersection" | "difference" => {
                self.lower_set_algebra(target, field, args, pos)
            }
            "toSet" => Some(self.lower_distinct(target.clone(), elem_ty, pos)),
            "any" | "every" | "expand" if self.project.is_some() => first_pos.map(|cb| {
                let helper = match field {
                    "any" => "dartListAny",
                    "every" => "dartListEvery",
                    _ => "dartListExpand",
                };
                positional_call(
                    helper,
                    vec![
                        self.lower_expr(target),
                        self.lower_list_callback(cb, elem_ty),
                    ],
                )
            }),
            "cast" => Some(self.lower_expr(target)),
            "join" => Some(self.lower_join(target, first_pos, elem_ty, pos)),
            "followedBy" => first_pos.map(|other| {
                positional_call(
                    "listConcat",
                    vec![self.lower_expr(target), self.lower_expr(other)],
                )
            }),
            "take" if self.project.is_some() => first_pos.map(|n| {
                positional_call(
                    "dartListTake",
                    vec![self.lower_expr(target), self.lower_expr(n)],
                )
            }),
            "skip" if self.project.is_some() => first_pos.map(|n| {
                positional_call(
                    "dartListSkip",
                    vec![self.lower_expr(target), self.lower_expr(n)],
                )
            }),
            // `xs.asMap()` is a `List` member only (`Set`/`Iterable` have none).
            "asMap" if args.is_empty() && self.is_plain_list(target) => Some(positional_call(
                "dartListAsMap",
                vec![self.lower_expr(target)],
            )),
            "elementAt" => first_pos.map(|idx| {
                self.raises_null_check = true;
                unwrap_list_item(
                    positional_call(
                        "listGet",
                        vec![self.lower_expr(target), self.lower_expr(idx)],
                    ),
                    "RangeError: index out of range",
                )
            }),
            "fold" => {
                let init_hint = args
                    .first()
                    .and_then(|a| self.expression_type_hint(&a.value));
                let init = args.first().map(|a| self.lower_expr(&a.value))?;
                let combine = args
                    .get(1)
                    .map(|a| self.lower_fold_combine(&a.value, init_hint, elem_ty.cloned()))?;
                Some(positional_call(
                    "foldList",
                    vec![self.lower_expr(target), init, combine],
                ))
            }
            "forEach" => first_pos.map(|cb| self.lower_list_foreach(target, cb, elem_ty, pos)),
            _ => None,
        }
    }

    /// `items.join(separator)`: the text of each item, as `'$item'` shows it.
    fn lower_join(
        &mut self,
        items: &DartExpr,
        separator: Option<&DartExpr>,
        element: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        const ITEM: &str = "__dart#item";
        let is_text =
            |ty: &DartType| matches!(ty, DartType::Named { name, .. } if name == "String");
        let separator = separator
            .cloned()
            .unwrap_or_else(|| DartExpr::Str(String::new()));
        let shown = element.filter(|ty| !is_text(ty)).map(|ty| {
            let text = super::show::interpolate(DartExpr::Ident(ITEM.to_owned()));
            let show = self.function(&[(ITEM, Some(ty.clone()))], text, pos);
            super::built::method_call(items.clone(), "map", vec![show])
        });
        let operands = [shown.as_ref().unwrap_or(items), &separator];
        let operands = operands.map(|operand| self.lower_expr(operand));
        positional_call("join", operands.into())
    }

    /// `m.forEach((k, v) => …)`: the callback on every entry, in key order.
    fn lower_map_for_each(
        &mut self,
        target: &DartExpr,
        callback: &DartExpr,
        pos: Position,
    ) -> Expr {
        let entries = self.lower_map_entries(target);
        let callback = super::lower_context::void_callback(callback);
        let callback = callback.as_ref();
        // The callback's untyped `(k, v)` take the map's key and value types.
        let typed;
        let callback = match (callback, self.expression_type_hint(target)) {
            (DartExpr::Lambda { params, body, pos }, Some(DartType::Named { args, .. }))
                if args.len() == 2 =>
            {
                let mut params = params.clone();
                for (param, ty) in params.iter_mut().zip(&args) {
                    if param.ty.is_none() {
                        param.ty = Some(ty.clone());
                    }
                }
                typed = DartExpr::Lambda {
                    params,
                    body: body.clone(),
                    pos: *pos,
                };
                &typed
            }
            _ => callback,
        };
        let callback = self.lower_expr(callback);
        let entry = || Expr::Identifier("__dart#entry".to_owned());
        let field = |name: &str| Expr::FieldAccess {
            target: Box::new(entry()),
            field: name.to_owned(),
        };
        let body = Expr::Call {
            function: Box::new(Expr::Identifier("__dart#mapCb".to_owned())),
            arguments: vec![field("key"), field("value")],
            named_arguments: Vec::new(),
        };
        let parameter = |name: &str| Parameter {
            name: name.to_owned(),
            ty: None,
            inline_constraint: false,
        };
        let fold = positional_call(
            "foldList",
            vec![
                Expr::Identifier("__dart#mapEntries".to_owned()),
                unit_expr(pos),
                Expr::Lambda {
                    parameters: vec![parameter("_acc"), parameter("__dart#entry")],
                    return_type: None,
                    body: Box::new(body),
                    position: Some(pos),
                },
            ],
        );
        let with_cb = self.let_block("__dart#mapCb", callback, fold, pos);
        self.let_block("__dart#mapEntries", entries, with_cb, pos)
    }

    /// Whether `target` is a plain Dart `List<T>` with the core library in
    /// reach: never a `Set` or `Iterable`, which lack `asMap` in Dart.
    fn is_plain_list(&self, target: &DartExpr) -> bool {
        self.project.is_some()
            && matches!(
                self.expression_type_hint(target).as_ref().map(DartType::non_nullable),
                Some(DartType::Named { name, .. }) if name == "List"
            )
    }

    fn lower_list_foreach(
        &mut self,
        target: &DartExpr,
        cb: &DartExpr,
        elem_ty: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        let list = self.lower_expr(target);
        let cb = super::lower_context::void_callback(cb);
        let callback = self.lower_list_callback(&cb, elem_ty);
        let body = Expr::Call {
            function: Box::new(callback),
            arguments: vec![Expr::Identifier("__dart#el".to_owned())],
            named_arguments: Vec::new(),
        };
        positional_call(
            "foldList",
            vec![
                list,
                unit_expr(pos),
                Expr::Lambda {
                    parameters: vec![
                        Parameter {
                            name: "_acc".to_owned(),
                            ty: None,
                            inline_constraint: false,
                        },
                        Parameter {
                            name: "__dart#el".to_owned(),
                            ty: None,
                            inline_constraint: false,
                        },
                    ],
                    return_type: None,
                    body: Box::new(body),
                    position: Some(pos),
                },
            ],
        )
    }

    fn lower_map_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let first_pos = args.iter().find(|a| a.name.is_none()).map(|a| &a.value);
        match field {
            "containsKey" => first_pos.map(|k| {
                positional_call(
                    "mapContains",
                    vec![self.lower_expr(target), self.lower_key_of(target, k)],
                )
            }),
            "containsValue" => first_pos.map(|v| {
                let vals = positional_call("mapValues", vec![self.lower_expr(target)]);
                positional_call("listContains", vec![vals, self.lower_expr(v)])
            }),
            "map" => {
                let [only] = args else {
                    return None;
                };
                Some(self.lower_map_transform(target, &only.value, pos))
            }
            "forEach" => {
                let [only] = args else {
                    return None;
                };
                Some(self.lower_map_for_each(target, &only.value, pos))
            }
            "cast" => Some(self.lower_expr(target)),
            _ => None,
        }
    }

    fn lower_uri_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match field {
            "toString" if args.is_empty() => {
                let lowered = self.lower_expr(target);
                if matches!(
                    self.expression_type_hint(target),
                    Some(DartType::Nullable(_))
                ) {
                    return Some(nullable::match_present(
                        lowered,
                        None,
                        positional_call("Uri_toString", vec![Expr::Identifier("value".to_owned())]),
                        Expr::Str("null".to_owned()),
                    ));
                }
                Some(positional_call("Uri_toString", vec![lowered]))
            }
            "removeFragment" if args.is_empty() => Some(positional_call(
                "Uri_removeFragment",
                vec![self.lower_expr(target)],
            )),
            "resolve" => args.first().map(|a| {
                positional_call(
                    "Uri_resolve",
                    vec![self.lower_expr(target), self.lower_expr(&a.value)],
                )
            }),
            "resolveUri" => args.first().map(|a| {
                positional_call(
                    "Uri_resolveUri",
                    vec![self.lower_expr(target), self.lower_expr(&a.value)],
                )
            }),
            "replace" => {
                let base = self.lower_expr(target);
                let mut fields = Vec::new();
                for arg in args {
                    if let Some(name) = &arg.name
                        && matches!(
                            name.as_str(),
                            "scheme"
                                | "host"
                                | "port"
                                | "path"
                                | "query"
                                | "fragment"
                                | "pathSegments"
                                | "queryParameters"
                        )
                    {
                        fields.push(FieldAssignment {
                            name: name.clone(),
                            value: self.lower_expr(&arg.value),
                        });
                    }
                }
                if fields.is_empty() {
                    return Some(base);
                }
                let binder = "__dart#uri";
                Some(Expr::Block {
                    statements: vec![Stmt::Let {
                        name: binder.to_owned(),
                        mutable: false,
                        ty: None,
                        value: base,
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(Expr::Update {
                        record: binder.to_owned(),
                        fields,
                    })),
                    position: Some(pos),
                })
            }
            _ => None,
        }
    }
}

fn unit_expr(pos: Position) -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: None,
        position: Some(pos),
    }
}

fn unwrap_list_item(call: Expr, message: &str) -> Expr {
    super::stdlib_methods::unwrap_result(call, message)
}
