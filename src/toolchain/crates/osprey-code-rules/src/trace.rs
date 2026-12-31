//! [CI-CODE-RULES] Which names an answer comes from: what a test asks about, and what it only calls.

use crate::flow::Names;

/// Where the values of a function go, in no order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Trace {
    /// Names that get a value, and the names that it is made of.
    sets: Vec<(Names, Names)>,
    /// The names that a question is about.
    aims: Names,
    /// The names that the function's answer is made of.
    answers: Names,
}

impl Trace {
    pub(crate) fn set(&mut self, to: &Names, from: &Names) {
        self.sets.push((to.clone(), from.clone()));
    }

    pub(crate) fn aim(&mut self, names: &Names) {
        self.aims.extend(names.iter().cloned());
    }

    pub(crate) fn answer(&mut self, names: &Names) {
        self.answers.extend(names.iter().cloned());
    }

    /// Everything that the questions are about, and everything that the answer is made of.
    pub(crate) fn ends(self) -> [Names; 2] {
        [&self.aims, &self.answers].map(|names| self.behind(names))
    }

    /// The names, and all that their values are made of.
    fn behind(&self, names: &Names) -> Names {
        let mut known = names.clone();
        loop {
            let more = self.sets.iter().filter(|(to, _)| !to.is_disjoint(&known));
            let more: Names = more
                .flat_map(|(_, from)| from.difference(&known))
                .cloned()
                .collect();
            if more.is_empty() {
                return known;
            }
            known.extend(more);
        }
    }
}
