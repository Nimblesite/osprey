//! Clojure's own syntax tree: what its reader hands its compiler.
//! Implements [FLAVOR-CLOJURE-CST].
use osprey_ast::Position;

/// One form with the place it was read at. Two are equal when they are written alike, wherever they stand.
#[derive(Debug, Clone)]
pub(super) struct Form {
    pub(super) shape: Shape,
    pub(super) pos: Position,
}

impl PartialEq for Form {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape
    }
}

/// What a form is.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Shape {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Char(String),
    Regex(String),
    Keyword(String),
    Symbol(String),
    List(Vec<Form>),
    Vector(Vec<Form>),
    /// Keys and values in turn.
    Map(Vec<Form>),
    Set(Vec<Form>),
    /// A form the reader refused, whose error is already reported.
    Refused,
}

impl Form {
    pub(super) fn new(shape: Shape, pos: Position) -> Self {
        Self { shape, pos }
    }

    pub(super) fn symbol(name: &str, pos: Position) -> Self {
        Self::new(Shape::Symbol(name.to_owned()), pos)
    }

    pub(super) fn list(items: Vec<Self>, pos: Position) -> Self {
        Self::new(Shape::List(items), pos)
    }

    pub(super) fn vector(items: Vec<Self>, pos: Position) -> Self {
        Self::new(Shape::Vector(items), pos)
    }

    /// `(name args…)`, a call of a core function or macro.
    pub(super) fn call(name: &str, mut args: Vec<Self>, pos: Position) -> Self {
        args.insert(0, Self::symbol(name, pos));
        Self::list(args, pos)
    }

    pub(super) fn as_symbol(&self) -> Option<&str> {
        match &self.shape {
            Shape::Symbol(name) => Some(name),
            _ => None,
        }
    }

    pub(super) fn as_vector(&self) -> Option<&[Self]> {
        match &self.shape {
            Shape::Vector(items) => Some(items),
            _ => None,
        }
    }

    /// Every symbol the form writes, at any depth.
    pub(super) fn symbols<'a>(&'a self, found: &mut Vec<&'a str>) {
        match &self.shape {
            Shape::Symbol(name) => found.push(name),
            Shape::List(items) | Shape::Vector(items) | Shape::Map(items) | Shape::Set(items) => {
                for item in items {
                    item.symbols(found);
                }
            }
            _ => {}
        }
    }
}
