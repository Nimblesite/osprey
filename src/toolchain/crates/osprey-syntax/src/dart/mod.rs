//! Dart 3 syntax tree → canonical Osprey AST, with no Dart VM.
use crate::{Flavor, Parsed};
use osprey_ast::Program;

mod ast;
mod lexer;
mod lower;
mod lower_expr;
mod nullable;
mod parser;
mod parser_expr;
mod token;

pub(crate) fn parse(source: &str) -> Parsed {
    if let Some(position) = exceeds_nesting(source) {
        return Parsed {
            program: Program::default(),
            errors: vec![crate::nesting_error(position)],
            flavor: Flavor::Dart,
        };
    }
    let lexed = lexer::lex(source);
    let mut errors = lexed.errors;
    let parsed = parser::parse_tokens(lexed.tokens);
    errors.extend(parsed.errors);
    if !errors.is_empty() {
        return Parsed {
            program: Program::default(),
            errors,
            flavor: Flavor::Dart,
        };
    }
    let lowered = lower::lower(&parsed.file, &lexed.comments);
    errors.extend(lowered.errors);
    Parsed {
        program: lowered.program,
        errors,
        flavor: Flavor::Dart,
    }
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
