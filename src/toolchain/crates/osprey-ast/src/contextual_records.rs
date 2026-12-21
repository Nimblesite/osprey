//! An object literal takes the record type its context declares, in every
//! flavor: `let p: Point = { x: 1, y: 2 }` constructs a `Point`. The context
//! is a declared type, never an inferred one: an annotated binding, a declared
//! return type, an annotated parameter of a called function, a declared record
//! field, and the elements of a list of records. The rewrite runs before
//! checking and code generation, so both see the same `Point` constructor and
//! the record's declared layout. A literal whose fields differ from the
//! record's stays anonymous, and the checker reports the mismatch.
//! Implements [TYPE-RECORD-CONTEXT] and [FLAVOR-TS-UNIONS].
use crate::mutate::{children_mut, statement_children_mut};
use crate::{AstNode, Expr, Program, Stmt, TypeExpr};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// The built-in record an HTTP handler returns, which no program declares. Its
/// fields and their order are `struct HttpResponse` in `runtime/http_shared.h`:
/// the C HTTP runtime reads the returned struct by this layout.
pub const HTTP_RESPONSE: &str = "HttpResponse";
/// The fields of [`HTTP_RESPONSE`] with their declared types, in layout order.
pub const HTTP_RESPONSE_FIELDS: [(&str, &str); 6] = [
    ("status", "int"),
    ("headers", "string"),
    ("contentType", "string"),
    ("streamFd", "int"),
    ("isComplete", "bool"),
    ("partialBody", "string"),
];

/// The record type a context declares for an expression.
#[derive(Clone)]
enum Expected {
    Record(String, Vec<TypeExpr>),
    List(Box<Expected>),
}

/// The declarations a context is read from.
struct Declarations {
    /// Each record type's declared fields, by field name.
    records: BTreeMap<String, BTreeMap<String, String>>,
    /// Each function's declared parameter types; `None` when two functions
    /// share the name, so no call is read as either.
    parameters: BTreeMap<String, Option<Vec<Option<TypeExpr>>>>,
}

/// `program` with every object literal in a declared record context rewritten
/// into that record's constructor; `program` itself when it has no such literal.
#[must_use]
pub fn elaborate(program: &Program) -> Cow<'_, Program> {
    if !has_object_literal(program) {
        return Cow::Borrowed(program);
    }
    let mut declarations = Declarations::built_in();
    program
        .statements
        .iter()
        .for_each(|statement| declarations.collect(statement));
    let mut elaborated = program.clone();
    declarations.elaborate_statements(&mut elaborated.statements);
    Cow::Owned(elaborated)
}

