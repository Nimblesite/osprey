//! [CI-CODE-RULES] Which answers a value of JavaScript is, and which it is only made from.

use crate::script::{field, is_function, kind, property, Script};
use crate::shape::{Shape, Shapes};
use crate::tree::{list, names, text};
use crate::tree_flow::all_names;
use serde_json::Value;

/// What the expression `node` is.
pub(super) fn of(shapes: &Shapes, node: &Value) -> Shape {
    let inner = |key: &str| of(shapes, field(node, key));
    match kind(node) {
        "Identifier" => shapes.name(text(node, "name")),
        "ParenthesizedExpression"
        | "ChainExpression"
        | "TSNonNullExpression"
        | "TSAsExpression"
        | "TSSatisfiesExpression" => inner("expression"),
        "AwaitExpression" => inner("argument"),
        "UnaryExpression" if matches!(text(node, "operator"), "!" | "-" | "+") => inner("argument"),
        "MemberExpression" if property(field(node, "property")) != "length" => inner("object"),
        "BinaryExpression" | "LogicalExpression" => {
            binary(text(node, "operator"), [inner("left"), inner("right")])
        }
        "ArrayExpression" => all(shapes, list(node, "elements")),
        "ObjectExpression" => {
            let values = list(node, "properties").iter();
            all(shapes, values.map(|one| one.get("value").unwrap_or(one)))
        }
        "CallExpression" => call(shapes, node),
        _ if is_function(node) && kind(field(node, "body")) != "BlockStatement" => inner("body"),
        _ => shapes.mixed(&names(&Script, node)),
    }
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
        "==" | "===" | "!=" | "!==" | "<" | "<=" | ">" | ">=" | "&&" => Shape::all(sides),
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
            match property(field(callee, "property")).as_str() {
                "abs" => args.first().map_or(object, |own| of(shapes, own)).size(),
                "toString" | "valueOf" => object,
                "map" => {
                    let params =
                        all_names(&Script, args.iter().flat_map(|own| list(own, "params")));
                    shapes.each(object, params, |inner| all(inner, args))
                }
                name => shapes.call(name, [object, all(shapes, args)]),
            }
        }
        _ => shapes.mixed(&names(&Script, node)),
    }
}
