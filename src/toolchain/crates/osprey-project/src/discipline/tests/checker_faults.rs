//! Checker answers and checker packages the seam refuses: an erased module in a
//! flavor nobody knows, a rejection with nothing to say, and a registered
//! package whose manifest is missing or malformed ([TYPES-DISCIPLINE-VERIFICATION],
//! [TYPES-DISCIPLINE-REGISTRY]).

use super::{
    accepted, apply_one, dependency, one_error, temp_project, write_file, Registry, ERASED,
    ERROR_PREFIX, SIGNATURE, VERSION,
};

#[test]
fn an_erased_module_in_an_unknown_flavor_is_a_discipline_error_naming_it() {
    for flavor in ["cobol", "", "ML!"] {
        let answer = accepted(SIGNATURE, ERASED)
            .replace("\"flavor\":\"ml\"", &format!("\"flavor\":\"{flavor}\""));
        assert_ne!(
            answer,
            accepted(SIGNATURE, ERASED),
            "{flavor}: fixture rewrites"
        );
        let errors = apply_one(&format!("flavor-{}", flavor.len()), Ok(&answer))
            .expect_err("unknown flavor");
        let message = one_error(&errors);
        assert!(
            message.contains("named an unknown flavor"),
            "{flavor}: {message}"
        );
        assert!(message.contains("bounded"), "{flavor}: {message}");
        assert_eq!(
            errors[0].path.as_deref(),
            Some(std::path::Path::new("src/Proof.ospml"))
        );
    }
}

#[test]
fn a_rejection_without_a_diagnostic_still_names_the_checker_package() {
    let answer = serde_json::json!({
        "version": VERSION, "result": "rejected", "signature": "", "erased": null,
        "diagnostics": []
    })
    .to_string();
    let errors = apply_one("silent-reject", Ok(&answer)).expect_err("rejected");
    let message = one_error(&errors);
    assert_eq!(
        message,
        format!(
            "{ERROR_PREFIX}: checker `@osprey/bounded` rejected the module without a diagnostic"
        )
    );
    assert_eq!((errors[0].line, errors[0].column), (None, None));
    assert_eq!(
        errors[0].path.as_deref(),
        Some(std::path::Path::new("src/Proof.ospml"))
    );
}

#[test]
fn a_path_dependency_without_a_manifest_is_an_io_error_on_that_manifest() {
    let mut config = temp_project("registry-missing");
    std::fs::create_dir_all(config.directory.join("absent")).expect("dir");
    config
        .dependencies
        .push(dependency("@osprey/absent", Some("absent")));
    let error = Registry::discover(&config).expect_err("no manifest");
    let manifest = config.directory.join("absent").join("osprey.toml");
    assert_eq!(error.path.as_deref(), Some(manifest.as_path()));
    assert!(error.message.ends_with("(os error 2)"), "{}", error.message);
    assert_eq!((error.line, error.column), (None, None));
}

#[test]
fn a_malformed_dependency_manifest_names_the_dependency_and_its_manifest() {
    for (index, text) in [
        "[project]\nname = bare\n[discipline]\nname = \"bounded\"\n",
        "[lints]\nclosing-run = bare\n",
        "[modules]\nallow_wildcard_imports = maybe\nflavor \"ml\"\n",
    ]
    .into_iter()
    .enumerate()
    {
        let mut config = temp_project(&format!("registry-malformed-{index}"));
        write_file(&config.directory, "broken/osprey.toml", text);
        config
            .dependencies
            .push(dependency("@osprey/broken", Some("broken")));
        let error = Registry::discover(&config).expect_err("malformed");
        assert!(
            error.message.starts_with(&format!(
                "{ERROR_PREFIX}: manifest of `@osprey/broken` is malformed: "
            )),
            "{text:?}: {}",
            error.message
        );
        let manifest = config.directory.join("broken").join("osprey.toml");
        assert_eq!(error.path.as_deref(), Some(manifest.as_path()), "{text:?}");
        assert_eq!((error.line, error.column), (None, None), "{text:?}");
    }
}
