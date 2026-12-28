//! Compile each example in its declaration's lexical scope, with a fresh entry.
//! Implements [DOC-DOCTEST-HARNESS].

use osprey_ast::{Expr, ModuleItem, Program, Stmt, SymbolPath, Visibility};
use osprey_project::{ProjectConfig, SourceFile};

const RUNNER_ROLE: &str = "documentation_example";

/// One example as the checker reads it and as the backend lowers it. The two
/// differ only where a project declares an opaque alias
/// ([`osprey_project::AssembledProject::backend`]).
pub(super) struct Example {
    pub(super) checked: Program,
    pub(super) backend: Program,
}

pub(super) fn program(
    sources: &[SourceFile],
    config: Option<&ProjectConfig>,
    source_index: usize,
    scope: &[usize],
    mut snippet: Program,
) -> Result<Example, String> {
    let entry_index = config
        .and_then(|project| entry_source_index(project, sources))
        .unwrap_or(source_index);
    let mut sources = sources.to_vec();
    let source = sources
        .get_mut(source_index)
        .ok_or("documentation source is missing")?;
    // The Dart core is a namespace of its own, never part of the scope the
    // example is written in. The example's holds what every Dart file here and
    // the example need, so it stands in place of the project's.
    let core: Vec<_> = snippet
        .statements
        .extract_if(.., |statement| is_dart_core(statement))
        .collect();
    let has_main = snippet.statements.iter().any(is_main);
    let call = inject(&mut source.program.statements, scope, snippet)?;
    if !core.is_empty() {
        for source in &mut sources {
            let own = &mut source.program.statements;
            own.retain(|statement| !is_dart_core(statement));
        }
        if let Some(source) = sources.get_mut(source_index) {
            source.program.statements.extend(core);
        }
    }
    super::entry::qualify(&mut sources, config);
    for source in &mut sources {
        super::entry::discard(&mut source.program.statements);
    }
    let entry_call = if entry_index == source_index {
        call
    } else {
        let project = config.ok_or("documentation project config is missing")?;
        let namespace = project.default_namespace.as_ref().unwrap_or(&project.name);
        qualified_call(vec![namespace.clone(), runner(scope.len())])
    };
    sources
        .get_mut(entry_index)
        .ok_or("documentation entry source is missing")?
        .program
        .statements
        .push(if has_main {
            entry_main(entry_call)
        } else {
            expression(entry_call)
        });
    assemble(&sources, config, entry_index)
}

/// The project's own entry source when one is configured or holds top-level
/// entry state ([MODULES-FILE-SCOPE-BINDING]), so `--doctests` keeps that
/// source as the entry instead of demoting its file-scope `mut` cells.
fn entry_source_index(config: &ProjectConfig, sources: &[SourceFile]) -> Option<usize> {
    if let Some(configured) = &config.entry {
        let canonical = std::fs::canonicalize(config.directory.join(configured)).ok();
        return sources.iter().position(|source| match &canonical {
            Some(entry) => std::fs::canonicalize(&source.path).is_ok_and(|path| path == *entry),
            None => source.path == *configured || source.path.ends_with(configured),
        });
    }
    let mut_owners: Vec<_> = sources
        .iter()
        .enumerate()
        .filter(|(_, source)| has_top_level_mut(&source.program.statements))
        .map(|(index, _)| index)
        .collect();
    match mut_owners.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

fn has_top_level_mut(statements: &[Stmt]) -> bool {
    statements.iter().any(|statement| match statement {
        Stmt::Let { mutable: true, .. } => true,
        Stmt::Namespace { body, .. } => has_top_level_mut(body),
        _ => false,
    })
}

/// Whether `statement` is the core that every Dart program is given.
pub(super) fn is_dart_core(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Namespace { name, .. } if name.label() == osprey_syntax::DART_BUNDLED_NAMESPACE)
}

