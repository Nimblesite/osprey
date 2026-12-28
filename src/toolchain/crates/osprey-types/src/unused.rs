//! Read-based lexical diagnostics. Implements [TYPE-WARNINGS-UNUSED].
//!
//! Bindings carry identities, so a shadowing declaration cannot accidentally
//! count as a read of its namesake. File-scope bindings only produce the
//! Result-specific diagnostic, and exported bindings remain part of the API.

use std::collections::{HashMap, HashSet};

use osprey_ast::{AstNode, Expr, Parameter, Position, Program, Stmt};

mod method_reads;
mod symbol;
use method_reads::method_reads;
use symbol::{
    classify_failure_aliases, mark_failure_payload, mark_result_binding, symbol, Binding,
};
pub use symbol::{UnusedKind, UnusedSymbol};

use crate::{
    check::infer_checked, methods, pattern::pattern_binders_where, ty::names, ProgramTypes, Type,
};

#[derive(Clone, Copy)]
struct Owner<'a> {
    name: &'a str,
    position: Option<Position>,
    function: Option<&'a str>,
}

struct Analysis<'a> {
    types: &'a ProgramTypes,
    contract: &'a dyn Fn(&str) -> bool,
    bindings: Vec<Binding>,
    scope: Vec<usize>,
    method_reads: HashMap<usize, String>,
    constructors: HashSet<String>,
}

#[derive(Clone, Copy)]
enum BindingScope {
    File,
    OtherDeclaration,
    Local,
}

/// Inferred UFCS reads keyed by expression address in this exact source AST.
/// Callable record fields do not read same-named fallback functions.
///
/// # Errors
/// Returns type errors or rejects unresolved polymorphic dispatch, neither of
/// which can prove package usage.
pub fn checked_method_reads(
    program: &Program,
) -> Result<HashMap<usize, String>, Vec<crate::TypeError>> {
    let types = infer_checked(program)?;
    if types.methods.iter().any(|(index, target)| {
        matches!(target, methods::Target::Deferred(_))
            && !types.resolved_deferred_methods.contains_key(index)
    }) {
        return Err(vec![crate::TypeError::new(
            "package usage requires resolved method dispatch; a polymorphic call remains unresolved",
        )]);
    }
    Ok(method_reads(
        program,
        &types.methods,
        Some(&types.resolved_deferred_methods),
    ))
}

/// Report unread lexical symbols in declaration order in a valid program.
/// Names beginning with `_` and compiler-generated names are excluded.
/// File-scope names only warn for discarded Results. Assigning a mutable
/// local does not read it; closure, handler, and fiber captures do.
#[cfg(test)]
pub(crate) fn unused_symbols(program: &Program) -> Vec<UnusedSymbol> {
    unused_symbols_for(program, &|_| false)
}

/// Report unread lexical symbols in declaration order in a valid program,
/// with the exported file-scope bindings `contract` names exempt.
#[must_use]
pub fn unused_symbols_for(program: &Program, contract: &dyn Fn(&str) -> bool) -> Vec<UnusedSymbol> {
    let Ok(types) = infer_checked(program) else {
        return Vec::new();
    };
    unused_symbols_with_types(program, &types, contract)
}

pub(crate) fn unused_symbols_with_types(
    program: &Program,
    types: &ProgramTypes,
    contract: &dyn Fn(&str) -> bool,
) -> Vec<UnusedSymbol> {
    let mut analysis = Analysis {
        types,
        contract,
        bindings: Vec::new(),
        scope: Vec::new(),
        method_reads: method_reads(
            program,
            &types.methods,
            Some(&types.resolved_deferred_methods),
        ),
        constructors: types.ctors.keys().cloned().collect(),
    };
    let owner = Owner {
        name: "",
        position: None,
        function: None,
    };
    for statement in &program.statements {
        if !crate::bundled::is_bundled_statement(statement) {
            analysis.statement(statement, owner, BindingScope::File);
        }
    }
    classify_failure_aliases(&mut analysis.bindings);
    analysis.bindings.into_iter().filter_map(unused).collect()
}

