//! Dart 3 syntax tree → canonical Osprey AST, with no Dart VM.
use crate::{Flavor, Parsed};
use osprey_ast::Program;

mod ast;
mod barrels;
mod generic_hierarchy;
mod hierarchy;
mod hierarchy_lower;
mod lexer;
pub(crate) mod library;
mod loops;
mod lower;
mod lower_context;
mod lower_enum;
mod lower_expr;
mod lower_factory;
mod lower_forms;
mod lower_init;
mod lower_runtime_type;
mod nullable;
mod operators;
mod parser;
mod parser_decl;
mod parser_expr;
mod parser_member;
mod parser_ops;
mod parser_stmt;
mod receiver_witness;
mod state;
mod token;

pub(crate) fn parse(source: &str) -> Parsed {
    parse_project(&[(source, None)])
        .into_iter()
        .next()
        .unwrap_or(Parsed {
            program: Program::default(),
            errors: Vec::new(),
            flavor: Flavor::Dart,
        })
}

pub(crate) fn parse_project(sources: &[(&str, Option<library::DartLibrary<'_>>)]) -> Vec<Parsed> {
    let mut parsed_files = Vec::with_capacity(sources.len());
    let mut pre_errors: Vec<Vec<crate::SyntaxError>> = Vec::with_capacity(sources.len());
    for (source, _) in sources {
        if let Some(position) = exceeds_nesting(source) {
            parsed_files.push(None);
            pre_errors.push(vec![crate::nesting_error(position)]);
            continue;
        }
        let lexed = lexer::lex(source);
        let mut errors = lexed.errors;
        let parsed = parser::parse_tokens(lexed.tokens);
        errors.extend(parsed.errors);
        if errors.is_empty() {
            parsed_files.push(Some((parsed.file, lexed.comments)));
            pre_errors.push(Vec::new());
        } else {
            parsed_files.push(None);
            pre_errors.push(errors);
        }
    }
    let valid_files: Vec<(&ast::DartFile, &[token::Comment])> = parsed_files
        .iter()
        .filter_map(|entry| entry.as_ref().map(|(f, c)| (f, c.as_slice())))
        .collect();
    let libraries: Vec<_> = parsed_files
        .iter()
        .zip(sources)
        .filter_map(|(file, (_, library))| file.as_ref().map(|_| *library))
        .collect();
    let index = hierarchy::ProjectIndex::build(&valid_files, &libraries);
    let mut lowered: Vec<_> = parsed_files
        .into_iter()
        .zip(pre_errors)
        .zip(sources)
        .map(|((entry, mut errors), (_, library))| match entry {
            Some((file, comments)) => {
                let lowered = lower::lower_with_index(&file, &comments, Some(&index), *library);
                errors.extend(lowered.errors);
                Parsed {
                    program: lowered.program,
                    errors,
                    flavor: Flavor::Dart,
                }
            }
            None => Parsed {
                program: Program::default(),
                errors,
                flavor: Flavor::Dart,
            },
        })
        .collect();
    nullable::install_library_error_handlers(&mut lowered, sources);
    lowered
}

fn exceeds_nesting(source: &str) -> Option<osprey_ast::Position> {
    let mut depth: usize = 0;
    let mut line: u32 = 1;
    let mut col: u32 = 0;
    for byte in source.bytes() {
        match byte {
            b'\n' => {
                line = line.saturating_add(1);
                col = 0;
                continue;
            }
            b'(' | b'{' | b'[' => {
                depth += 1;
                if depth > crate::MAX_SYNTAX_DEPTH {
                    return Some(osprey_ast::Position { line, column: col });
                }
            }
            b')' | b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        col = col.saturating_add(1);
    }
    None
}
