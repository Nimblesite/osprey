//! Guarded effects ([VERIFY-EFFECTS-ANYWHERE]): a checker tags an effect of
//! the module it erased, and only a module checked by the tagged discipline
//! may install a handler for it. The tag is opaque: the same checker that
//! tags nothing guards nothing.

use super::super::apply_with;
use super::{registry, requests_of, scripted, source_at, temp_project, Scripted};
use crate::{ProjectConfig, ProjectError, SourceFile};

const VAULT: &str = "namespace bank\n\nmodule Vault\n    export effect Ledger\n        withdraw : int => int\n\n    export pay amount = perform Ledger.withdraw amount\n\n    export honest amount =\n        handle Ledger\n            withdraw taken => taken\n        pay amount\n";
const VAULT_SIGNATURE: &str = "signature Vault\n    effect Ledger\n        withdraw : int => int\n    pay : int -> int\n    honest : int -> int\n";
const REFUSAL: &str = "Cannot install a handler for effect 'Vault::Ledger' in an 'hm' module because 'Vault::Ledger' requires discipline 'bounded'. Add '// osprey: types=bounded' to this module or move the handler into a 'bounded' module.";

fn marked() -> String {
    format!("// osprey: types=bounded\n{VAULT}")
}

/// The checker's answer for the vault, tagging what `tags` lists.
fn answer(tags: &serde_json::Value) -> String {
    serde_json::json!({
        "version": 3, "result": "accepted", "signature": VAULT_SIGNATURE,
        "erased": { "flavor": "ml", "source": VAULT },
        "diagnostics": [], "effect_disciplines": tags,
    })
    .to_string()
}

fn app(body: &str) -> SourceFile {
    source_at(
        "src/app.ospml",
        &format!("namespace app\n\nimport bank::Vault\n\n{body}"),
    )
}

/// The seam, then assembly, over the vault and one `hm` application file.
fn built(
    name: &str,
    tags: &serde_json::Value,
    body: &str,
) -> (Result<(), Vec<ProjectError>>, Scripted) {
    let config: ProjectConfig = temp_project(name);
    let runner = scripted(Ok(&answer(tags)));
    let sources = vec![app(body), source_at("src/vault.ospml", &marked())];
    let outcome = apply_with(&config, sources, &runner, &registry(&config.directory))
        .and_then(|checked| crate::assemble(&config, &checked).map(|_assembled| ()));
    drop(std::fs::remove_dir_all(&config.directory));
    (outcome, runner)
}

fn tagged() -> serde_json::Value {
    serde_json::json!({ "Vault::Ledger": "bounded" })
}

const MOCK: &str = "mock amount =\n    handle Vault::Ledger\n        withdraw taken => taken + 1\n    Vault::pay amount\n";
const CALLER: &str = "total amount = Vault::pay amount + Vault::honest amount\n";

#[test]
fn an_hm_module_cannot_handle_an_effect_another_discipline_guards() {
    let (outcome, runner) = built("guard-refused", &tagged(), MOCK);
    let errors = outcome.expect_err("the mock handler is refused");
    assert_eq!(errors.len(), 1, "{errors:?}");
    let error = errors.first().expect("one error");
    assert_eq!(error.message, REFUSAL);
    assert!(
        error
            .path
            .as_ref()
            .is_some_and(|path| path.ends_with("app.ospml")),
        "{error:?}"
    );
    assert_eq!(error.line, Some(6), "the `handle` line: {error:?}");
    assert_eq!(runner.calls.get(), 1, "only the vault runs a checker");
}

#[test]
fn every_handler_of_a_guarded_effect_is_refused_and_each_is_reported() {
    let twice = format!("{MOCK}\nother amount =\n    handle Vault::Ledger\n        withdraw taken => 0\n    Vault::pay amount\n");
    let (outcome, _) = built("guard-twice", &tagged(), &twice);
    let errors = outcome.expect_err("both handlers are refused");
    let lines: Vec<_> = errors.iter().map(|error| error.line).collect();
    assert_eq!(lines, vec![Some(6), Some(11)], "{errors:?}");
    assert!(
        errors.iter().all(|error| error.message == REFUSAL),
        "{errors:?}"
    );
}

#[test]
fn performing_a_guarded_effect_and_handling_it_in_its_own_discipline_are_allowed() {
    // The vault's own `honest` handles `Ledger` inside the tagged discipline;
    // the application only calls in.
    let (outcome, _) = built("guard-caller", &tagged(), CALLER);
    assert_eq!(outcome, Ok(()));
}

#[test]
fn an_untagged_effect_is_handled_anywhere_as_before() {
    let (outcome, _) = built("guard-none", &serde_json::json!({}), MOCK);
    assert_eq!(outcome, Ok(()), "no tag on `Vault::Ledger`, no guard");
}

