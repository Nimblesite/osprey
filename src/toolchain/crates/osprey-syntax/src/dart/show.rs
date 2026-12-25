//! [FLAVOR-DART-SHOW] A value shown in a string interpolation or by `print`
//! reads as Dart's `toString` would, picked by its static type: a class's own
//! `toString()`, `Instance of 'C'` for a class without one, `E.case` for an
//! enum, and `[a, b]` / `{a, b}` / `{k: v}` for lists, sets and maps, each
//! element shown the same way (#741).
use super::ast::{DartArg, DartExpr, DartFnBody, DartInterpPart, DartParam, DartType, ParamFormal};
use super::lower::{enum_variant_name, Lowerer};
use super::lower_forms::positional_call;
use super::nullable::match_some;
use osprey_ast::{Expr, MatchArm, Pattern};

/// The present value of a `T?` that is being shown.
const SHOWN: &str = "__dart#shown";

/// Types whose Osprey display is Dart's, and those only a run can tell.
const PLAINLY_SHOWN: [&str; 9] = [
    "String", "string", "int", "double", "num", "float", "bool", "Object", "dynamic",
];

impl Lowerer<'_> {
    /// An interpolated expression, as Dart's `toString` shows it: a nullable
    /// one is its value or `null`, never the `Option` that carries it.
    pub(super) fn lower_shown(&mut self, expr: &DartExpr) -> Expr {
        if let Some(text) = self.show_exception(expr) {
            return text;
        }
        if matches!(expr, DartExpr::Null) {
            return Expr::Str("null".to_owned());
        }
        let hint = self
            .expression_type_hint(expr)
            .map(|ty| super::lower::awaited(&ty).clone());
        let ty = match hint {
            Some(DartType::Nullable(inner)) => return self.show_nullable(expr, &inner),
            Some(ty @ DartType::Named { .. }) if self.project.is_some() => ty,
            _ => return self.lower_expr(expr),
        };
        let name = match &ty {
            DartType::Named { name, .. } if !PLAINLY_SHOWN.contains(&name.as_str()) => name,
            _ => return self.lower_expr(expr),
        };
        if name == "Uri" {
            return positional_call("Uri_toString", vec![self.lower_expr(expr)]);
        }
        self.dart_show(expr, &ty)
            .unwrap_or_else(|| positional_call("dartShow", vec![self.lower_expr(expr)]))
    }

    /// The text of a caught exception or of an error `dart:core` declares.
    pub(super) fn show_exception(&mut self, expr: &DartExpr) -> Option<Expr> {
        self.show_caught(expr).or_else(|| {
            let ty = self.expression_type_hint(expr)?;
            self.names_core_error(&ty)
                .then(|| self.show_core_error(expr))
        })
    }

    /// A `T?`: what its value, of type `ty`, shows as, else `null`.
    fn show_nullable(&mut self, expr: &DartExpr, ty: &DartType) -> Expr {
        let value = self.lower_expr(expr);
        let shown = self.with_promoted(SHOWN, ty, |lowerer| {
            lowerer.lower_expr(&interpolate(DartExpr::Ident(SHOWN.to_owned())))
        });
        match_some(value, SHOWN, shown, Expr::Str("null".to_owned()))
    }

    /// `expr` shown as Dart's `toString` would, when its static type `ty`
    /// needs more than Osprey's own display.
    pub(super) fn dart_show(&mut self, expr: &DartExpr, ty: &DartType) -> Option<Expr> {
        let DartType::Named { name, args, pos } = ty else {
            return None;
        };
        let index = self.project?;
        if let Some(cases) = index.enum_members.get(name) {
            let lowered = self.lower_expr(expr);
            return Some(show_enum(name, cases.iter(), lowered));
        }
        if let Some((_, class)) = index.classes.get(name) {
            let has_to_string = index
                .inherited_methods(&class.name)
                .iter()
                .any(|m| m.name == "toString" && m.params.is_empty());
            if has_to_string {
                return Some(self.lower_expr(&method_call(expr.clone(), "toString", Vec::new())));
            }
            let lowered = self.lower_expr(expr);
            return Some(evaluated_then(lowered, format!("Instance of '{name}'")));
        }
        let (open, close) = match name.as_str() {
            "List" | "Iterable" => ("[", "]"),
            "Set" => ("{", "}"),
            "Map" | "HashMap" | "LinkedHashMap" => return self.show_map(expr, args, *pos),
            "MapEntry" => return self.show_entry(expr),
            _ => return None,
        };
        let element = args.first()?;
        if element_shown_natively(element) && name != "Set" {
            return Some(self.lower_expr(expr));
        }
        let binder = self.show_binder();
        let item = show_lambda(
            &binder,
            element.clone(),
            interpolate(DartExpr::Ident(binder.clone())),
            *pos,
        );
        Some(self.lower_expr(&joined(expr.clone(), item, open, close)))
    }

    /// `MapEntry(key: value)`.
    fn show_entry(&mut self, entry: &DartExpr) -> Option<Expr> {
        let name = self.show_binder();
        let ty = self.expression_type_hint(entry)?.non_nullable().clone();
        let field = |field: &str| {
            let entry = DartExpr::Ident(name.clone());
            DartInterpPart::Expr(super::built::member(entry, field))
        };
        let shown = DartExpr::Interpolated(vec![
            DartInterpPart::Text("MapEntry(".to_owned()),
            field("key"),
            DartInterpPart::Text(": ".to_owned()),
            field("value"),
            DartInterpPart::Text(")".to_owned()),
        ]);
        let value = self.lower_expr(entry);
        let text = self.with_promoted(&name, &ty, |this| this.lower_expr(&shown));
        Some(self.let_block(&name, value, text, osprey_ast::Position::default()))
    }

    fn show_map(
        &mut self,
        expr: &DartExpr,
        args: &[DartType],
        pos: osprey_ast::Position,
    ) -> Option<Expr> {
        let [key, value] = args else {
            return None;
        };
        let binder = self.show_binder();
        let entry = DartExpr::Ident(binder.clone());
        let field = |name: &str| DartExpr::Field {
            target: Box::new(entry.clone()),
            field: name.to_owned(),
        };
        let shown = DartExpr::Interpolated(vec![
            DartInterpPart::Expr(field("key")),
            DartInterpPart::Text(": ".to_owned()),
            DartInterpPart::Expr(field("value")),
        ]);
        let entry_ty = DartType::Named {
            name: "MapEntry".to_owned(),
            args: vec![key.clone(), value.clone()],
            pos,
        };
        let entries = DartExpr::Field {
            target: Box::new(expr.clone()),
            field: "entries".to_owned(),
        };
        let item = show_lambda(&binder, entry_ty, shown, pos);
        Some(self.lower_expr(&joined(entries, item, "{", "}")))
    }

    /// `print(x)` of a value that is not a `String` prints `'$x'`, Dart's
    /// `toString` of it.
    pub(super) fn lower_dart_print(&mut self, callee: &DartExpr, args: &[DartArg]) -> Option<Expr> {
        let DartExpr::Ident(name) = callee else {
            return None;
        };
        let [arg] = args else {
            return None;
        };
        let shadowed = self.is_local(name)
            || self.project.is_some_and(|p| {
                p.top_fn_params.contains_key(name)
                    || p.top_fn_returns.contains_key(name)
                    || p.top_var_types.contains_key(name)
            })
            || self
                .class_scope
                .is_some_and(|class| class.methods.iter().any(|m| m.name == *name));
        if name != "print" || arg.name.is_some() || shadowed {
            return None;
        }
        let hint = self.expression_type_hint(&arg.value)?;
        if matches!(&hint, DartType::Named { name, .. } if matches!(name.as_str(), "String" | "string"))
        {
            return None;
        }
        let shown = self.lower_expr(&interpolate(arg.value.clone()));
        Some(positional_call("print", vec![shown]))
    }

    fn show_binder(&mut self) -> String {
        self.synth_seq = self.synth_seq.saturating_add(1);
        format!("__dartShown{}", self.synth_seq)
    }
}

