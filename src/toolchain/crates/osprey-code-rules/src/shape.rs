//! [CI-CODE-RULES] How a question stands to the answers that it is about: it asks about one itself, or about something
//! made from it, which may be right where the answer is wrong.

use crate::flow::Names;
use std::collections::HashMap;

/// The functions whose answers a value is, and the ones whose answers it is only made from.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Shape {
    /// The value is what these answer, or a part of it.
    pub own: Names,
    /// The value is worked out from what these answer.
    pub made: Names,
    /// The value is the difference between answers of these. How far apart they are is asked about them.
    gap: Names,
    /// The names on the two sides of each comparison in it.
    pub against: Vec<[Names; 2]>,
}

impl Shape {
    /// A value that is made from what `names` answer.
    pub(crate) fn made(names: Names) -> Self {
        Self {
            made: names,
            ..Self::default()
        }
    }

    /// Several values side by side: a pair, a list, or the two sides of a comparison.
    pub(crate) fn all(shapes: impl IntoIterator<Item = Self>) -> Self {
        shapes.into_iter().fold(Self::default(), |mut all, one| {
            all.own.extend(one.own);
            all.made.extend(one.made);
            all.made.extend(one.gap);
            all.against.extend(one.against);
            all
        })
    }

    /// `a - b`.
    pub(crate) fn gap(a: Self, b: Self) -> Self {
        let whole = Self::compared(vec![a, b]);
        Self {
            own: Names::new(),
            gap: whole.own,
            ..whole
        }
    }

    /// Values that are compared with each other.
    pub(crate) fn compared(sides: Vec<Self>) -> Self {
        let names: Vec<Names> = sides.iter().map(|side| side.clone().names()).collect();
        let pairs = names.iter().enumerate().flat_map(|(at, one)| {
            let others = names.iter().skip(at.saturating_add(1));
            others.map(|other| [one.clone(), other.clone()])
        });
        let pairs: Vec<[Names; 2]> = pairs.collect();
        let mut whole = Self::all(sides);
        whole.against.extend(pairs);
        whole
    }

    /// `abs(self)`, which is small only where the two answers are near each other.
    pub(crate) fn size(self) -> Self {
        if self.gap.is_empty() {
            return self.mixed();
        }
        Self {
            own: self.gap,
            gap: Names::new(),
            ..self
        }
    }

    /// What is worked out from the value.
    pub(crate) fn mixed(self) -> Self {
        Self::made(self.names())
    }

    /// Every name in it.
    pub(crate) fn names(self) -> Names {
        [self.own, self.made, self.gap]
            .into_iter()
            .flatten()
            .collect()
    }

    fn map_names(&self, f: impl Fn(&Names) -> Names) -> Self {
        Self {
            own: f(&self.own),
            made: f(&self.made),
            gap: f(&self.gap),
            against: self
                .against
                .iter()
                .map(|pair| pair.each_ref().map(&f))
                .collect(),
        }
    }

    /// Only what it says about the names for which `is` is true.
    pub(crate) fn only(&self, is: &dyn Fn(&String) -> bool) -> Self {
        self.map_names(|names| names.iter().filter(|name| is(name)).cloned().collect())
    }

    /// The same, each name as `real` gives it.
    pub(crate) fn renamed(&self, real: &dyn Fn(&String) -> String) -> Self {
        self.map_names(|names| names.iter().map(real).collect())
    }

    /// The shape of a binary expression from its operator and operand shapes.
    pub(crate) fn binary(operator: &str, sides: [Self; 2]) -> Self {
        match operator {
            "-" => {
                let [a, b] = sides;
                Self::gap(a, b)
            }
            "==" | "===" | "!=" | "!==" | "<" | "<=" | ">" | ">=" => Self::compared(sides.into()),
            "&&" | "and" => Self::all(sides),
            _ => Self::all(sides).mixed(),
        }
    }
}

/// What the names of a function stand for.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shapes(HashMap<String, Shape>);

impl Shapes {
    /// The value called `name`.
    pub(crate) fn name(&self, name: &str) -> Shape {
        let known = self.0.get(name).cloned();
        known.unwrap_or_else(|| Shape {
            own: Names::from([name.to_owned()]),
            ..Shape::default()
        })
    }

    /// What `name` answers when it is given `args`.
    pub(crate) fn call(&self, name: &str, args: impl IntoIterator<Item = Shape>) -> Shape {
        let mut whole = self.name(name);
        whole.made.extend(Shape::all(args).names());
        whole
    }

    /// The answers of a function to each part of `object`, where `answer` says what it answers once its parameters
    /// `params` are bound.
    pub(crate) fn each(
        &self,
        object: Shape,
        params: Names,
        answer: impl FnOnce(&Self) -> Shape,
    ) -> Shape {
        let mut inner = self.clone();
        inner.bind(params, &object);
        Shape::all([answer(&inner), object.mixed()])
    }

    /// Something that is worked out from `names`.
    pub(crate) fn mixed(&self, names: &Names) -> Shape {
        Shape::all(names.iter().map(|name| self.name(name))).mixed()
    }

    /// Each of `names` is `shape`, or a part of it.
    pub(crate) fn bind(&mut self, names: Names, shape: &Shape) {
        self.0
            .extend(names.into_iter().map(|name| (name, shape.clone())));
    }

    /// Each of `names` may be something else than it was, made from `shape`.
    pub(crate) fn change(&mut self, names: Names, shape: &Shape) {
        for name in names {
            let old = self.0.remove(&name).unwrap_or_default();
            let new = Shape::all([old.mixed(), shape.clone()]);
            drop(self.0.insert(name, new));
        }
    }
}

/// What a question is about: the functions of the tests that ask it, or none for one of the language's own, and what
/// each of its places holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shows {
    pub through: Option<String>,
    pub places: Vec<Shape>,
    /// It is asked whatever happens, in no function that is handed on.
    pub direct: bool,
}

impl Shows {
    /// What `name` is given, which asks where it is a function of the tests that can fail.
    pub(crate) fn through(name: &str, places: impl IntoIterator<Item = Shape>) -> Self {
        Self {
            through: Some(name.to_owned()),
            places: places.into_iter().collect(),
            direct: true,
        }
    }

    /// A question that the language asks about `shapes`.
    pub(crate) fn of(shapes: impl IntoIterator<Item = Shape>) -> Self {
        Self {
            through: None,
            places: vec![Shape::compared(shapes.into_iter().collect())],
            direct: true,
        }
    }
}
