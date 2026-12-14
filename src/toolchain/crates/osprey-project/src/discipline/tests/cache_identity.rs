//! What a cached answer is an answer to ([VERIFY-STABILITY-CACHE]): the
//! exact request line and the exact checker and compiler, never a digest of
//! them alone, so nothing a checker reads can change without a new run.

use super::{
    apply_with, seam, source, source_at, MARKED, NAT_HM, THM_ERASED, THM_MARKED, THM_SIGNATURE,
};

/// The number of checker runs after checking `first` and then `second`.
fn runs(name: &str, first: &str, second: &str) -> usize {
    let (config, runner, registry) = seam(name, super::SIGNATURE, super::ERASED);
    for text in [first, second] {
        let _erased = apply_with(&config, vec![source(text)], &runner, &registry);
    }
    drop(std::fs::remove_dir_all(&config.directory));
    runner.calls.get()
}

#[test]
fn any_change_a_checker_could_read_is_a_new_run_and_no_change_is_none() {
    let contract = MARKED.replace("module Nat\n", "module Nat\n    // @bound p in 0..100\n");
    let cases = [
        (
            "identity-same",
            contract.clone(),
            1,
            "an unchanged module is a hit",
        ),
        (
            "identity-comment",
            contract.replace("0..100", "0..99"),
            2,
            "a contract lives in a comment: editing one is a miss",
        ),
        (
            "identity-remark",
            contract.replace("// @bound p in 0..100", "// @bound p in 0..100 "),
            2,
            "one trailing space in a comment is a different request",
        ),
        (
            "identity-code",
            contract.replace("zero = 0", "zero = 1"),
            2,
            "a changed body is a miss",
        ),
    ];
    for (name, second, calls, why) in cases {
        assert_eq!(runs(name, &contract, &second), calls, "{why}");
    }
}

#[test]
fn a_changed_import_signature_is_a_new_run() {
    let (config, runner, registry) = seam("identity-import", THM_SIGNATURE, THM_ERASED);
    let with = |nat: &str| {
        vec![
            source_at("src/Nat.ospml", nat),
            source_at("src/Thm.ospml", THM_MARKED),
        ]
    };
    let _first = apply_with(&config, with(NAT_HM), &runner, &registry);
    let _same = apply_with(&config, with(NAT_HM), &runner, &registry);
    assert_eq!(runner.calls.get(), 1, "an unchanged import is a hit");
    let widened = NAT_HM.replace("export same x = x", "export same x = 1");
    let _changed = apply_with(&config, with(&widened), &runner, &registry);
    assert_eq!(runner.calls.get(), 2, "the import now exports another type");
    drop(std::fs::remove_dir_all(&config.directory));
}

/// Two requests can share a 64-bit file name. The entry records the request
/// it answers, so an entry that answers another request is a miss.
#[test]
fn an_entry_that_answers_another_request_is_a_miss() {
    for (name, tamper, why) in [
        (
            "identity-collide",
            Some("0 other\n{}"),
            "another request's entry",
        ),
        ("identity-bare", None, "an entry with no recorded request"),
    ] {
        let (config, runner, registry) = seam(name, super::SIGNATURE, super::ERASED);
        let run = || apply_with(&config, vec![source(MARKED)], &runner, &registry);
        let _first = run();
        let _hit = run();
        assert_eq!(runner.calls.get(), 1, "{why}: the honest entry is a hit");
        let cache = crate::paths::discipline_cache(&config.directory);
        let recorded: Vec<_> = std::fs::read_dir(&cache)
            .expect("cache")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "request"))
            .collect();
        assert_eq!(recorded.len(), 1, "{why}: one entry records its request");
        for path in &recorded {
            match tamper {
                Some(text) => std::fs::write(path, text).expect("tamper"),
                None => std::fs::remove_file(path).expect("remove"),
            }
        }
        let _miss = run();
        assert_eq!(runner.calls.get(), 2, "{why} is never an answer");
        let _again = run();
        assert_eq!(runner.calls.get(), 2, "{why}: the rerun repaired the entry");
        drop(std::fs::remove_dir_all(&config.directory));
    }
}