/// `value` evaluated for its effects, then `text`.
pub(super) fn evaluated_then(value: Expr, text: String) -> Expr {
    Expr::Block {
        statements: vec![osprey_ast::Stmt::Let {
            name: "_".to_owned(),
            mutable: false,
            ty: None,
            value,
            doc: None,
            position: None,
        }],
        value: Some(Box::new(Expr::Str(text))),
        position: None,
    }
}

/// Element types whose Osprey display inside a list is Dart's: numbers and
/// booleans (a string element would show quoted).
fn element_shown_natively(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, .. } if matches!(name.as_str(), "int" | "double" | "num" | "bool"))
}

fn show_enum<'a>(name: &str, cases: impl Iterator<Item = &'a String>, value: Expr) -> Expr {
    Expr::Match {
        value: Box::new(value),
        arms: cases
            .map(|case| MatchArm {
                pattern: Pattern::Constructor {
                    name: enum_variant_name(name, case),
                    fields: Vec::new(),
                    sub_patterns: Vec::new(),
                },
                body: Expr::Str(format!("{name}.{case}")),
            })
            .collect(),
    }
}

pub(super) fn interpolate(expr: DartExpr) -> DartExpr {
    DartExpr::Interpolated(vec![DartInterpPart::Expr(expr)])
}

fn method_call(target: DartExpr, method: &str, args: Vec<DartArg>) -> DartExpr {
    DartExpr::Call {
        callee: Box::new(DartExpr::Field {
            target: Box::new(target),
            field: method.to_owned(),
        }),
        type_args: Vec::new(),
        args,
        pos: osprey_ast::Position { line: 0, column: 0 },
    }
}

fn show_lambda(binder: &str, ty: DartType, body: DartExpr, pos: osprey_ast::Position) -> DartExpr {
    DartExpr::Lambda {
        params: vec![DartParam {
            name: binder.to_owned(),
            ty: Some(ty),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        }],
        body: Box::new(DartFnBody::Expr(body)),
        pos,
    }
}

/// `'<open>${items.map(item).join(', ')}<close>'`.
fn joined(items: DartExpr, item: DartExpr, open: &str, close: &str) -> DartExpr {
    let mapped = method_call(
        items,
        "map",
        vec![DartArg {
            name: None,
            value: item,
        }],
    );
    let text = method_call(
        mapped,
        "join",
        vec![DartArg {
            name: None,
            value: DartExpr::Str(", ".to_owned()),
        }],
    );
    DartExpr::Interpolated(vec![
        DartInterpPart::Text(open.to_owned()),
        DartInterpPart::Expr(text),
        DartInterpPart::Text(close.to_owned()),
    ])
}