/// A tag that names no exported effect would guard nothing, and one that
/// names another discipline would speak for it: both are the checker's
/// fault, reported, never a guard that silently fails open.
#[test]
fn a_tag_on_an_unknown_effect_or_for_another_discipline_is_a_checker_error() {
    let unknown = "which its signature does not export";
    for (name, tags, fault) in [
        (
            "guard-bare",
            serde_json::json!({ "Ledger": "bounded" }),
            format!("tagged effect `Ledger`, {unknown}"),
        ),
        (
            "guard-typo",
            serde_json::json!({ "Vault::Ledgers": "bounded" }),
            format!("tagged effect `Vault::Ledgers`, {unknown}"),
        ),
        (
            "guard-case",
            serde_json::json!({ "vault::Ledger": "bounded" }),
            format!("tagged effect `vault::Ledger`, {unknown}"),
        ),
        (
            "guard-hm",
            serde_json::json!({ "Vault::Ledger": "hm" }),
            "tagged effect `Vault::Ledger` with discipline `hm`, which is not its own".to_owned(),
        ),
        (
            "guard-empty",
            serde_json::json!({ "Vault::Ledger": "" }),
            "tagged effect `Vault::Ledger` with discipline ``, which is not its own".to_owned(),
        ),
        (
            "guard-mixed",
            serde_json::json!({ "Vault::Ledger": "bounded", "Vault::Other": "bounded" }),
            format!("tagged effect `Vault::Other`, {unknown}"),
        ),
    ] {
        for body in [MOCK, CALLER] {
            let (outcome, _) = built(name, &tags, body);
            let errors = outcome.expect_err("the checker's answer is refused");
            assert_eq!(errors.len(), 1, "{tags}: {errors:?}");
            let error = errors.first().expect("one error");
            assert!(error.message.ends_with(&fault), "{tags}: {error:?}");
            assert!(
                error.message.starts_with("discipline-error: checker `"),
                "{error:?}"
            );
            assert!(
                error
                    .path
                    .as_ref()
                    .is_some_and(|path| path.ends_with("vault.ospml")),
                "{tags}: the fault is the vault's checker: {error:?}"
            );
        }
    }
}

/// `handle E as cap` mints a capability and handles it under a local name,
/// so the instance is guarded like the bare `handle E`.
#[test]
fn an_hm_module_cannot_mint_an_instance_of_a_guarded_effect() {
    let forge = "forge amount =\n    handle Vault::Ledger as cap\n        withdraw taken => 0\n    perform cap.withdraw amount\n";
    let (outcome, _) = built("guard-instance", &tagged(), forge);
    let errors = outcome.expect_err("the instance is refused");
    let messages: Vec<_> = errors.iter().map(|error| error.message.as_str()).collect();
    assert_eq!(
        messages,
        vec!["Cannot create an instance of effect 'Vault::Ledger' in an 'hm' module because 'Vault::Ledger' requires discipline 'bounded'. Add '// osprey: types=bounded' to this module or move the instance into a 'bounded' module."],
        "{errors:?}"
    );
    assert_eq!(
        errors.first().and_then(|error| error.line),
        Some(6),
        "{errors:?}"
    );
    let (untagged, _) = built("guard-instance-free", &serde_json::json!({}), forge);
    assert_eq!(
        untagged,
        Ok(()),
        "an unguarded effect is instantiated anywhere"
    );
}

#[test]
fn an_importing_checker_is_told_which_effects_its_import_guards() {
    let config = temp_project("guard-import");
    let runner = scripted(Ok(&answer(&tagged())));
    let user = "// osprey: types=bounded\nnamespace bank\n\nimport bank::Vault\n\nmodule Till\n    export take amount = Vault::pay amount\n";
    let sources = vec![
        source_at("src/till.ospml", user),
        source_at("src/vault.ospml", &marked()),
    ];
    let _checked = apply_with(&config, sources, &runner, &registry(&config.directory));
    let requests = requests_of(&runner);
    assert_eq!(requests.len(), 2, "{requests:?}");
    let till = requests
        .iter()
        .find(|request| request["module"]["path"] == "src/till.ospml")
        .expect("till");
    assert_eq!(till["imports"][0]["name"], "bank::Vault");
    assert_eq!(till["imports"][0]["effect_disciplines"], tagged());
    let vault = requests
        .iter()
        .find(|request| request["module"]["path"] == "src/vault.ospml")
        .expect("vault");
    assert_eq!(vault["imports"].as_array().map(Vec::len), Some(0));
    drop(std::fs::remove_dir_all(&config.directory));
}
