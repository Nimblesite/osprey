//! [CI-CODE-RULES] The functions that tests ask through, and how much each of them asks. An assertion moved into one of
//! them still counts, and one taken out of it is missed in every test that calls it.

use crate::flow::{self, Asked, Askers, Count};
use crate::{Body, Source};
use std::collections::BTreeMap;

/// How many calls deep a function that asks is followed.
const DEPTH: usize = 4;

/// Functions by their names, each with its file and what it asks.
type Counts<'f> = BTreeMap<&'f str, Vec<(&'f str, Count)>>;

/// The functions that the tests of a package may ask through.
pub(crate) struct Helpers<'f> {
    /// The ones that can fail.
    pub askers: Askers,
    counts: Counts<'f>,
}

impl<'f> Helpers<'f> {
    pub(crate) fn of(files: &[(&'f str, &'f Source)]) -> Self {
        let bodies: Vec<(&str, &Body)> = files
            .iter()
            .flat_map(|(file, source)| source.helpers.iter().map(move |body| (*file, body)))
            .collect();
        let askers = flow::askers(&bodies.iter().map(|(_, body)| *body));
        let counts = Counts::new();
        let start = Self { askers, counts };
        (0..DEPTH).fold(start, |known, _| known.deeper(&bodies))
    }

    fn deeper(self, bodies: &[(&'f str, &'f Body)]) -> Self {
        let mut counts = Counts::new();
        for (file, body) in bodies {
            if self.askers.contains(&body.name) {
                let [_, (all, exact)] = Asked::by(&body.steps, file, &self).asks();
                let own = counts.entry(body.name.as_str()).or_default();
                own.push((*file, (all.max(1), exact)));
            }
        }
        Self { counts, ..self }
    }

    /// How much the function asks that `file` calls: the one of the module it is called through, or of `file` itself, or
    /// the only one of the package. Where nobody can say which it is, as of a method, the call counts as one question.
    pub(crate) fn count(&self, file: &str, called: &str) -> Count {
        let known = self.counts.get(flow::declared(called));
        let known = known.map_or(&[][..], Vec::as_slice);
        let module = called.rsplit_once("::").map(|(module, _)| module);
        let near = |place: &str| module.map_or(place == file, |name| is_module(place, name));
        let own = known.iter().filter(|(place, _)| near(place));
        match (own.map(|(_, count)| *count).max(), known) {
            (Some(own), _) => own,
            (None, []) => (0, 0),
            (None, [(_, only)]) if !called.starts_with('.') => *only,
            (None, _) => (1, 0),
        }
    }
}

/// Whether `file` is the module `name`: `name.rs`, or `mod.rs` in a folder of that name.
fn is_module(file: &str, name: &str) -> bool {
    let path = file.trim_end_matches(".rs").trim_end_matches("/mod");
    path.rsplit('/').next() == Some(name)
}
