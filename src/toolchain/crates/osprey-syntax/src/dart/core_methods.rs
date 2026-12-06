//! Extended Dart `List`/`Iterable`/`Set`, `Map`, `Uri`, `StringBuffer`,
//! `RegExp`, and `Completer` member lowering ([FLAVOR-DART-TYPES]).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Parameter, Pattern, Position, Stmt};

impl Lowerer<'_> {
    /// Extended stdlib property reads (`reversed`, `single`, `firstOrNull`,
    /// `lastOrNull`, `Map.keys`, `Map.values`, `StringBuffer.isEmpty`).
    pub(super) fn lower_core_field(&mut self, target: &DartExpr, field: &str) -> Option<Expr> {
        let ty = self.expression_type_hint(target)?;
        let DartType::Named { name, .. } = DartType::non_nullable(&ty) else {
            return None;
        };
        match (name.as_str(), field) {
            ("List" | "Iterable" | "Set", "reversed") => {
                Some(positional_call("listReverse", vec![self.lower_expr(target)]))
            }
            ("List" | "Iterable" | "Set", "single") => {
                self.raises_null_check = true;
                let list = self.lower_expr(target);
                Some(unwrap_list_item(
                    positional_call("listGet", vec![list, Expr::Integer(0)]),
                    "Bad state: No element",
                ))
            }
            ("List" | "Iterable" | "Set", "firstOrNull") if self.project.is_some() => Some(
                positional_call("dartListFirstOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "lastOrNull") if self.project.is_some() => Some(
                positional_call("dartListLastOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "singleOrNull") if self.project.is_some() => Some(
                positional_call("dartListFirstOrNull", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "iterator") if self.project.is_some() => Some(
                positional_call("dartIterator", vec![self.lower_expr(target)]),
            ),
            ("List" | "Iterable" | "Set", "nonNulls") if self.project.is_some() => Some(
                positional_call("dartListNonNulls", vec![self.lower_expr(target)]),
            ),
            ("Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey", "currentContext" | "currentState") => {
                drop(self.lower_expr(target));
                Some(nullable::null_expr())
            }
            ("Key" | "LocalKey" | "ValueKey" | "GlobalKey" | "UniqueKey" | "ObjectKey" | "GlobalObjectKey", "value")
                if self.project.is_some() =>
            {
                Some(Expr::Call {
                    function: Box::new(Expr::Path(osprey_ast::SymbolPath::new([
                        "flutter",
                        "Foundation",
                        "keyLabel",
                    ]))),
                    arguments: vec![self.lower_expr(target)],
                    named_arguments: Vec::new(),
                })
            }
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "keys") => {
                Some(positional_call("mapKeys", vec![self.lower_expr(target)]))
            }
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "values") => {
                Some(positional_call("mapValues", vec![self.lower_expr(target)]))
            }
            ("Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap", "entries")
                if self.project.is_some() =>
            {
                Some(positional_call(
                    "dartMapEntries",
                    vec![self.lower_expr(target)],
                ))
            }
            ("StringBuffer", "isEmpty") => Some(Expr::Binary {
                op: "==".to_owned(),
                left: Box::new(positional_call(
                    "length",
                    vec![Expr::FieldAccess {
                        target: Box::new(self.lower_expr(target)),
                        field: "content".to_owned(),
                    }],
                )),
                right: Box::new(Expr::Integer(0)),
                position: None,
            }),
            ("StringBuffer", "isNotEmpty") => Some(Expr::Binary {
                op: ">".to_owned(),
                left: Box::new(positional_call(
                    "length",
                    vec![Expr::FieldAccess {
                        target: Box::new(self.lower_expr(target)),
                        field: "content".to_owned(),
                    }],
                )),
                right: Box::new(Expr::Integer(0)),
                position: None,
            }),
            ("RegExpMatch", "groupCount") => Some(positional_call(
                "listLength",
                vec![Expr::FieldAccess {
                    target: Box::new(self.lower_expr(target)),
                    field: "groups".to_owned(),
                }],
            )),
            _ => None,
        }
    }

    /// Extended stdlib method calls across `List`, `Map`, `Uri`, `StringBuffer`,
    /// `RegExp`, `Completer`, and `StreamController`.
    pub(super) fn lower_core_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        // Multi-arg `Future.then(onValue, {onError})` and `catchError`
        if field == "then"
            && let Some(first) = args.iter().find(|a| a.name.is_none())
        {
            let receiver = self.lower_expr(target);
            let callback = self.lower_expr(&first.value);
            return Some(Expr::Call {
                function: Box::new(callback),
                arguments: vec![receiver],
                named_arguments: Vec::new(),
            });
        }
        if field == "catchError" {
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(self.lower_expr(target));
        }
        if matches!(target, DartExpr::Ident(n) if n == "developer") && field == "log" {
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(unit_expr(pos));
        }
        if matches!(target, DartExpr::Ident(n) if n == "json") && matches!(field, "encode" | "decode") {
            let arg = args.first().map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(&a.value));
            if field == "encode" {
                return Some(positional_call("toString", vec![arg]));
            }
            return Some(arg);
        }
        if field == "nextInt" {
            drop(self.lower_expr(target));
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(Expr::Integer(0));
        }
        if field == "whereType" {
            drop(self.lower_expr(target));
            return Some(Expr::List(Vec::new(), Some(pos)));
        }
        if field == "cast" && args.is_empty() {
            return Some(self.lower_expr(target));
        }
        if field == "listen" {
            drop(self.lower_expr(target));
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(Expr::TypeConstructor {
                name: "StreamSubscription".to_owned(),
                type_args: Vec::new(),
                fields: vec![FieldAssignment {
                    name: "active".to_owned(),
                    value: Expr::Bool(true),
                }],
            });
        }
        if field == "cancel" && args.is_empty() {
            drop(self.lower_expr(target));
            return Some(unit_expr(pos));
        }
        if field == "complete" || field == "completeError" {
            drop(self.lower_expr(target));
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(unit_expr(pos));
        }
        if field == "compareTo" && self.project.is_some() {
            let lhs = self.lower_expr(target);
            let rhs = args
                .first()
                .map_or_else(nullable::null_expr, |a| self.lower_expr(&a.value));
            return Some(positional_call("dartCompareTo", vec![lhs, rhs]));
        }
        if field == "push"
            && matches!(target, DartExpr::Field { field: f, .. } if f == "channelBuffers")
        {
            drop(self.lower_expr(target));
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(unit_expr(pos));
        }
        if field == "encodeMethodCall" && self.project.is_some() {
            drop(self.lower_expr(target));
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(Expr::TypeConstructor {
                name: "ByteData".to_owned(),
                type_args: Vec::new(),
                fields: vec![FieldAssignment {
                    name: "lengthInBytes".to_owned(),
                    value: Expr::Integer(0),
                }],
            });
        }
        if field == "indexWhere" && self.project.is_some() {
            let list = self.lower_expr(target);
            if let Some(pred) = args.first().map(|a| self.lower_expr(&a.value)) {
                return Some(positional_call("dartListIndexOfBy", vec![list, pred]));
            }
        }
        if field == "firstWhereOrNull" && self.project.is_some() {
            let list = self.lower_expr(target);
            if let Some(pred) = args.first().map(|a| self.lower_expr(&a.value)) {
                let filtered = positional_call("filterList", vec![list, pred]);
                return Some(positional_call("dartListFirstOrNull", vec![filtered]));
            }
        }
        if field == "replaceFirst" && args.len() >= 2 {
            let s = self.lower_expr(target);
            let from = self.lower_expr(&args[0].value);
            let to = self.lower_expr(&args[1].value);
            let binder = "__dart#rf";
            let call = positional_call(
                "replace",
                vec![Expr::Identifier(binder.to_owned()), from, to],
            );
            return Some(Expr::Block {
                statements: vec![Stmt::Let {
                    name: binder.to_owned(),
                    mutable: false,
                    ty: None,
                    value: s,
                    doc: None,
                    position: Some(pos),
                }],
                value: Some(Box::new(crate::desugar::result_default(
                    call,
                    Expr::Identifier(binder.to_owned()),
                ))),
                position: Some(pos),
            });
        }
        if field == "convert" && args.len() == 1 {
            drop(self.lower_expr(target));
            return Some(self.lower_expr(&args[0].value));
        }
        if matches!(field, "encode" | "decode") && args.len() == 1 {
            drop(self.lower_expr(target));
            return Some(self.lower_expr(&args[0].value));
        }
        if field == "moveNext" && args.is_empty() {
            drop(self.lower_expr(target));
            return Some(Expr::Bool(false));
        }
        if matches!(field, "trimLeft" | "trimRight") && args.is_empty() {
            return Some(positional_call("trim", vec![self.lower_expr(target)]));
        }
        if field == "replaceFirstMapped" && args.len() >= 2 {
            for arg in args {
                drop(self.lower_expr(&arg.value));
            }
            return Some(self.lower_expr(target));
        }
        if field == "lastIndexOf" && args.len() >= 1 && self.project.is_some() {
            let is_str = self.expression_type_hint(target).is_some_and(|t| {
                matches!(DartType::non_nullable(&t), DartType::Named { name, .. } if name == "String")
            });
            if is_str {
                let s = self.lower_expr(target);
                let pat = self.lower_expr(&args[0].value);
                for extra in args.iter().skip(1) {
                    drop(self.lower_expr(&extra.value));
                }
                return Some(Expr::Match {
                    value: Box::new(positional_call("indexOf", vec![s, pat])),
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
                            pattern: Pattern::Wildcard,
                            body: Expr::Integer(-1),
                        },
                    ],
                });
            }
        }
        let Some(ty) = self.expression_type_hint(target) else {
            return match field {
                "where" if args.len() == 1 => Some(positional_call(
                    "filterList",
                    vec![self.lower_expr(target), self.lower_expr(&args[0].value)],
                )),
                "map" if args.len() == 1 => Some(positional_call(
                    "mapList",
                    vec![self.lower_expr(target), self.lower_expr(&args[0].value)],
                )),
                "toList" | "toSet" if args.is_empty() => Some(self.lower_expr(target)),
                "addAll" | "insert" | "removeWhere" | "add" | "clear" => {
                    drop(self.lower_expr(target));
                    for arg in args {
                        drop(self.lower_expr(&arg.value));
                    }
                    Some(unit_expr(pos))
                }
                _ => None,
            };
        };
        let DartType::Named { name, args: ty_args, .. } = DartType::non_nullable(&ty) else {
            return None;
        };
        let elem_ty = ty_args.first().cloned();
        match name.as_str() {
            "List" | "Iterable" | "Set" => {
                self.lower_list_extra_call(target, field, args, elem_ty.as_ref(), pos)
            }
            "String" => self.lower_string_call(target, field, args, pos),
            "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => {
                self.lower_map_call(target, field, args, pos)
            }
            "Uri" => self.lower_uri_call(target, field, args, pos),
            "StringBuffer" => self.lower_string_buffer_call(target, field, args, pos),
            "RegExp" => self.lower_regexp_call(target, field, args, pos),
            "RegExpMatch" => self.lower_regexp_match_call(target, field, args, pos),
            "Completer" | "StreamController" => self.lower_async_ctrl_call(target, field, args, pos),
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
            "indexOf" | "lastIndexOf" if self.project.is_some() => first_pos.map(|item| {
                positional_call(
                    "dartListIndexOf",
                    vec![self.lower_expr(target), self.lower_expr(item)],
                )
            }),
            "any" if self.project.is_some() => first_pos.map(|cb| {
                positional_call(
                    "dartListAny",
                    vec![
                        self.lower_expr(target),
                        self.lower_list_callback(cb, elem_ty),
                    ],
                )
            }),
            "every" if self.project.is_some() => first_pos.map(|cb| {
                positional_call(
                    "dartListEvery",
                    vec![
                        self.lower_expr(target),
                        self.lower_list_callback(cb, elem_ty),
                    ],
                )
            }),
            "expand" if self.project.is_some() => first_pos.map(|cb| {
                positional_call(
                    "dartListExpand",
                    vec![
                        self.lower_expr(target),
                        self.lower_list_callback(cb, elem_ty),
                    ],
                )
            }),
            "cast" | "toSet" => Some(self.lower_expr(target)),
            "join" => {
                let sep = first_pos
                    .map_or_else(|| Expr::Str(String::new()), |a| self.lower_expr(a));
                Some(positional_call("join", vec![self.lower_expr(target), sep]))
            }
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
                let init = args.first().map(|a| self.lower_expr(&a.value))?;
                let combine = args.get(1).map(|a| self.lower_expr(&a.value))?;
                Some(positional_call(
                    "foldList",
                    vec![self.lower_expr(target), init, combine],
                ))
            }
            "forEach" => first_pos.map(|cb| {
                let list = self.lower_expr(target);
                let callback = self.lower_list_callback(cb, elem_ty);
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
            }),
            "removeLast" => {
                self.raises_null_check = true;
                let list = self.lower_expr(target);
                let len = positional_call("listLength", vec![list.clone()]);
                let last_idx = Expr::Binary {
                    op: "-".to_owned(),
                    left: Box::new(len),
                    right: Box::new(Expr::Integer(1)),
                    position: Some(pos),
                };
                Some(unwrap_list_item(
                    positional_call("listGet", vec![list, last_idx]),
                    "RangeError: list is empty",
                ))
            }
            "sort" | "setRange" | "insert" | "clear" | "addAll" | "add" | "remove"
            | "removeWhere" => {
                drop(self.lower_expr(target));
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                if field == "remove" {
                    Some(Expr::Bool(false))
                } else {
                    Some(unit_expr(pos))
                }
            }
            _ => None,
        }
    }

    fn lower_string_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let pos_args: Vec<&DartExpr> = args
            .iter()
            .filter(|a| a.name.is_none())
            .map(|a| &a.value)
            .collect();
        match field {
            "substring" => match pos_args.as_slice() {
                [start] => {
                    let s = self.lower_expr(target);
                    let st = self.lower_expr(start);
                    let binder = "__dart#sub";
                    let sub = positional_call(
                        "substring",
                        vec![
                            Expr::Identifier(binder.to_owned()),
                            st,
                            positional_call("length", vec![Expr::Identifier(binder.to_owned())]),
                        ],
                    );
                    Some(Expr::Block {
                        statements: vec![Stmt::Let {
                            name: binder.to_owned(),
                            mutable: false,
                            ty: None,
                            value: s,
                            doc: None,
                            position: Some(pos),
                        }],
                        value: Some(Box::new(crate::desugar::result_default(
                            sub,
                            Expr::Str(String::new()),
                        ))),
                        position: Some(pos),
                    })
                }
                [start, end] => {
                    let sub = positional_call(
                        "substring",
                        vec![
                            self.lower_expr(target),
                            self.lower_expr(start),
                            self.lower_expr(end),
                        ],
                    );
                    Some(crate::desugar::result_default(
                        sub,
                        Expr::Str(String::new()),
                    ))
                }
                _ => None,
            },
            "indexOf" => match pos_args.as_slice() {
                [pat] => Some(crate::desugar::result_default(
                    positional_call(
                        "indexOf",
                        vec![self.lower_expr(target), self.lower_expr(pat)],
                    ),
                    Expr::Integer(-1),
                )),
                [pat, start] => {
                    let s = self.lower_expr(target);
                    let p = self.lower_expr(pat);
                    let st = self.lower_expr(start);
                    let s_name = "__dart#idx_s";
                    let st_name = "__dart#idx_st";
                    let tail = crate::desugar::result_default(
                        positional_call(
                            "substring",
                            vec![
                                Expr::Identifier(s_name.to_owned()),
                                Expr::Identifier(st_name.to_owned()),
                                positional_call(
                                    "length",
                                    vec![Expr::Identifier(s_name.to_owned())],
                                ),
                            ],
                        ),
                        Expr::Str(String::new()),
                    );
                    let found = Expr::Match {
                        value: Box::new(positional_call("indexOf", vec![tail, p])),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::Constructor {
                                    name: "Success".to_owned(),
                                    fields: vec!["value".to_owned()],
                                    sub_patterns: Vec::new(),
                                },
                                body: Expr::Binary {
                                    op: "+".to_owned(),
                                    left: Box::new(Expr::Identifier("value".to_owned())),
                                    right: Box::new(Expr::Identifier(st_name.to_owned())),
                                    position: Some(pos),
                                },
                            },
                            MatchArm {
                                pattern: Pattern::Wildcard,
                                body: Expr::Integer(-1),
                            },
                        ],
                    };
                    Some(Expr::Block {
                        statements: vec![
                            Stmt::Let {
                                name: s_name.to_owned(),
                                mutable: false,
                                ty: None,
                                value: s,
                                doc: None,
                                position: Some(pos),
                            },
                            Stmt::Let {
                                name: st_name.to_owned(),
                                mutable: false,
                                ty: None,
                                value: st,
                                doc: None,
                                position: Some(pos),
                            },
                        ],
                        value: Some(Box::new(found)),
                        position: Some(pos),
                    })
                }
                _ => None,
            },
            "split" => pos_args.first().map(|sep| {
                crate::desugar::result_default(
                    positional_call(
                        "split",
                        vec![self.lower_expr(target), self.lower_expr(sep)],
                    ),
                    Expr::List(Vec::new(), Some(pos)),
                )
            }),
            "startsWith" if pos_args.len() == 2 => {
                let s = self.lower_expr(target);
                let pat = self.lower_expr(pos_args[0]);
                let idx = self.lower_expr(pos_args[1]);
                let binder = "__dart#sw";
                let tail = crate::desugar::result_default(
                    positional_call(
                        "substring",
                        vec![
                            Expr::Identifier(binder.to_owned()),
                            idx,
                            positional_call("length", vec![Expr::Identifier(binder.to_owned())]),
                        ],
                    ),
                    Expr::Str(String::new()),
                );
                Some(Expr::Block {
                    statements: vec![Stmt::Let {
                        name: binder.to_owned(),
                        mutable: false,
                        ty: None,
                        value: s,
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(positional_call("startsWith", vec![tail, pat]))),
                    position: Some(pos),
                })
            }
            "replaceAll" if pos_args.len() == 2 => Some(positional_call(
                "replace",
                vec![
                    self.lower_expr(target),
                    self.lower_expr(pos_args[0]),
                    self.lower_expr(pos_args[1]),
                ],
            )),
            _ => None,
        }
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
                    vec![self.lower_expr(target), self.lower_map_key(k)],
                )
            }),
            "containsValue" => first_pos.map(|v| {
                let vals = positional_call("mapValues", vec![self.lower_expr(target)]);
                positional_call("listContains", vec![vals, self.lower_expr(v)])
            }),
            "remove" => first_pos.map(|k| {
                let get = positional_call(
                    "mapGet",
                    vec![self.lower_expr(target), self.lower_map_key(k)],
                );
                nullable_from_result(get)
            }),
            "putIfAbsent" => {
                let key = args.first().map(|a| self.lower_map_key(&a.value))?;
                let if_absent = args.get(1).map(|a| self.lower_expr(&a.value))?;
                let get = positional_call("mapGet", vec![self.lower_expr(target), key]);
                Some(Expr::Match {
                    value: Box::new(get),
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
                            pattern: Pattern::Wildcard,
                            body: Expr::Call {
                                function: Box::new(if_absent),
                                arguments: Vec::new(),
                                named_arguments: Vec::new(),
                            },
                        },
                    ],
                })
            }
            "map" if args.len() == 1 => {
                let map_expr = self.lower_expr(target);
                let cb = self.lower_expr(&args[0].value);
                let entries = positional_call("dartMapEntries", vec![map_expr]);
                let entry_call = Expr::Call {
                    function: Box::new(cb),
                    arguments: vec![
                        Expr::FieldAccess {
                            target: Box::new(Expr::Identifier("__dart#me".to_owned())),
                            field: "key".to_owned(),
                        },
                        Expr::FieldAccess {
                            target: Box::new(Expr::Identifier("__dart#me".to_owned())),
                            field: "value".to_owned(),
                        },
                    ],
                    named_arguments: Vec::new(),
                };
                let step = Expr::Block {
                    statements: vec![Stmt::Let {
                        name: "__dart#res".to_owned(),
                        mutable: false,
                        ty: None,
                        value: entry_call,
                        doc: None,
                        position: Some(pos),
                    }],
                    value: Some(Box::new(positional_call(
                        "mapSet",
                        vec![
                            Expr::Identifier("__dart#acc".to_owned()),
                            positional_call(
                                "dartMapKey",
                                vec![Expr::FieldAccess {
                                    target: Box::new(Expr::Identifier("__dart#res".to_owned())),
                                    field: "key".to_owned(),
                                }],
                            ),
                            Expr::FieldAccess {
                                target: Box::new(Expr::Identifier("__dart#res".to_owned())),
                                field: "value".to_owned(),
                            },
                        ],
                    ))),
                    position: Some(pos),
                };
                Some(positional_call(
                    "foldList",
                    vec![
                        entries,
                        Expr::Map(Vec::new()),
                        Expr::Lambda {
                            parameters: vec![
                                Parameter {
                                    name: "__dart#acc".to_owned(),
                                    ty: None,
                                    inline_constraint: false,
                                },
                                Parameter {
                                    name: "__dart#me".to_owned(),
                                    ty: None,
                                    inline_constraint: false,
                                },
                            ],
                            return_type: None,
                            body: Box::new(step),
                            position: Some(pos),
                        },
                    ],
                ))
            }
            "removeWhere" | "addAll" | "clear" | "forEach" => {
                drop(self.lower_expr(target));
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(unit_expr(pos))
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
                if matches!(self.expression_type_hint(target), Some(DartType::Nullable(_))) {
                    return Some(Expr::Match {
                        value: Box::new(lowered),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::Constructor {
                                    name: "Success".to_owned(),
                                    fields: vec!["value".to_owned()],
                                    sub_patterns: Vec::new(),
                                },
                                body: positional_call(
                                    "Uri_toString",
                                    vec![Expr::Identifier("value".to_owned())],
                                ),
                            },
                            MatchArm {
                                pattern: Pattern::Wildcard,
                                body: Expr::Str("null".to_owned()),
                            },
                        ],
                    });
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
                            "scheme" | "host" | "port" | "path" | "query" | "fragment"
                                | "pathSegments" | "queryParameters"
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

    fn lower_string_buffer_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match field {
            "write" | "writeln" | "writeAll" | "clear" => {
                drop(self.lower_expr(target));
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(unit_expr(pos))
            }
            "toString" if args.is_empty() => Some(Expr::FieldAccess {
                target: Box::new(self.lower_expr(target)),
                field: "content".to_owned(),
            }),
            _ => None,
        }
    }

    fn lower_regexp_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        _pos: Position,
    ) -> Option<Expr> {
        drop(self.lower_expr(target));
        for arg in args {
            drop(self.lower_expr(&arg.value));
        }
        match field {
            "hasMatch" => Some(Expr::Bool(false)),
            "firstMatch" | "stringMatch" | "matchAsPrefix" => Some(nullable::null_expr()),
            "allMatches" => Some(Expr::List(Vec::new(), None)),
            _ => None,
        }
    }

    fn lower_regexp_match_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        _pos: Position,
    ) -> Option<Expr> {
        match field {
            "namedGroup" => {
                drop(self.lower_expr(target));
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(nullable::null_expr())
            }
            "group" => {
                let idx = args.first().map_or(Expr::Integer(0), |a| self.lower_expr(&a.value));
                let groups = Expr::FieldAccess {
                    target: Box::new(self.lower_expr(target)),
                    field: "groups".to_owned(),
                };
                Some(Expr::Match {
                    value: Box::new(positional_call("listGet", vec![groups, idx])),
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
                            pattern: Pattern::Wildcard,
                            body: nullable::null_expr(),
                        },
                    ],
                })
            }
            _ => None,
        }
    }

    fn lower_async_ctrl_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        match field {
            "complete" | "completeError" | "add" | "addError" | "close" => {
                drop(self.lower_expr(target));
                for arg in args {
                    drop(self.lower_expr(&arg.value));
                }
                Some(unit_expr(pos))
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
    Expr::Match {
        value: Box::new(call),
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
                pattern: Pattern::Wildcard,
                body: nullable::raise_error(message),
            },
        ],
    }
}

fn nullable_from_result(call: Expr) -> Expr {
    Expr::Match {
        value: Box::new(call),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["value".to_owned()],
                    sub_patterns: Vec::new(),
                },
                body: super::imperative::returned(Expr::Identifier("value".to_owned())),
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                body: nullable::null_expr(),
            },
        ],
    }
}
