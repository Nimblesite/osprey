//! [FLAVOR-DART-ENTRY] [WEB-FLAVORS-IOS] One nested call and lambda per
//! store exhausts Mobile Safari's worker stack during inference. Compose
//! consecutive handlers in shallow functions, preserving outer-to-inner order.
use super::{positional_call, runner_fn, wrap_in_runners, Position, Stmt};

const WIDTH: usize = 12;

pub(super) fn group(home: &mut Vec<Stmt>, mut names: Vec<String>, entry: &str) -> Vec<String> {
    let mut serial = 0_u32;
    while names.len() > WIDTH {
        names = names
            .chunks(WIDTH)
            .map(|chunk| {
                let name = format!("__{entry}$handlers{serial}");
                let mut body = positional_call("work", Vec::new());
                wrap_in_runners(&mut body, chunk.iter(), None);
                let pos = Position {
                    line: 1,
                    column: 221_000 + serial,
                };
                home.push(runner_fn(name.clone(), body, pos));
                serial += 1;
                name
            })
            .collect();
    }
    names
}
