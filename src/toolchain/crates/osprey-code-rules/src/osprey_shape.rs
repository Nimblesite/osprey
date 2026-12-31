//! [CI-CODE-RULES] Which answers a value of Osprey is, and which it is only made from.

use crate::osprey::{field, path, Osprey};
use crate::shape::{Shape, Shapes};
use crate::tree::{list, names, text};
use serde_json::Value;

/// What the expression `node` is.
pub(super) fn of(shapes: &Shapes, node: &Value) -> Shape {
    let inner = |key: &str| of(shapes, field(node, key));
    match text(node, "kind") {
        "Identifier" | "Path" => shapes.name(&path(node).pop().unwrap_or_default()),
        "FieldAccess" | "Index" => inner("target"),
        "Unary" => inner("operand"),
        "Await" => inner("_0"),
        "Lambda" => inner("body"),
        "Block" if list(node, "statements").is_empty() => inner("value"),
        "List" => all(shapes, list(node, "_0")),
        "Object" => fields(shapes, list(node, "_0")),
        "TypeConstructor" if WRAPS.contains(&text(node, "name")) => {
            fields(shapes, list(node, "fields"))
        }
        "Binary" => binary(text(node, "op"), [inner("left"), inner("right")]),
        "Call" => called(shapes, field(node, "function"), None, node),
        "MethodCall" => called(shapes, node, Some(field(node, "target")), node),
        _ => shapes.mixed(&names(&Osprey, node)),
    }
}

/// What holds a value and nothing else.
const WRAPS: [&str; 6] = ["Success", "Error", "Some", "Just", "Ok", "Err"];

pub(super) fn all<'v>(shapes: &Shapes, nodes: impl IntoIterator<Item = &'v Value>) -> Shape {
    Shape::all(nodes.into_iter().map(|node| of(shapes, node)))
}

fn fields(shapes: &Shapes, fields: &[Value]) -> Shape {
    all(shapes, fields.iter().map(|one| field(one, "value")))
}

fn binary(operator: &str, sides: [Shape; 2]) -> Shape {
    match operator {
        "-" => {
            let [a, b] = sides;
            Shape::gap(a, b)
        }
        "==" | "!=" | "<" | "<=" | ">" | ">=" => Shape::compared(sides.into()),
        "&&" | "and" => Shape::all(sides),
        _ => Shape::all(sides).mixed(),
    }
}

/// What `callee` answers to the arguments of `node`. The object of a method is the first of them.
fn called(shapes: &Shapes, callee: &Value, object: Option<&Value>, node: &Value) -> Shape {
    let name = object.map_or_else(
        || path(callee).pop().unwrap_or_default(),
        |_| text(callee, "method").to_owned(),
    );
    let args: Vec<&Value> = object.into_iter().chain(list(node, "arguments")).collect();
    match (name.as_str(), args.as_slice()) {
        ("abs", [own]) => of(shapes, own).size(),
        ("toString", [own]) => of(shapes, own),
        ("map" | "mapList", [items, functions @ ..]) => each(shapes, items, functions),
        (name, _) => {
            let named = fields(shapes, list(node, "named_arguments"));
            shapes.call(name, [all(shapes, args), named])
        }
    }
}

/// `map(items, fn(x) => …)`
fn each(shapes: &Shapes, items: &Value, functions: &[&Value]) -> Shape {
    let params = functions.iter().flat_map(|own| list(own, "parameters"));
    let params = params.map(|one| text(one, "name").to_owned()).collect();
    let answer = |inner: &Shapes| all(inner, functions.iter().copied());
    shapes.each(of(shapes, items), params, answer)
}
