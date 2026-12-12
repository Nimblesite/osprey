//! Read-based lexical diagnostics. Implements [TYPE-WARNINGS-UNUSED].
//!
//! Bindings carry identities, so a shadowing declaration cannot accidentally
//! count as a read of its namesake. Only expression-local bindings are
//! candidates: a top-level name can be an exported or native entry point.

use std::collections::{HashMap, HashSet};

use osprey_ast::{AstNode, AstVisitor, Expr, Parameter, Position, Program, Stmt};

use crate::{
    check::infer_checked, lint_level::UNUSED_RESULT, methods, pattern::pattern_binders_where,
    ty::names, ProgramTypes, Type, TypeWarning,
};

/// The source binding form behind an unused-symbol diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusedKind {
    /// A lexical `let` or `mut` binding.
    Variable,
    /// A function or lambda parameter.
    Parameter,
    /// A match/select pattern binder.
    PatternBinding,
    /// An operation parameter in a handler arm.
    HandlerParameter,
}

impl UnusedKind {
    /// Stable diagnostic code used by compiler and editor clients.
    #[must_use]
    pub const fn rule(self) -> &'static str {
        match self {
            Self::Variable => "unused-variable",
            Self::Parameter => "unused-parameter",
            Self::PatternBinding => "unused-pattern-binding",
            Self::HandlerParameter => "unused-handler-parameter",
        }
    }
}

/// An unused binding and the source identity needed to locate its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusedSymbol {
    /// Compiler diagnostic, anchored to the owning source declaration.
    pub warning: TypeWarning,
    /// The source name, independent of the rendered message.
    pub name: String,
    /// The declaration form clients should locate.
    pub kind: UnusedKind,
    /// `let`, function/lambda, handler-arm, or top-level expression position;
    /// patterns inherit the nearest owner because they carry no AST position.
    pub owner_position: Option<Position>,
    /// Earlier binders with this owner, kind, and name, including used ones.
    /// This disambiguates repeated names in separate arms of the same owner.
    pub occurrence: usize,
}

struct Binding {
    symbol: UnusedSymbol,
    used: bool,
}

#[derive(Clone, Copy)]
struct Owner<'a> {
    name: &'a str,
    position: Option<Position>,
    function: Option<&'a str>,
}

struct Analysis<'a> {
    types: &'a ProgramTypes,
    bindings: Vec<Binding>,
    scope: Vec<usize>,
    method_reads: HashMap<usize, String>,
    constructors: HashSet<String>,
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
/// Names beginning with `_`, compiler-generated names, and declarations
/// outside expression scopes are intentionally excluded. Assigning a mutable
/// local does not read it; closure, handler, and fiber captures do.
#[must_use]
pub fn unused_symbols(program: &Program) -> Vec<UnusedSymbol> {
    let Ok(types) = infer_checked(program) else {
        return Vec::new();
    };
    unused_symbols_with_types(program, &types)
}

pub(crate) fn unused_symbols_with_types(
    program: &Program,
    types: &ProgramTypes,
) -> Vec<UnusedSymbol> {
    let mut analysis = Analysis {
        types,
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
        analysis.statement(statement, owner, false);
    }
    analysis.bindings.into_iter().filter_map(unused).collect()
}

fn unused(binding: Binding) -> Option<UnusedSymbol> {
    let name = &binding.symbol.name;
    (!binding.used && !name.is_empty() && !name.starts_with(['_', '$'])).then_some(binding.symbol)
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
            let symbol = &mut binding.symbol;
            symbol.warning.rule = UNUSED_RESULT;
            symbol.warning.message = format!(
                "The Result `{}` is never checked. Handle it with `match` or `?:`.",
                symbol.name
            );
        }
    }

    fn declare(&mut self, name: &str, kind: UnusedKind, owner: Owner<'_>) -> usize {
        let occurrence = self
            .bindings
            .iter()
            .filter(|binding| {
                let symbol = &binding.symbol;
                symbol.owner_position == owner.position
                    && symbol.kind == kind
                    && symbol.name == name
            })
            .count();
        let index = self.bindings.len();
        self.bindings.push(Binding {
            symbol: symbol(name, kind, owner, occurrence),
            used: false,
        });
        index
    }

    fn read(&mut self, name: &str) {
        for index in self.scope.iter().rev() {
            if let Some(binding) = self.bindings.get_mut(*index)
                && binding.symbol.name == name
            {
                binding.used = true;
                break;
            }
        }
    }

    fn statement(&mut self, statement: &Stmt, parent: Owner<'_>, local: bool) {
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
                let binding = local.then(|| {
                    let index = self.declare(name, UnusedKind::Variable, owner);
                    self.check_result_type(
                        index,
                        self.types.source_let_type(owner.function, *position),
                    );
                    index
                });
                self.expression(value, owner);
                self.scope.extend(binding);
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

    fn node(&mut self, node: AstNode<'_>, owner: Owner<'_>) {
        match node {
            AstNode::Statement(statement) => self.statement(statement, owner, false),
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
            self.statement(statement, owner, true);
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
                    let warning = &mut binding.symbol.warning;
                    warning.rule = UNUSED_RESULT;
                    warning.message = format!(
                        "The failure payload `{name}` is never read. Bind it to `_` to discard it."
                    );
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

fn symbol(name: &str, kind: UnusedKind, owner: Owner<'_>, occurrence: usize) -> UnusedSymbol {
    let message = match kind {
        UnusedKind::Variable => format!("The variable `{name}` is never used. Remove it."),
        UnusedKind::Parameter => {
            format!("The parameter `{name}` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_{name}`.")
        }
        UnusedKind::PatternBinding => {
            format!("The pattern binding `{name}` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there.")
        }
        UnusedKind::HandlerParameter => format!(
            "The parameter `{name}` of handler `{}` is never used. Remove it. Only if the operation's signature requires it, rename it `_{name}`.",
            owner.name
        ),
    };
    UnusedSymbol {
        warning: TypeWarning {
            message,
            position: owner.position,
            rule: kind.rule(),
        },
        name: name.to_owned(),
        kind,
        owner_position: owner.position,
        occurrence,
    }
}

/// Only a resolved UFCS fallback reads the method's value name. A same-named
/// callable record field must not keep an unrelated local binding alive.
fn method_reads(
    program: &Program,
    targets: &methods::Targets,
    resolved_deferred: Option<&HashMap<usize, bool>>,
) -> HashMap<usize, String> {
    struct Collector<'a> {
        targets: &'a methods::Targets,
        resolved_deferred: Option<&'a HashMap<usize, bool>>,
        index: usize,
        reads: HashMap<usize, String>,
    }
    impl AstVisitor for Collector<'_> {
        fn expression(&mut self, expression: &Expr) {
            let is_ufcs_read = match self.targets.get(&self.index) {
                Some(methods::Target::Function) => true,
                Some(methods::Target::Deferred(_)) => self
                    .resolved_deferred
                    .and_then(|resolved| resolved.get(&self.index).copied())
                    .unwrap_or(true),
                _ => false,
            };
            if is_ufcs_read && let Some(parts) = methods::parts(expression) {
                drop(self.reads.insert(
                    std::ptr::from_ref(expression).addr(),
                    parts.method.to_owned(),
                ));
            }
            self.index += 1;
        }
    }
    let mut collector = Collector {
        targets,
        resolved_deferred,
        index: 0,
        reads: HashMap::new(),
    };
    osprey_ast::walk_program(program, &mut collector);
    collector.reads
}
