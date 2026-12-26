//! A binding whose written type the checker filed under its position
//! [TYPE-ANY]. Without a position that type is lost.
use super::*;
use osprey_ast::Stmt;

/// `source` with the position of its binding `name` taken away.
fn without_position(source: &str, name: &str) -> osprey_ast::Program {
    let mut program = parsed(source, Flavor::Default);
    let mut bindings = program.statements.iter_mut();
    let found = bindings.find_map(|stmt| match stmt {
        Stmt::Let {
            name: own,
            position,
            ..
        } if own == name => Some(position),
        _ => None,
    });
    *found.expect("the program binds the name") = None;
    program
}

/// Stored as the plain `5`, an `any` is read back as the address of a box.
#[test]
fn an_erased_binding_without_a_position_is_refused() {
    let erased = [
        "let held: any = 5\nprint(toString(held))\n",
        "let held: Map<string, any> = Map()\nprint(toString(mapLength(held)))\n",
        "let held: fn(int) -> any = fn(n) => n\nprint(toString(held(1)))\n",
    ];
    for source in erased {
        lowers(source, &["define i32 @main"]);
        let said = compile_program(&without_position(source, "held"));
        let said = said.expect_err("a lost type is refused").to_string();
        assert!(said.contains("the binding `held`"), "{said}");
        assert!(said.contains("no source position"), "{said}");
    }
}

/// A type that erases nothing is the one the value has anyway.
#[test]
fn a_plain_binding_needs_no_position() {
    let source = "let held: int = 5\nprint(toString(held))\n";
    let program = without_position(source, "held");
    let ir = compile_program(&program).expect("an `int` keeps its type");
    shows(&ir, &["define i32 @main"]);
}
