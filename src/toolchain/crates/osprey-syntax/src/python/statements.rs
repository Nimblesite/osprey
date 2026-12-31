//! Lexical Python suites lower to Osprey blocks and flat functions.
use super::context::{callback, children, position, unit, Lowerer, Result};
use crate::{AnnotationTarget, BindingKind};
use osprey_ast::{Expr, Program, Stmt};
use tree_sitter::Node;

impl Lowerer<'_> {
    pub(super) fn program(&mut self, node: Node<'_>) -> Program {
        let statements = self.file_statements(node);
        self.check_callable_family();
        match self.file_program(node, statements) {
            Ok(program) => program,
            Err(error) => {
                self.errors.push(error);
                Program {
                    statements: Vec::new(),
                    doc: None,
                }
            }
        }
    }

    fn file_statements(&mut self, node: Node<'_>) -> Vec<Stmt> {
        self.plan_bindings(node);
        let nodes = self.body_nodes(node);
        let mut statements = Vec::new();
        let mut index = 0;
        while let Some(child) = nodes.get(index).copied() {
            match self.joined_statements(child) {
                Ok(Some(joined)) => {
                    statements.extend(joined);
                    index += 1;
                    continue;
                }
                Ok(None) => (),
                Err(error) => {
                    self.errors.push(error);
                    index += 1;
                    continue;
                }
            }
            match self.statement(child) {
                Ok(Some(statement)) => {
                    let next = nodes.get(index + 1).copied();
                    let (statement, skip) = self.with_attribute_doc(statement, next);
                    if skip {
                        index += 1;
                    }
                    statements.push(statement);
                }
                Ok(None) => (),
                Err(error) => self.errors.push(error),
            }
            index += 1;
        }
        statements
    }

    /// PEP 257 attribute docstrings: a string-literal statement directly after
    /// a module constant or a `type X = ...` alias documents that declaration
    /// ([FLAVOR-PYTHON-CST]). Returns whether the docstring was consumed.
    fn with_attribute_doc(&mut self, statement: Stmt, next: Option<Node<'_>>) -> (Stmt, bool) {
        let Some(next) = next else {
            return (statement, false);
        };
        let Some(doc) = self.attribute_doc_or_error(next) else {
            return (statement, false);
        };
        attach_attribute_doc(statement, doc)
    }

    fn attribute_doc_or_error(&mut self, next: Node<'_>) -> Option<osprey_ast::DocComment> {
        match self.attribute_docstring(next) {
            Ok(doc) => doc,
            Err(error) => {
                self.errors.push(error);
                None
            }
        }
    }

    fn statement(&mut self, node: Node<'_>) -> Result<Option<Stmt>> {
        let statement = match node.kind() {
            "function_definition" => self.function(node)?,
            "class_definition" => self.record(node)?,
            "decorated_definition" => self.decorated(node)?,
            "type_alias_statement" => self.type_alias(node)?,
            "import_from_statement" | "import_statement" => return self.imported(node),
            "expression_statement" => return self.expression_statement(Self::first(node)?),
            "pass_statement" => return Ok(None),
            "if_statement" => {
                let expr =
                    self.with_top_owner(node, |lowerer| lowerer.if_expression(node, false))?;
                Self::expression_statement_value(expr, node)
            }
            "with_statement" => {
                let expr =
                    self.with_top_owner(node, |lowerer| lowerer.with_handler(node, false))?;
                Self::expression_statement_value(expr, node)
            }
            "match_statement" => {
                let expr = self.with_top_owner(node, |lowerer| lowerer.matching(node, false))?;
                Self::expression_statement_value(expr, node)
            }
            "for_statement" => {
                let expr = self.with_top_owner(node, |lowerer| lowerer.for_statement(node))?;
                Self::expression_statement_value(expr, node)
            }
            _ => return self.unsupported(node),
        };
        Ok(Some(statement))
    }

    fn expression_statement_value(value: Expr, node: Node<'_>) -> Stmt {
        Stmt::Expr {
            value,
            doc: None,
            position: Some(position(node)),
        }
    }

    fn expression_statement(&mut self, node: Node<'_>) -> Result<Option<Stmt>> {
        if node.kind() == "assignment" {
            if self.text(Self::field(node, "left")?) == "__all__" {
                self.export_list(node)?;
                return Ok(None);
            }
            return self.assignment(node).map(Some);
        }
        let value = self.with_top_owner(node, |lowerer| lowerer.expr(node))?;
        Ok(Some(Stmt::Expr {
            value,
            doc: None,
            position: Some(position(node)),
        }))
    }

    fn assignment(&mut self, node: Node<'_>) -> Result<Stmt> {
        let name = self.identifier(Self::field(node, "left")?)?;
        let annotation = node.child_by_field_name("type");
        let is_reassign =
            annotation.is_none() && self.assignment_kind(self.text(name)) == Some(true);
        let right = Self::field(node, "right")?;
        let lowered = if is_reassign {
            self.expr(right)
        } else {
            self.with_owner(position(name), |lowerer| lowerer.expr(right))
        };
        let value = match lowered {
            Ok(value) => value,
            Err(error) => {
                // The name is still this scope's, so the reads after it report
                // their own faults rather than an unbound local.
                if self.assignment_kind(self.text(name)).is_none() {
                    drop(self.bind(name, false));
                }
                return Err(error);
            }
        };
        if is_reassign {
            return Ok(Stmt::Assignment {
                name: self.text(name).into(),
                value,
                position: Some(position(name)),
            });
        }
        self.new_binding(name, value, annotation)
    }

    fn new_binding(
        &mut self,
        name: Node<'_>,
        value: Expr,
        annotation: Option<Node<'_>>,
    ) -> Result<Stmt> {
        let (ty, final_binding) = self.binding_type(annotation)?;
        let mutable = !final_binding && self.will_be_assigned(self.text(name));
        self.bind(name, mutable)?;
        self.binding(name, name, BindingKind::Variable);
        if let Some(ty) = annotation.filter(|_| !final_binding) {
            self.annotation(ty, name, AnnotationTarget::Binding);
        }
        Ok(self.let_statement(name, value, mutable, ty))
    }

    pub(super) fn function(&mut self, node: Node<'_>) -> Result<Stmt> {
        Self::synchronous(node)?;
        if !self.file_scope() {
            return Err(Self::error(
                node,
                "A `def` cannot be declared inside another function. Bind a lambda to a name instead.",
            ));
        }
        let _ = self.declaration_name(node)?;
        self.scoped(true, |lowerer| lowerer.function_body(node))
    }

    fn function_body(&mut self, node: Node<'_>) -> Result<Stmt> {
        self.with_owner(position(node), |lowerer| {
            let parameters = lowerer.parameters(node)?;
            let (return_type, body) = lowerer.answer(node)?;
            let doc = lowerer.docstring(Self::field(node, "body")?, osprey_ast::DocScope::Outer)?;
            Ok(Stmt::Function {
                name: lowerer.text(Self::field(node, "name")?).into(),
                type_params: lowerer.type_parameters(node)?,
                parameters,
                return_type,
                effects: Vec::new(),
                effect_tail: None,
                effect_row_present: false,
                body,
                doc,
                position: Some(position(node)),
            })
        })
    }

    /// The return type and body of a `def`. When a `return None` read the
    /// type, the body is `Unit` because of it, so inferring `Unit` from that
    /// body doesn't show that it can go ([TYPE-ANNOTATION-REDUNDANT]).
    fn answer(&mut self, node: Node<'_>) -> Result<(Option<osprey_ast::TypeExpr>, Expr)> {
        let written = self.return_annotation(node)?;
        self.none_was_read = false;
        let body = self.suite(Self::field(node, "body")?, true)?;
        let read = |ty: osprey_ast::TypeExpr| ty.as_contract_annotation();
        Ok((
            if self.none_was_read {
                written.map(read)
            } else {
                written
            },
            body,
        ))
    }

    fn return_annotation(&mut self, node: Node<'_>) -> Result<Option<osprey_ast::TypeExpr>> {
        let Some(ty) = node.child_by_field_name("return_type") else {
            return Ok(None);
        };
        self.annotation(ty, node, AnnotationTarget::Return);
        self.type_expr(ty).map(Some)
    }

    pub(super) fn suite(&mut self, node: Node<'_>, tail: bool) -> Result<Expr> {
        if tail {
            Self::validate_returns(node)?;
        }
        self.plan_bindings(node);
        self.suite_nodes(node, tail)
    }

    fn suite_nodes(&mut self, node: Node<'_>, tail: bool) -> Result<Expr> {
        let nodes = self.body_nodes(node);
        let mut statements = Vec::new();
        for (index, child) in nodes.iter().enumerate() {
            let last = index + 1 == nodes.len();
            if let Some(value) = self.tail_value(*child, last && tail)? {
                return Ok(suite_block(*child, statements, Some(value)));
            }
            if let Some(joined) = self.joined_statements(*child)? {
                statements.extend(joined);
            } else if let Some(statement) = self.statement(*child)? {
                statements.push(statement);
            }
        }
        Ok(suite_block(node, statements, None))
    }

    fn tail_value(&mut self, node: Node<'_>, tail: bool) -> Result<Option<Expr>> {
        if !tail {
            return Ok(None);
        }
        let value = match node.kind() {
            "if_statement" => self.if_expression(node, true)?,
            "with_statement" => self.with_handler(node, true)?,
            "match_statement" => self.matching(node, true)?,
            "return_statement" => self.returned(node)?,
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    fn returned(&mut self, node: Node<'_>) -> Result<Expr> {
        match children(node).into_iter().next() {
            None => Ok(unit()),
            Some(value) if value.kind() == "none" && self.returns_none(node) => {
                self.none_was_read = true;
                Ok(unit())
            }
            Some(value) => self.expr(value),
        }
    }

    /// Whether the `def` enclosing `node` is annotated `-> None`: PEP 484's
    /// `None` type is `Unit`, so its one value `None` is `Unit` there too.
    fn returns_none(&self, node: Node<'_>) -> bool {
        std::iter::successors(node.parent(), Node::parent)
            .find(|ancestor| ancestor.kind() == "function_definition")
            .and_then(|function| function.child_by_field_name("return_type"))
            .is_some_and(|ty| self.text(ty) == "None")
    }

    /// `for name in iterator:` lowers to `forEach(iterator, callback)`; the
    /// iteration variable is local to the callback ([FLAVOR-PYTHON-EXPRESSIONS]).
    fn for_statement(&mut self, node: Node<'_>) -> Result<Expr> {
        Self::reject_async_for(node)?;
        let left = Self::field(node, "left")?;
        let name = self.loop_target(left)?;
        let iter = self.expr(Self::field(node, "right")?)?;
        let body = self.scoped(false, |lowerer| {
            lowerer.bind(left, false)?;
            lowerer.suite(Self::field(node, "body")?, false)
        })?;
        Ok(Expr::call(
            Expr::Identifier("forEach".into()),
            vec![iter, callback(&[&name], body, node)],
        ))
    }

    fn reject_async_for(node: Node<'_>) -> Result<()> {
        if node
            .children(&mut node.walk())
            .any(|child| child.kind() == "async")
        {
            return Err(Self::error(
                node,
                "Osprey does not support `async for`. Use fibers or `forEach`.",
            ));
        }
        if node.child_by_field_name("alternative").is_some() {
            return Err(Self::error(
                node,
                "`for ... else` has no Osprey lowering; track completion with an explicit flag",
            ));
        }
        Ok(())
    }

    /// An `if` whose branches all bind the same fresh names, lowered to their
    /// bindings ([FLAVOR-PYTHON-IF-JOIN]); `None` for any other statement.
    fn joined_statements(&mut self, node: Node<'_>) -> Result<Option<Vec<Stmt>>> {
        if node.kind() != "if_statement" {
            return Ok(None);
        }
        let names = self.joined_names(node);
        if names.is_empty() {
            return Ok(None);
        }
        self.joined_if(node, &names).map(Some)
    }

    fn if_expression(&mut self, node: Node<'_>, tail: bool) -> Result<Expr> {
        self.if_branches(node, tail, None)
    }

    pub(super) fn if_expression_joined(&mut self, node: Node<'_>, join: &Expr) -> Result<Expr> {
        self.if_branches(node, false, Some(join))
    }

    fn if_branches(&mut self, node: Node<'_>, tail: bool, join: Option<&Expr>) -> Result<Expr> {
        let condition = self.condition(Self::field(node, "condition")?)?;
        let then = self.branch(Self::field(node, "consequence")?, tail, join)?;
        let alternatives: Vec<_> = children(node)
            .into_iter()
            .filter(|n| matches!(n.kind(), "elif_clause" | "else_clause"))
            .collect();
        let otherwise = self.alternatives(&alternatives, tail, join)?;
        Ok(crate::desugar::bool_match(condition, then, otherwise))
    }

    /// One branch's suite in its own scope, ending in the joined value if any.
    fn branch(&mut self, suite: Node<'_>, tail: bool, join: Option<&Expr>) -> Result<Expr> {
        let lowered = self.scoped(false, |lowerer| lowerer.suite(suite, tail))?;
        Ok(match join {
            Some(value) => super::joins::ending_with(lowered, value),
            None => lowered,
        })
    }

    fn alternatives(
        &mut self,
        nodes: &[Node<'_>],
        tail: bool,
        join: Option<&Expr>,
    ) -> Result<Expr> {
        let Some((node, rest)) = nodes.split_first() else {
            return Ok(unit());
        };
        if node.kind() == "else_clause" {
            return self.branch(Self::field(*node, "body")?, tail, join);
        }
        let condition = self.condition(Self::field(*node, "condition")?)?;
        let then = self.branch(Self::field(*node, "consequence")?, tail, join)?;
        Ok(crate::desugar::positioned(
            crate::desugar::bool_match(condition, then, self.alternatives(rest, tail, join)?),
            Some(position(*node)),
        ))
    }
}

fn suite_block(node: Node<'_>, statements: Vec<Stmt>, value: Option<Expr>) -> Expr {
    let position = Some(position(node));
    let value = value.map(|value| Box::new(crate::desugar::positioned(value, position)));
    crate::desugar::block(statements, value, position)
}

/// Attach an attribute docstring to the preceding declaration, reporting
/// whether it was consumed (so the string statement is not a value).
fn attach_attribute_doc(mut statement: Stmt, doc: osprey_ast::DocComment) -> (Stmt, bool) {
    match &mut statement {
        Stmt::Let { doc: slot, .. }
        | Stmt::Type {
            alias: Some(_),
            doc: slot,
            ..
        } => *slot = Some(doc),
        _ => return (statement, false),
    }
    (statement, true)
}
