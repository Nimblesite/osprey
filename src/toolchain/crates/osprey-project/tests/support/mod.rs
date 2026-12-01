#![expect(
    dead_code,
    reason = "this support module is compiled independently by focused integration-test crates"
)]

use osprey_ast::{
    EffectOperation, Expr, HandlerArm, ModuleItem, ModuleKind, Program, Stmt, SymbolPath,
    Visibility,
};
use osprey_project::{assemble, ProjectConfig, SourceFile};
use osprey_syntax::{parse_program_with_flavor, Flavor};
use std::path::PathBuf;

pub(crate) fn config(entry: &str) -> ProjectConfig {
    ProjectConfig {
        directory: PathBuf::from("."),
        name: "app".to_string(),
        source_roots: vec![PathBuf::from("src")],
        python_sources: Vec::new(),
        typescript_sources: Vec::new(),
        dart_sources: Vec::new(),
        default_namespace: Some("app".to_string()),
        entry: Some(PathBuf::from(entry)),
        flavor: None,
        allow_wildcard_imports: false,
        types: None,
        dependencies: Vec::new(),
        discipline: None,
        lints: osprey_types::LintLevels::default(),
    }
}

/// The entry file name a single-source project of `flavor` is written as.
pub(crate) fn main_name(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Ml => "main.ospml",
        Flavor::Default => "main.osp",
        Flavor::Python => "main.py",
        Flavor::TypeScript => "main.ts",
        Flavor::Dart => "main.dart",
    }
}

pub(crate) fn parsed(path: &str, flavor: Flavor, text: &str) -> SourceFile {
    let parsed = parse_program_with_flavor(text, flavor);
    assert!(
        parsed.errors.is_empty(),
        "parse errors: {:?}",
        parsed.errors
    );
    SourceFile {
        path: PathBuf::from(path),
        flavor,
        source: text.to_string(),
        program: parsed.program,
        discipline: None,
    }
}

/// Assemble `sources` under `settings` and demand a program that type checks
/// cleanly: project assembly and type checking both succeed.
pub(crate) fn assembles_cleanly(settings: &ProjectConfig, sources: &[SourceFile]) {
    let project = assemble(settings, sources);
    assert!(project.is_ok(), "{project:?}");
    if let Ok(project) = project {
        let errors = osprey_types::check_program(&project.program);
        assert!(errors.is_empty(), "{errors:?}");
    }
}

/// Assembly of `sources` with entry `main.ospml` fails with at least one
/// error whose message contains `needle`.
pub(crate) fn assembly_rejects(sources: &[SourceFile], context: &str, needle: &str) {
    let assembled = assemble(&config("main.ospml"), sources);
    assert!(assembled.is_err(), "{context}: {assembled:?}");
    if let Err(errors) = assembled {
        assert!(
            errors.iter().any(|error| error.message.contains(needle)),
            "{errors:?}"
        );
    }
}

pub(crate) fn ast(path: &str, statements: Vec<Stmt>) -> SourceFile {
    SourceFile {
        path: PathBuf::from(path),
        flavor: Flavor::Default,
        source: "\n".repeat(statements.len().max(1)),
        program: Program {
            statements,
            doc: None,
        },
        discipline: None,
    }
}

pub(crate) fn error_messages(config: &ProjectConfig, sources: &[SourceFile]) -> Vec<String> {
    match assemble(config, sources) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|error| error.message).collect(),
    }
}

pub(crate) fn contains(messages: &[String], expected: &str) -> bool {
    messages.iter().any(|message| message.contains(expected))
}

/// Assemble the `(path, flavor, text)` sources with `entry` selected and prove
/// the diagnostics mention every one of `needles`.
pub(crate) fn rejects_sources(entry: &str, sources: &[(&str, Flavor, &str)], needles: &[&str]) {
    let files: Vec<SourceFile> = sources
        .iter()
        .map(|(path, flavor, text)| parsed(path, *flavor, text))
        .collect();
    let messages = error_messages(&config(entry), &files);
    for needle in needles {
        assert!(contains(&messages, needle), "{needle}: {messages:?}");
    }
}

/// Assemble `statements` as the single module `file` and prove the diagnostics
/// mention every one of `needles`.
pub(crate) fn rejects(file: &str, statements: Vec<Stmt>, needles: &[&str]) {
    let messages = error_messages(&config(file), &[ast(file, statements)]);
    for needle in needles {
        assert!(
            contains(&messages, needle),
            "missing {needle:?} in {messages:?}"
        );
    }
}

pub(crate) fn state_module(
    name: &str,
    initializer: Expr,
    extra_items: Vec<ModuleItem>,
    installer_body: Expr,
) -> Stmt {
    let mut body = vec![
        item(
            Visibility::Private,
            Stmt::Let {
                name: "count".to_string(),
                mutable: true,
                ty: None,
                value: initializer,
                doc: None,
                position: None,
            },
        ),
        item(
            Visibility::Exported,
            Stmt::Effect {
                stage: osprey_ast::Stage::Dynamic,
                name: "CounterFx".to_string(),
                type_params: Vec::new(),
                operations: vec![EffectOperation {
                    mode: osprey_ast::OperationMode::Value,
                    name: "next".to_string(),
                    declared_multiplicity: None,
                    replayable: false,
                    ty: "fn() -> int".to_string(),
                    parameters: Vec::new(),
                    return_type: "int".to_string(),
                    doc: None,
                    position: None,
                }],
                doc: None,
                position: None,
            },
        ),
    ];
    body.extend(extra_items);
    body.push(item(Visibility::Exported, function("run", installer_body)));
    Stmt::Module {
        path: SymbolPath::single(name),
        kind: ModuleKind::State,
        signature: None,
        body,
        doc: None,
        position: None,
        inner_doc: None,
    }
}

pub(crate) fn handler(effect: &str, arm_body: Expr) -> Expr {
    Expr::Handler {
        return_clause: None,
        finally: None,
        stage: osprey_ast::Stage::Dynamic,
        effect: effect.to_string(),
        arms: vec![HandlerArm {
            operation: "next".to_string(),
            params: Vec::new(),
            body: arm_body,
            position: None,
        }],
        body: Box::new(Expr::Bool(true)),
        position: None,
    }
}

pub(crate) fn function(name: &str, body: Expr) -> Stmt {
    Stmt::Function {
        name: name.to_string(),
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

pub(crate) fn item(visibility: Visibility, statement: Stmt) -> ModuleItem {
    ModuleItem {
        visibility,
        opaque: false,
        declaration: Box::new(statement),
    }
}

pub(crate) fn import(
    namespace: &str,
    path: &[&str],
    alias: Option<&str>,
    selection: osprey_ast::ImportSelection,
) -> Stmt {
    Stmt::Import(osprey_ast::ImportDecl {
        target: osprey_ast::ImportTarget {
            namespace: osprey_ast::NamespaceName::Identifier(namespace.to_string()),
            path: SymbolPath::new(path.iter().copied()),
        },
        alias: alias.map(str::to_string),
        selection,
        position: None,
    })
}

pub(crate) fn path(parts: &[&str]) -> Expr {
    Expr::Path(SymbolPath::new(parts.iter().copied()))
}