/// The names of the functions `snippet` declares itself.
pub(super) fn declared(snippet: &Program) -> std::collections::BTreeSet<String> {
    snippet
        .statements
        .iter()
        .filter_map(|stmt| match stmt {
            Stmt::Function { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The example's program without the functions and constants nothing in it reaches, by name or as
/// a method (`x.f()` calls `f`, so `f` stays); every name in `keep` is reached. A package's hoisted
/// constant tables are built only when the example reads them (#509).
pub(super) fn reachable(
    mut program: Program,
    keep: &std::collections::BTreeSet<String>,
) -> Program {
    let constants = osprey_project::constant_bindings(&program.statements);
    let unread = |stmt: &Stmt| match stmt {
        Stmt::Function { .. } => true,
        Stmt::Let { name, .. } => constants.contains(name),
        _ => false,
    };
    let roots: Vec<_> = program
        .statements
        .iter()
        .filter(|stmt| !unread(stmt))
        .collect();
    let mut names = keep.clone();
    osprey_ast::freevars::free_idents_of_stmts(&roots, None, &mut names);
    for root in &roots {
        methods(root, &mut names);
    }
    loop {
        let before = names.len();
        for statement in &program.statements {
            match statement {
                Stmt::Function { name, body, .. } if names.contains(name) => {
                    osprey_ast::freevars::free_idents(body, &mut names);
                    methods(statement, &mut names);
                }
                Stmt::Let { name, value, .. }
                    if constants.contains(name) && names.contains(name) =>
                {
                    osprey_ast::freevars::free_idents(value, &mut names);
                }
                _ => {}
            }
        }
        if before == names.len() {
            break;
        }
    }
    program.statements.retain(|stmt| match stmt {
        Stmt::Function { name, .. } | Stmt::Let { name, .. } if unread(stmt) => {
            names.contains(name)
        }
        _ => true,
    });
    program
}

/// Add the name of every method `statement` calls to `names`.
fn methods(statement: &Stmt, names: &mut std::collections::BTreeSet<String>) {
    struct Methods<'a>(&'a mut std::collections::BTreeSet<String>);
    impl osprey_ast::AstVisitor for Methods<'_> {
        fn expression(&mut self, expression: &Expr) {
            if let Expr::MethodCall { method, .. } = expression {
                let _ = self.0.insert(method.clone());
            }
        }
    }
    osprey_ast::walk_statement(statement, &mut Methods(names));
}

fn assemble(
    sources: &[SourceFile],
    config: Option<&ProjectConfig>,
    index: usize,
) -> Result<Example, String> {
    let source = sources
        .get(index)
        .ok_or("documentation source is missing")?;
    if config.is_none() && !osprey_project::needs_assembly(&source.program) {
        return Ok(Example {
            checked: source.program.clone(),
            backend: source.program.clone(),
        });
    }
    let root = source
        .path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut config = config
        .cloned()
        .unwrap_or_else(|| ProjectConfig::for_root(root));
    config.entry = Some(source.path.clone());
    osprey_project::assemble(&config, sources)
        .map(|project| Example {
            backend: project.backend_program().clone(),
            checked: project.program,
        })
        .map_err(|errors| crate::project::format_project_errors(&errors, "doctest"))
}

fn inject(statements: &mut Vec<Stmt>, scope: &[usize], body: Program) -> Result<Expr, String> {
    let Some((&index, remaining)) = scope.split_first() else {
        install_snippet(statements, body);
        return Ok(call(Expr::Identifier(runner(0))));
    };
    let statement = statements
        .get_mut(index)
        .ok_or("documentation scope is missing")?;
    let target = inject_container(statement, remaining, body)?;
    statements.push(function(scope.len(), target));
    Ok(call(Expr::Identifier(runner(scope.len()))))
}

fn inject_container(
    statement: &mut Stmt,
    scope: &[usize],
    example: Program,
) -> Result<Expr, String> {
    match statement {
        Stmt::Namespace { name, body, .. } => {
            drop(inject(body, scope, example)?);
            Ok(qualified_call(vec![
                name.label().to_string(),
                runner(scope.len()),
            ]))
        }
        Stmt::Module { path, body, .. } => {
            inject_module(body, scope, example)?;
            let mut segments = path.segments.clone();
            segments.push(runner(scope.len()));
            Ok(qualified_call(segments))
        }
        _ => Err("documentation scope is not a namespace or module".into()),
    }
}

fn inject_module(
    items: &mut Vec<ModuleItem>,
    scope: &[usize],
    body: Program,
) -> Result<(), String> {
    let mut statements: Vec<_> = items
        .iter()
        .map(|item| (*item.declaration).clone())
        .collect();
    drop(inject(&mut statements, scope, body)?);
    for (index, declaration) in statements.into_iter().enumerate() {
        if let Some(item) = items.get_mut(index) {
            *item.declaration = declaration;
        } else {
            items.push(ModuleItem {
                visibility: Visibility::Exported,
                opaque: false,
                declaration: Box::new(declaration),
            });
        }
    }
    Ok(())
}

fn install_snippet(statements: &mut Vec<Stmt>, snippet: Program) {
    let locals = snippet
        .statements
        .iter()
        .filter_map(|statement| {
            if let Stmt::Let { name, .. } = statement {
                Some(name.clone())
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut executable = Vec::new();
    let mut main = None;
    for statement in snippet.statements {
        match capture_helper(statement, &locals) {
            Stmt::Function { name, body, .. } if name == "main" => main = Some(body),
            statement @ (Stmt::Expr { .. } | Stmt::Let { .. } | Stmt::Assignment { .. }) => {
                executable.push(statement);
            }
            declaration => statements.push(declaration),
        }
    }
    statements.push(function(
        0,
        Expr::Block {
            position: None,
            statements: executable,
            value: main.map(Box::new),
        },
    ));
}

fn capture_helper(statement: Stmt, locals: &std::collections::BTreeSet<String>) -> Stmt {
    let Stmt::Function {
        ref name,
        ref type_params,
        ref parameters,
        ref body,
        ..
    } = statement
    else {
        return statement;
    };
    if name == "main" {
        return statement;
    }
    let mut free = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents(body, &mut free);
    for parameter in parameters {
        let _ = free.remove(&parameter.name);
    }
    if !type_params.is_empty() || free.is_disjoint(locals) {
        return statement;
    }
    let Stmt::Function {
        name,
        parameters,
        return_type,
        body,
        doc,
        position,
        ..
    } = statement
    else {
        return statement;
    };
    Stmt::Let {
        name,
        mutable: false,
        ty: None,
        value: Expr::Lambda {
            parameters,
            return_type,
            body: Box::new(body),
            position,
        },
        doc,
        position,
    }
}

/// Implements [DOC-DOCTEST-WRAPPER-DEPTH].
/// The wrapper at `depth` levels above the example. Every level has its own
/// name: a project's `default_namespace` can move the outermost wrapper into the
/// namespace that already holds an inner one.
fn runner(depth: usize) -> String {
    osprey_ast::generated_name(RUNNER_ROLE, depth)
}

fn qualified_call(segments: Vec<String>) -> Expr {
    call(Expr::Path(SymbolPath::new(segments)))
}

fn call(function: Expr) -> Expr {
    Expr::Call {
        function: Box::new(function),
        arguments: Vec::new(),
        named_arguments: Vec::new(),
    }
}

fn expression(value: Expr) -> Stmt {
    Stmt::Expr {
        value,
        doc: None,
        position: None,
    }
}

fn is_main(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Function { name, .. } if name == "main")
}

/// The program's own `main`: what the example's answers is the program's status,
/// so an example that fails that way fails its check.
fn entry_main(call: Expr) -> Stmt {
    named_function("main".to_owned(), call)
}

fn function(depth: usize, body: Expr) -> Stmt {
    named_function(runner(depth), body)
}

fn named_function(name: String, body: Expr) -> Stmt {
    Stmt::Function {
        name,
        type_params: Vec::new(),
        parameters: Vec::new(),
        return_type: None,
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body,
        doc: None,
        position: None,
    }
}

#[cfg(test)]
mod tests {
    use osprey_ast::Stmt;

    fn kept(source: &str) -> Vec<String> {
        let program = osprey_syntax::parse_program(source).program;
        super::reachable(program, &std::collections::BTreeSet::new())
            .statements
            .iter()
            .filter_map(|statement| match statement {
                Stmt::Function { name, .. } | Stmt::Let { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    /// A package's constant tables are built only when the example reads them, directly or through
    /// a function or another constant it reaches (#509); an effect or a mutable cell always runs.
    #[test]
    fn an_example_keeps_only_the_constants_and_functions_it_reaches() {
        let source = "let digits = [1, 2, 3]\nlet table = [digits, [4]]\nlet unused = [5, 6]\n\
            let unusedText = \"${unused}\"\nlet started = print(\"start\")\nmut count = 0\n\
            fn first() = table\nfn never() = unused\nprint(toString(first()))\n";
        assert_eq!(
            kept(source),
            ["digits", "table", "started", "count", "first"]
        );
        assert_eq!(
            kept("let a = [1]\nlet b = a\nprint(toString(b))\n"),
            ["a", "b"]
        );
        assert_eq!(
            kept("let a = [1]\nlet b = [2]\nfn f() = a\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            kept("let a = [1]\nprint(\"no table\")\n"),
            Vec::<String>::new()
        );
    }
}
