//! The backend reads the type of a literal by its place, so a place that two
//! values share must not hand one of them the other's type.

use crate::check::infer_program;
use crate::Type;
use osprey_ast::{Expr, Position, Program, Stmt};
use osprey_syntax::parse_program;

const PLACE: Position = Position { line: 1, column: 0 };

/// Every binding's list and function moved to [`PLACE`], as a frontend that
/// loses positions would leave them.
fn at_one_place(source: &str) -> Program {
    let mut program = parse_program(source).program;
    for statement in &mut program.statements {
        if let Stmt::Let {
            value: Expr::List(_, position) | Expr::Lambda { position, .. },
            ..
        } = statement
        {
            *position = Some(PLACE);
        }
    }
    program
}

/// The item type of the list at [`PLACE`], once `source`'s lists all stand there.
fn items(source: &str) -> Option<Type> {
    let types = infer_program(&at_one_place(source));
    types.list_elem_type(None, Some(PLACE)).cloned()
}

fn function(source: &str) -> Option<Type> {
    let types = infer_program(&at_one_place(source));
    types.lambdas.get(None, Some(PLACE)).cloned()
}

#[test]
fn a_place_with_lists_of_one_type_keeps_it() {
    for (source, item) in [
        ("let a = [1, 2]", Type::int()),
        ("let a = [1, 2]\nlet b = [3]", Type::int()),
        ("let a = [\"x\"]\nlet b = [\"y\", \"z\"]", Type::string()),
        ("let a = [[1]]\nlet b = [[2]]", Type::list(Type::int())),
    ] {
        assert_eq!(items(source), Some(item), "{source}");
    }
}

#[test]
fn a_place_with_lists_of_different_types_has_none() {
    for source in [
        "let a = [1, 2]\nlet b = [\"x\"]",
        "let a = [\"x\"]\nlet b = [1, 2]",
        "let a = [1]\nlet b = [1.5]",
        "let a = [true]\nlet b = [1]\nlet c = [true]",
        "let a = [[1]]\nlet b = [[\"x\"]]",
        "type P = { n: int }\ntype Q = { s: string }\nlet a = [P { n: 1 }]\nlet b = [Q { s: \"x\" }]",
        "type P = { n: int }\nlet a = [1]\nlet b = [P { n: 1 }]",
    ] {
        assert_eq!(items(source), None, "{source}");
    }
}

#[test]
fn a_place_with_functions_of_different_types_has_an_open_one() {
    let adds = "let a = fn(x: int) -> int => wrapAdd(x, 1)";
    let joins = "let b = fn(x: string) -> string => x + \"!\"";
    assert!(matches!(function(adds), Some(Type::Fun { .. })));
    assert!(matches!(function(joins), Some(Type::Fun { .. })));
    for source in [format!("{adds}\n{joins}"), format!("{joins}\n{adds}")] {
        assert!(matches!(function(&source), Some(Type::Var(_))), "{source}");
    }
}