/// The receiver every lowered method takes. A method that never reads it
/// still cannot drop it, so it is never reported (#664).
const RECEIVER: &str = "this";

fn unused(binding: Binding) -> Option<UnusedSymbol> {
    let name = &binding.symbol.name;
    let receiver = binding.symbol.kind == UnusedKind::Parameter && name == RECEIVER;
    (!binding.used && !receiver && !name.is_empty() && !name.starts_with(['_', '$']))
        .then_some(binding.symbol)
}

impl Analysis<'_> {
    fn bind(&mut self, name: &str, kind: UnusedKind, owner: Owner<'_>, ty: Option<&Type>) -> usize {
        let index = self.declare(name, kind, owner);
        self.check_result_type(index, ty);
        self.scope.push(index);
        index
    }

    fn check_result_type(&mut self, index: usize, ty: Option<&Type>) {
        if ty.is_some_and(|ty| ty.is_named(names::RESULT))
            && let Some(binding) = self.bindings.get_mut(index)
        {
            mark_result_binding(&mut binding.symbol);
        }
    }

    fn declare(&mut self, name: &str, kind: UnusedKind, owner: Owner<'_>) -> usize {
        let qualified = osprey_ast::symbol::demangle(name);
        let display = qualified
            .as_deref()
            .and_then(|path| path.rsplit("::").next())
            .unwrap_or(name);
        let occurrence = self
            .bindings
            .iter()
            .filter(|binding| {
                let symbol = &binding.symbol;
                symbol.owner_position == owner.position
                    && symbol.kind == kind
                    && symbol.name == display
            })
            .count();
        let index = self.bindings.len();
        self.bindings.push(Binding {
            symbol: symbol(display, kind, owner, occurrence),
            linkage: qualified.map(|_| name.to_owned()),
            used: false,
            failure_origin: None,
            failure_consumed: false,
        });
        index
    }

    fn mark_used(&mut self, index: usize) {
        if let Some(binding) = self.bindings.get_mut(index) {
            binding.used = true;
        }
    }

    fn find_in_scope(&self, name: &str) -> Option<usize> {
        self.scope.iter().rev().copied().find(|index| {
            self.bindings
                .get(*index)
                .is_some_and(|b| b.linkage.as_deref().unwrap_or(&b.symbol.name) == name)
        })
    }

    fn read(&mut self, name: &str) {
        if let Some(index) = self.find_in_scope(name) {
            let origin = self.bindings.get_mut(index).and_then(|binding| {
                binding.used = true;
                binding.failure_origin
            });
            if let Some(root) = origin.and_then(|i| self.bindings.get_mut(i)) {
                root.failure_consumed = true;
            }
        }
    }

    fn alias_failure_payload(&mut self, binding: Option<usize>, name: &str, value: &Expr) -> bool {
        let Expr::Identifier(source) = value else {
            return false;
        };
        let Some(src_i) = self.find_in_scope(source) else {
            return false;
        };
        let Some(root) = self.bindings.get(src_i).and_then(|b| b.failure_origin) else {
            return false;
        };
        self.mark_used(src_i);
        if name.starts_with('_') {
            if let Some(o) = self.bindings.get_mut(root) {
                o.failure_consumed = true;
            }
        } else if let Some(t) = binding.and_then(|i| self.bindings.get_mut(i)) {
            t.failure_origin = Some(root);
        }
        true
    }

    fn statement(&mut self, statement: &Stmt, parent: Owner<'_>, scope: BindingScope) {
        match statement {
            Stmt::Function {
                name,
                parameters,
                body,
                position,
                ..
            } => {
                let label = osprey_ast::symbol::demangle(name).unwrap_or_else(|| name.clone());
                self.parameters(
                    parameters,
                    body,
                    Owner {
                        name: &label,
                        position: *position,
                        function: Some(name),
                    },
                    self.types.param_types(name).unwrap_or_default(),
                );
            }
            Stmt::Let {
                name,
                value,
                position,
                ..
            } => {
                let owner = Owner {
                    name,
                    position: *position,
                    ..parent
                };
                let binding = self.let_binding(owner, scope);
                if !self.alias_failure_payload(binding, name, value) {
                    self.expression(value, owner);
                }
                self.scope.extend(binding);
            }
            Stmt::Namespace { body, .. } => {
                let depth = self.scope.len();
                for statement in body {
                    self.statement(statement, parent, scope);
                }
                self.scope.truncate(depth);
            }
            Stmt::Expr {
                value, position, ..
            } => self.expression(
                value,
                Owner {
                    position: parent.position.or(*position),
                    ..parent
                },
            ),
            Stmt::Assignment { value, .. } => {
                self.expression(value, parent);
            }
            _ => AstNode::Statement(statement).for_each_child(|node| self.node(node, parent)),
        }
    }

    fn let_binding(&mut self, owner: Owner<'_>, scope: BindingScope) -> Option<usize> {
        let ty = self.types.source_let_type(owner.function, owner.position);
        let candidate = match scope {
            BindingScope::File => {
                ty.is_some_and(|ty| ty.is_named(names::RESULT)) && !(self.contract)(owner.name)
            }
            BindingScope::Local => true,
            BindingScope::OtherDeclaration => false,
        };
        // A `let` with no source position, or with one a frontend made, is the
        // compiler's own: a flavor's loop or branch join rebinding a local it
        // carries, or an in-place write (`rows.add(1)`). The user's
        // variable lives on through it, so neither it nor the binding it
        // shadows is the user's unused variable (#715, #745).
        let synthetic = owner.position.is_none_or(osprey_ast::is_generated_site);
        if synthetic && let Some(shadowed) = self.find_in_scope(owner.name) {
            self.mark_used(shadowed);
        }
        candidate.then(|| {
            let index = self.declare(owner.name, UnusedKind::Variable, owner);
            self.check_result_type(index, ty);
            if synthetic {
                self.mark_used(index);
            }
            index
        })
    }

    fn node(&mut self, node: AstNode<'_>, owner: Owner<'_>) {
        match node {
            AstNode::Statement(statement) => {
                self.statement(statement, owner, BindingScope::OtherDeclaration);
            }
            AstNode::Expression(expression) => self.expression(expression, owner),
        }
    }

    fn parameters(
        &mut self,
        parameters: &[Parameter],
        body: &Expr,
        owner: Owner<'_>,
        types: &[Type],
    ) {
        let depth = self.scope.len();
        for (index, parameter) in parameters.iter().enumerate() {
            let _ = self.bind(
                &parameter.name,
                UnusedKind::Parameter,
                owner,
                types.get(index),
            );
        }
        self.expression(source_body(parameters, body), owner);
        self.scope.truncate(depth);
    }

    fn expression(&mut self, expression: &Expr, owner: Owner<'_>) {
        if let Some(name) = self
            .method_reads
            .get(&std::ptr::from_ref(expression).addr())
            .cloned()
        {
            self.read(&name);
        }
        match expression {
            Expr::Identifier(name) => self.read(name),
            Expr::Path(path) => self.read(&path.to_string()),
            Expr::Lambda {
                parameters,
                body,
                position,
                ..
            } => {
                let types = match self.types.lambda_type(owner.function, *position) {
                    Some(Type::Fun { params, .. }) => params.as_slice(),
                    _ => &[],
                };
                self.parameters(
                    parameters,
                    body,
                    Owner {
                        name: "<lambda>",
                        position: *position,
                        ..owner
                    },
                    types,
                );
            }
            Expr::Block {
                statements, value, ..
            } => self.block(statements, value.as_deref(), owner),
            Expr::Match { value, arms } => {
                self.expression(value, owner);
                self.arms(arms, owner);
            }
            Expr::Select { operations, arms } => {
                for operand in operations
                    .iter()
                    .flat_map(osprey_ast::SelectOperation::operands)
                {
                    self.expression(operand, owner);
                }
                self.arms(arms, owner);
            }
            Expr::Handler {
                effect,
                arms,
                body,
                return_clause,
                finally,
                position,
                ..
            } => {
                // A capability-named handler reads that binding ([EFFECTS-INSTANCE]).
                self.read(osprey_ast::effect_name::base(effect));
                let site =
                    position.and_then(|at| self.types.handler_ops.get(&(at.line, at.column)));
                self.handler(effect, arms, body, owner, site);
                for clause in return_clause.iter().chain(finally) {
                    self.expression(clause, owner);
                }
            }
            Expr::Perform { effect, .. } | Expr::Mask { effect, .. } => {
                self.read(osprey_ast::effect_name::base(effect));
                self.children(expression, owner);
            }
            _ => self.children(expression, owner),
        }
    }

    fn children(&mut self, expression: &Expr, owner: Owner<'_>) {
        match expression {
            Expr::Update { record, .. } => self.read(record),
            Expr::TypeConstructor { name, .. } if !self.constructors.contains(name) => {
                self.read(name);
            }
            _ => {}
        }
        AstNode::Expression(expression).for_each_child(|node| self.node(node, owner));
    }

    fn block(&mut self, statements: &[Stmt], value: Option<&Expr>, owner: Owner<'_>) {
        let depth = self.scope.len();
        for statement in statements {
            self.statement(statement, owner, BindingScope::Local);
        }
        if let Some(value) = value {
            self.expression(value, owner);
        }
        self.scope.truncate(depth);
    }

    fn arms(&mut self, arms: &[osprey_ast::MatchArm], owner: Owner<'_>) {
        for arm in arms {
            let depth = self.scope.len();
            let position = match &arm.body {
                Expr::Block { position, .. } => *position,
                _ => None,
            };
            for name in
                pattern_binders_where(&arm.pattern, &|name| !self.constructors.contains(name))
            {
                let ty = position.and_then(|at| self.types.binder_type(&name, at, at));
                let index = self.bind(&name, UnusedKind::PatternBinding, owner, ty);
                if position.is_some_and(|at| {
                    self.types
                        .failure_binders
                        .contains(&((at.line, at.column), name.clone()))
                }) && let Some(binding) = self.bindings.get_mut(index)
                {
                    binding.failure_origin = Some(index);
                    binding.symbol.warning.position = position.or(owner.position);
                    mark_failure_payload(&mut binding.symbol);
                }
            }
            self.expression(&arm.body, owner);
            self.scope.truncate(depth);
        }
    }

    fn handler(
        &mut self,
        effect: &str,
        arms: &[osprey_ast::HandlerArm],
        body: &Expr,
        owner: Owner<'_>,
        site: Option<&crate::info::HandlerSite>,
    ) {
        let effect = osprey_ast::symbol::demangle_message(effect);
        for arm in arms {
            let depth = self.scope.len();
            let name = format!("{effect}.{}", arm.operation);
            let arm_owner = Owner {
                name: &name,
                position: arm.position,
                ..owner
            };
            let op = site.and_then(|site| site.ops.get(&arm.operation));
            for (index, parameter) in arm.params.iter().enumerate() {
                let ty = op.and_then(|op| op.params.get(index));
                let _ = self.bind(parameter, UnusedKind::HandlerParameter, arm_owner, ty);
            }
            self.expression(&arm.body, arm_owner);
            self.scope.truncate(depth);
        }
        self.expression(body, owner);
    }
}

/// Only explicit lowering provenance authorizes skipping constraint aliases.
/// A user-written `let x = x` remains an independent local declaration.
fn source_body<'a>(parameters: &[Parameter], mut body: &'a Expr) -> &'a Expr {
    for _ in parameters
        .iter()
        .filter(|parameter| parameter.inline_constraint)
    {
        if let Expr::Block {
            statements,
            value: Some(value),
            ..
        } = body
            && matches!(statements.as_slice(), [Stmt::Let { .. }])
        {
            body = value;
        }
    }
    body
}
