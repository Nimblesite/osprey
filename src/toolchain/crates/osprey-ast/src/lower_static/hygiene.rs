//! Resolve lexical value bindings before static terms move between scopes.
use crate::mutate::{children_mut, statement_children_mut};
use crate::{Expr, MatchArm, Parameter, Pattern, Program, Stmt};
use std::collections::BTreeMap;

type Names = BTreeMap<String, String>;

/// The names in scope. One map serves every nested scope: `shadowed` holds what
/// each binding replaced, so leaving a scope undoes only its own bindings. A
/// copy per block, lambda and arm made this pass the square of a program's size.
#[derive(Default)]
struct Scope {
    names: Names,
    shadowed: Vec<(String, Option<String>)>,
}

impl Scope {
    fn insert(&mut self, name: String, resolved: String) {
        let replaced = self.names.insert(name.clone(), resolved);
        self.shadowed.push((name, replaced));
    }

    /// Undo the bindings made since `shadowed` was `depth` long, newest first.
    fn leave(&mut self, depth: usize) {
        while self.shadowed.len() > depth
            && let Some((name, replaced)) = self.shadowed.pop()
        {
            drop(match replaced {
                Some(outer) => self.names.insert(name, outer),
                None => self.names.remove(&name),
            });
        }
    }
}

#[derive(Default)]
struct Resolver {
    next: u32,
    labels: BTreeMap<String, Names>,
    constructors: BTreeMap<String, Vec<String>>,
    /// The names the first alternative of an or-pattern chose: every later
    /// alternative binds the same variable, so it reuses them ([PATTERN-OR-BINDINGS]).
    pinned: Option<Names>,
}

pub(super) fn resolve(program: &Program) -> Program {
    let mut naming = Resolver::default();
    naming.collect_constructors(program);
    let mut resolved = program.clone();
    naming.statements(&mut resolved.statements, &mut Scope::default(), true);
    // A call can precede its declaration, so argument labels follow resolution.
    for statement in &mut resolved.statements {
        statement_children_mut(statement, &mut |value| naming.argument_labels(value));
    }
    resolved
}

impl Resolver {
    /// Run `walk` in a scope nested in `scope`, whose bindings end with it.
    fn nested<R>(&mut self, scope: &mut Scope, walk: impl FnOnce(&mut Self, &mut Scope) -> R) -> R {
        let depth = scope.shadowed.len();
        let result = walk(self, scope);
        scope.leave(depth);
        result
    }

    fn fresh(&mut self, name: &str) -> String {
        self.next = self.next.saturating_add(1);
        format!("{name}$stage{}", self.next)
    }

    /// Introduce `name` in this block: a top-level binding is its own
    /// resolution, a nested one is renamed out of the way of its siblings.
    fn bind_block(&mut self, name: &mut String, scope: &mut Scope, top: bool) {
        if top {
            scope.insert(name.clone(), name.clone());
        } else {
            self.bind(name, scope);
        }
    }

    fn bind(&mut self, name: &mut String, scope: &mut Scope) {
        let pinned = self
            .pinned
            .as_ref()
            .and_then(|chosen| chosen.get(name.as_str()))
            .cloned();
        let resolved = pinned.unwrap_or_else(|| self.fresh(name));
        scope.insert(name.clone(), resolved.clone());
        *name = resolved;
    }

    fn reference(name: &mut String, names: &Names) {
        if let Some(resolved) = names.get(name) {
            name.clone_from(resolved);
        }
    }

    fn statements(&mut self, statements: &mut [Stmt], scope: &mut Scope, top: bool) {
        // Named functions are recursive and visible throughout their block.
        for statement in &mut *statements {
            if let Stmt::Function { name, .. } = statement {
                self.bind_block(name, scope, top);
            }
        }
        for statement in statements {
            self.statement(statement, scope, top);
        }
    }

    fn statement(&mut self, statement: &mut Stmt, scope: &mut Scope, top: bool) {
        match statement {
            Stmt::Let { name, value, .. } => {
                self.expression(value, scope);
                self.bind_block(name, scope, top);
            }
            Stmt::Assignment { name, value, .. } => {
                Self::reference(name, &scope.names);
                self.expression(value, scope);
            }
            Stmt::Function {
                name,
                parameters,
                body,
                ..
            } => {
                let labels = self.function(parameters, body, scope);
                drop(self.labels.insert(name.clone(), labels));
            }
            Stmt::Namespace { body, .. } => {
                self.nested(scope, |naming, scope| naming.statements(body, scope, true));
            }
            Stmt::Module { body, .. } => self.nested(scope, |naming, scope| {
                for item in body {
                    naming.statement(&mut item.declaration, scope, true);
                }
            }),
            _ => statement_children_mut(statement, &mut |value| self.expression(value, scope)),
        }
    }

    fn function(
        &mut self,
        parameters: &mut [Parameter],
        body: &mut Expr,
        scope: &mut Scope,
    ) -> Names {
        self.nested(scope, |naming, scope| {
            let mut labels = Names::new();
            for parameter in parameters {
                let original = parameter.name.clone();
                naming.bind(&mut parameter.name, scope);
                drop(labels.insert(original, parameter.name.clone()));
            }
            naming.expression(body, scope);
            labels
        })
    }

