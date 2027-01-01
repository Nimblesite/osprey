use super::*;

std::thread_local! {
    pub(super) static SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn call(callee: &str, arguments: &[&str]) -> Expr {
    let named = |name: &&str| Expr::Identifier((*name).to_owned());
    Expr::Call {
        function: Box::new(named(&callee)),
        arguments: arguments.iter().map(named).collect(),
        named_arguments: Vec::new(),
    }
}

/// `count` functions, each calling the next; the last calls a callback nothing
/// settles, so every one of them is opaque and only its callee can say so.
fn chain(count: usize) -> BTreeMap<String, Expr> {
    let body = |n| call(&format!("f{:04}", n + 1), &[]);
    (0..count).map(|n| (format!("f{n:04}"), body(n))).collect()
}

/// A chain of calls is settled in a scan or two per body, not one per body and
/// link of the chain (#1030).
#[test]
fn an_opaque_callee_rescans_only_the_bodies_that_mention_it() {
    let bodies = chain(200);
    let mut callables = Callables::default();
    let _ = callables.opaque.insert("f0200".to_owned());
    SCANNED.with(|scanned| scanned.set(0));
    callables.settle(&bodies);
    assert!(bodies.keys().all(|name| callables.opaque.contains(name)));
    let scans = SCANNED.with(std::cell::Cell::get);
    assert!(
        scans <= 2 * bodies.len(),
        "{scans} scans of {} bodies",
        bodies.len()
    );
}

/// A helper is settled by a call that hands it a known function, until the
/// helper itself turns out to reach an unknown: then its callers do as well.
#[test]
fn a_helper_found_opaque_makes_its_resolving_callers_opaque() {
    let settled = |helper: Expr| {
        let caller = call("helper", &["known"]);
        let bodies = BTreeMap::from([("caller".to_owned(), caller), ("helper".to_owned(), helper)]);
        let mut callables = Callables {
            known: BTreeSet::from(["known".to_owned()]),
            parametric: BTreeMap::from([("helper".to_owned(), BTreeSet::from([0]))]),
            opaque: BTreeSet::from(["foreign".to_owned()]),
        };
        callables.settle(&bodies);
        callables.unknown().cloned().collect::<Vec<_>>()
    };
    assert_eq!(settled(call("callback", &[])), ["foreign", "helper"]);
    assert_eq!(
        settled(call("foreign", &[])),
        ["caller", "foreign", "helper"]
    );
}
