//! [CI-CODE-RULES] Which answers a value of JavaScript is, and which it is only made from.

use crate::script::{field, is_function, kind, property, Script};
use crate::shape::{Shape, Shapes};
use crate::tree::{list, names, text};
use crate::tree_flow::all_names;
use serde_json::Value;

/// What the expression `node` is.
pub(super) fn of(shapes: &Shapes, node: &Value) -> Shape {
    if let Some(same) = same(node) {
        return of(shapes, same);
    }
    match kind(node) {
        "Identifier" => shapes.name(text(node, "name")),
        "BinaryExpression" | "LogicalExpression" => {
            let sides = ["left", "right"].map(|key| of(shapes, field(node, key)));
            binary(text(node, "operator"), sides)
        }
        "ArrayExpression" => all(shapes, list(node, "elements")),
        "ObjectExpression" => {
            let values = list(node, "properties").iter();
            all(shapes, values.map(|one| one.get("value").unwrap_or(one)))
        }
        "CallExpression" => call(shapes, node),
        _ => shapes.mixed(&names(&Script, node)),
    }
}

/// The expression that `node` answers, or answers a part of.
fn same(node: &Value) -> Option<&Value> {
    let key = match kind(node) {
        "ParenthesizedExpression"
        | "ChainExpression"
        | "TSNonNullExpression"
        | "TSAsExpression"
        | "TSSatisfiesExpression" => "expression",
        "AwaitExpression" => "argument",
        "UnaryExpression" if matches!(text(node, "operator"), "!" | "-" | "+") => "argument",
        "MemberExpression" if property(field(node, "property")) != "length" => "object",
        _ if is_function(node) && kind(field(node, "body")) != "BlockStatement" => "body",
        _ => return None,
    };
    Some(field(node, key))
}

pub(super) fn all<'v>(shapes: &Shapes, nodes: impl IntoIterator<Item = &'v Value>) -> Shape {
    Shape::all(nodes.into_iter().map(|node| of(shapes, node)))
}

fn binary(operator: &str, sides: [Shape; 2]) -> Shape {
    match operator {
        "-" => {
            let [a, b] = sides;
            Shape::gap(a, b)
        }
        "==" | "===" | "!=" | "!==" | "<" | "<=" | ">" | ">=" => Shape::compared(sides.into()),
        "&&" => Shape::all(sides),
        _ => Shape::all(sides).mixed(),
    }
}

fn call(shapes: &Shapes, node: &Value) -> Shape {
    let callee = field(node, "callee");
    let args = list(node, "arguments");
    match kind(callee) {
        "Identifier" => shapes.call(text(callee, "name"), [all(shapes, args)]),
        "MemberExpression" => {
            let object = of(shapes, field(callee, "object"));
            method(shapes, &property(field(callee, "property")), object, args)
        }
        _ => shapes.mixed(&names(&Script, node)),
    }
}

/// `object.name(args)`
fn method(shapes: &Shapes, name: &str, object: Shape, args: &[Value]) -> Shape {
    match name {
        "abs" => args.first().map_or(object, |own| of(shapes, own)).size(),
        "toString" | "valueOf" => object,
        "map" => {
            let params = args.iter().flat_map(|own| list(own, "params"));
            shapes.each(object, all_names(&Script, params), |inner| all(inner, args))
        }
        name => shapes.call(name, [object, all(shapes, args)]),
    }
}