    fn expression(&mut self, expression: &mut Expr, scope: &mut Scope) {
        match expression {
            Expr::Identifier(name) => Self::reference(name, &scope.names),
            Expr::Block {
                statements, value, ..
            } => self.nested(scope, |naming, scope| {
                naming.statements(statements, scope, false);
                if let Some(value) = value {
                    naming.expression(value, scope);
                }
            }),
            Expr::Lambda {
                parameters, body, ..
            } => {
                drop(self.function(parameters, body, scope));
            }
            Expr::Handler {
                arms,
                body,
                return_clause,
                finally,
                ..
            } => {
                for arm in arms {
                    self.nested(scope, |naming, scope| {
                        for name in &mut arm.params {
                            naming.bind(name, scope);
                        }
                        naming.expression(&mut arm.body, scope);
                    });
                }
                self.expression(body, scope);
                for clause in return_clause.iter_mut().chain(finally.iter_mut()) {
                    self.expression(clause, scope);
                }
            }
            Expr::Match { value, arms } => {
                self.expression(value, scope);
                self.arms(arms, scope);
            }
            Expr::Select { operations, arms } => {
                for operand in operations
                    .iter_mut()
                    .flat_map(crate::SelectOperation::operands_mut)
                {
                    self.expression(operand, scope);
                }
                self.arms(arms, scope);
            }
            Expr::TypeConstructor { name, fields, .. }
            | Expr::Update {
                record: name,
                fields,
            } => {
                Self::reference(name, &scope.names);
                for field in fields {
                    self.expression(&mut field.value, scope);
                }
            }
            _ => children_mut(expression, &mut |child| self.expression(child, scope)),
        }
    }

    fn arms(&mut self, arms: &mut [MatchArm], scope: &mut Scope) {
        for arm in arms {
            self.nested(scope, |naming, scope| {
                naming.pattern(&mut arm.pattern, scope);
                naming.expression(&mut arm.body, scope);
            });
        }
    }

    fn pattern(&mut self, pattern: &mut Pattern, scope: &mut Scope) {
        match pattern {
            Pattern::Binding(name) if self.constructors.contains_key(name) => {}
            Pattern::Binding(name) | Pattern::TypeAnnotated { name, .. } => self.bind(name, scope),
            Pattern::Constructor {
                name,
                fields,
                sub_patterns,
            } => {
                if name == "Success" || name == "Error" {
                    // `value`, `message` and the `?:` payload are field labels
                    // the checker types by name ([PATTERN-RESULT-DEFAULT]), so
                    // they keep their spelling and shadow by scope alone.
                    for binder in fields.iter().filter(|_| sub_patterns.is_empty()) {
                        scope.insert(binder.clone(), binder.clone());
                    }
                } else if let Some(order) = self
                    .constructors
                    .get(name)
                    .filter(|order| !order.is_empty() && !fields.is_empty())
                {
                    *sub_patterns = order
                        .iter()
                        .map(
                            |field| match fields.iter().position(|label| label == field) {
                                Some(index) if !sub_patterns.is_empty() => sub_patterns
                                    .get(index)
                                    .cloned()
                                    .unwrap_or(Pattern::Wildcard),
                                Some(_) => Pattern::Binding(field.clone()),
                                None => Pattern::Wildcard,
                            },
                        )
                        .collect();
                    fields.clear();
                }
                for pattern in sub_patterns {
                    self.pattern(pattern, scope);
                }
            }
            Pattern::Structural { fields, .. } => {
                for (_, slot) in fields.iter_mut() {
                    self.pattern(slot, scope);
                }
            }
            Pattern::List { elements, rest } => {
                for pattern in elements {
                    self.pattern(pattern, scope);
                }
                if let Some(name) = rest {
                    self.bind(name, scope);
                }
            }
            Pattern::Or(alternatives) => self.alternatives(alternatives, scope),
            Pattern::Wildcard | Pattern::Literal(_) => {}
        }
    }

    /// The first alternative chooses each binder's name; every later one binds
    /// those same names, in a scope of its own.
    fn alternatives(&mut self, alternatives: &mut [Pattern], scope: &mut Scope) {
        let Some((first, rest)) = alternatives.split_first_mut() else {
            return;
        };
        self.pattern(first, scope);
        let outer = self.pinned.replace(scope.names.clone());
        for alternative in rest {
            self.nested(scope, |naming, scope| naming.pattern(alternative, scope));
        }
        self.pinned = outer;
    }

    fn argument_labels(&self, expression: &mut Expr) {
        if let Expr::Call {
            function,
            named_arguments,
            ..
        } = expression
        {
            let callee = match function.as_ref() {
                Expr::TypeApply { function, .. } => function.as_ref(),
                other => other,
            };
            if let Expr::Identifier(name) = callee
                && let Some(labels) = self.labels.get(name)
            {
                for argument in named_arguments {
                    Self::reference(&mut argument.name, labels);
                }
            }
        }
        children_mut(expression, &mut |child| self.argument_labels(child));
    }

    fn collect_constructors(&mut self, program: &Program) {
        struct Collector<'a>(&'a mut BTreeMap<String, Vec<String>>);
        impl crate::AstVisitor for Collector<'_> {
            fn statement(&mut self, statement: &Stmt) {
                if let Stmt::Type { variants, .. } = statement {
                    for variant in variants {
                        drop(
                            self.0.insert(
                                variant.name.clone(),
                                variant
                                    .fields
                                    .iter()
                                    .map(|field| field.name.clone())
                                    .collect(),
                            ),
                        );
                    }
                }
            }
        }
        for name in ["Success", "Error", "Some", "None"] {
            drop(self.constructors.insert(name.to_owned(), Vec::new()));
        }
        crate::walk_program(program, &mut Collector(&mut self.constructors));
    }
}