enum Work<'a> {
    Stmt(&'a mut Stmt),
    Expr(&'a mut Expr, Option<Expected>),
}

fn has_object_literal(program: &Program) -> bool {
    let mut pending: Vec<_> = program.statements.iter().map(AstNode::Statement).collect();
    while let Some(node) = pending.pop() {
        if matches!(node, AstNode::Expression(Expr::Object(_))) {
            return true;
        }
        node.for_each_child(|child| pending.push(child));
    }
    false
}

impl Declarations {
    /// The records every program starts with; a declaration of the same name
    /// replaces one.
    fn built_in() -> Self {
        let fields = HTTP_RESPONSE_FIELDS
            .map(|(name, ty)| (name.to_owned(), ty.to_owned()))
            .into();
        Self {
            records: BTreeMap::from([(HTTP_RESPONSE.to_owned(), fields)]),
            parameters: BTreeMap::new(),
        }
    }

    fn collect(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Namespace { body, .. } => {
                for nested in body {
                    self.collect(nested);
                }
            }
            Stmt::Module { body, .. } => {
                for item in body {
                    self.collect(&item.declaration);
                }
            }
            Stmt::Type {
                name,
                variants,
                alias: None,
                ..
            } => {
                if let [variant] = variants.as_slice()
                    && variant.name == *name
                {
                    let fields = variant
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), f.ty.clone()))
                        .collect();
                    drop(self.records.insert(name.clone(), fields));
                }
            }
            Stmt::Function {
                name, parameters, ..
            } => {
                let types = parameters
                    .iter()
                    .map(|parameter| parameter.ty.clone())
                    .collect();
                let entry = self.parameters.entry(name.clone()).or_insert(Some(types));
                if entry
                    .as_ref()
                    .is_some_and(|known| known.len() != parameters.len())
                {
                    *entry = None;
                }
            }
            _ => {}
        }
    }

    fn elaborate_statements(&self, statements: &mut [Stmt]) {
        let mut work: Vec<_> = statements.iter_mut().rev().map(Work::Stmt).collect();
        while let Some(item) = work.pop() {
            match item {
                Work::Stmt(statement) => self.push_statement(statement, &mut work),
                Work::Expr(expression, expected) => self.step_expr(expression, expected, &mut work),
            }
        }
    }

    fn push_statement<'a>(&self, statement: &'a mut Stmt, work: &mut Vec<Work<'a>>) {
        match statement {
            Stmt::Namespace { body, .. } => {
                for nested in body.iter_mut().rev() {
                    work.push(Work::Stmt(nested));
                }
            }
            Stmt::Module { body, .. } => {
                for item in body.iter_mut().rev() {
                    work.push(Work::Stmt(&mut item.declaration));
                }
            }
            Stmt::Let {
                ty: Some(ty),
                value,
                ..
            } => work.push(Work::Expr(value, self.expected(ty))),
            Stmt::Function {
                return_type: Some(ty),
                body,
                ..
            } => work.push(Work::Expr(body, self.expected(ty))),
            other => {
                let start = work.len();
                statement_children_mut(other, &mut |child| work.push(Work::Expr(child, None)));
                if let Some(slice) = work.get_mut(start..) {
                    slice.reverse();
                }
            }
        }
    }

    fn step_expr<'a>(
        &self,
        expression: &'a mut Expr,
        expected: Option<Expected>,
        work: &mut Vec<Work<'a>>,
    ) {
        match (expression, expected) {
            (literal @ Expr::Object(_), Some(Expected::Record(name, arguments))) => {
                if let Some(fields) = self.matching(literal, &name) {
                    *literal = Expr::TypeConstructor {
                        name,
                        type_args: arguments,
                        fields,
                    };
                }
                self.push_expr_children(literal, work);
            }
            (Expr::List(values, _), Some(Expected::List(element))) => {
                for value in values.iter_mut().rev() {
                    work.push(Work::Expr(value, Some((*element).clone())));
                }
            }
            (
                Expr::Block {
                    statements, value, ..
                },
                expected,
            ) => {
                if let Some(value) = value {
                    work.push(Work::Expr(value, expected));
                }
                for statement in statements.iter_mut().rev() {
                    work.push(Work::Stmt(statement));
                }
            }
            (Expr::Match { value, arms }, expected) => {
                for arm in arms.iter_mut().rev() {
                    work.push(Work::Expr(&mut arm.body, expected.clone()));
                }
                work.push(Work::Expr(value, None));
            }
            (
                Expr::Lambda {
                    return_type: Some(ty),
                    body,
                    ..
                },
                _,
            ) => work.push(Work::Expr(body, self.expected(ty))),
            (other, _) => self.push_expr_children(other, work),
        }
    }

    /// Push children with the contexts a node itself declares: a record
    /// constructor's field types and a call's parameter types.
    fn push_expr_children<'a>(&self, expression: &'a mut Expr, work: &mut Vec<Work<'a>>) {
        match expression {
            Expr::TypeConstructor { name, fields, .. } => {
                let declared = self.records.get(name.as_str());
                for field in fields.iter_mut().rev() {
                    let expected = declared
                        .and_then(|declared| declared.get(&field.name))
                        .and_then(|ty| self.expected_text(ty));
                    work.push(Work::Expr(&mut field.value, expected));
                }
            }
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => {
                let declared = match function.as_ref() {
                    Expr::Identifier(name) => self.parameters.get(name).cloned().flatten(),
                    _ => None,
                };
                for named in named_arguments.iter_mut().rev() {
                    work.push(Work::Expr(&mut named.value, None));
                }
                for (index, argument) in arguments.iter_mut().enumerate().rev() {
                    let expected = declared
                        .as_ref()
                        .and_then(|types| types.get(index).cloned().flatten())
                        .and_then(|ty| self.expected(&ty));
                    work.push(Work::Expr(argument, expected));
                }
                work.push(Work::Expr(function, None));
            }
            other => {
                let start = work.len();
                children_mut(other, &mut |child| work.push(Work::Expr(child, None)));
                if let Some(slice) = work.get_mut(start..) {
                    slice.reverse();
                }
            }
        }
    }

    /// The literal's fields, when they are exactly the record's declared fields.
    fn matching(&self, literal: &Expr, name: &str) -> Option<Vec<crate::FieldAssignment>> {
        let Expr::Object(fields) = literal else {
            return None;
        };
        let declared: BTreeSet<&String> = self.records.get(name)?.keys().collect();
        let written: BTreeSet<&String> = fields.iter().map(|field| &field.name).collect();
        (declared == written && written.len() == fields.len()).then(|| fields.clone())
    }

    fn expected(&self, ty: &TypeExpr) -> Option<Expected> {
        if ty.is_array {
            let element = ty.array_element.as_deref()?;
            return self
                .expected(element)
                .map(|inner| Expected::List(Box::new(inner)));
        }
        match (ty.name.as_str(), ty.generic_params.as_slice()) {
            ("List", [element]) => self
                .expected(element)
                .map(|inner| Expected::List(Box::new(inner))),
            (name, arguments) if self.records.contains_key(name) => {
                Some(Expected::Record(name.to_owned(), arguments.to_vec()))
            }
            _ => None,
        }
    }

    /// The context a declared field type written as text gives: a record named
    /// alone, or a list of one.
    fn expected_text(&self, ty: &str) -> Option<Expected> {
        let ty = ty.trim();
        if let Some(element) = ty
            .strip_prefix("List<")
            .and_then(|rest| rest.strip_suffix('>'))
        {
            return self
                .expected_text(element)
                .map(|inner| Expected::List(Box::new(inner)));
        }
        self.records
            .contains_key(ty)
            .then(|| Expected::Record(ty.to_owned(), Vec::new()))
    }
}
