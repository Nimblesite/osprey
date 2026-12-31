//! Same-namespace siblings (HM modules, namespace-level types, and sibling
//! compiler-signed disciplined modules) resolve without explicit imports
//! ([TYPES-DISCIPLINE-SIGNED], #1017).

use super::*;
use std::cell::RefCell;

const MODEL: &str =
    "namespace trial\n\ntype Pair =\n    low : int\n\ntype Shape = Dot | Line int\n";
const LOW: &str = "namespace trial\n\nmodule Low\n    export twice n = satAdd n n\n";
const MID_MARKED: &str = "// osprey: types=bounded\nnamespace trial\n\nmodule Mid\n    export f n = Pair(low = Low::twice n)\n    export shape n = Line n\n";
const MAIN: &str = "namespace trial\n\nprint \"${toString (Mid::f 3).low}\"\n";
const ALPHA_MARKED: &str =
    "// osprey: types=bounded\nnamespace trial\n\nmodule Alpha\n    export call n = Zeta::bump n\n";
const ZETA_MARKED: &str = "// osprey: types=bounded\nnamespace trial\n\nmodule Zeta\n    export bump n = Pair(low = satAdd n 1)\n";

struct PassthroughUnsigned {
    requests: RefCell<Vec<serde_json::Value>>,
}

impl CheckerRunner for PassthroughUnsigned {
    fn run(&self, _: &Discipline, request: &str) -> Result<String, String> {
        let parsed: serde_json::Value =
            serde_json::from_str(request).map_err(|error| error.to_string())?;
        let source = parsed["module"]["source"]
            .as_str()
            .unwrap_or_default()
            .replace("types=bounded", "types=hm");
        let flavor = parsed["module"]["flavor"]
            .as_str()
            .unwrap_or("ml")
            .to_owned();
        self.requests.borrow_mut().push(parsed);
        Ok(serde_json::json!({
            "version": VERSION, "result": "accepted", "signature": "",
            "erased": { "flavor": flavor, "source": source }, "diagnostics": []
        })
        .to_string())
    }

    fn binary_digest(&self, _: &Discipline) -> Result<u64, String> {
        Ok(0)
    }
}

fn check_all(name: &str, files: Vec<SourceFile>) -> (Vec<SourceFile>, Vec<serde_json::Value>) {
    let config = temp_project(name);
    let registry = registry(&config.directory);
    let runner = PassthroughUnsigned {
        requests: RefCell::new(Vec::new()),
    };
    let checked = apply_with(&config, files, &runner, &registry).expect("discipline seam accepts");
    let assembled = crate::assemble::assemble(&config, &checked).expect("project assembles");
    let errors = osprey_types::check_program(&assembled.program);
    assert!(errors.is_empty(), "type errors: {errors:?}");
    let requests = runner.requests.into_inner();
    drop(std::fs::remove_dir_all(&config.directory));
    (checked, requests)
}

#[test]
fn compiler_signed_module_sees_same_namespace_hm_module_and_record_type() {
    // `mid.ospml` sorts before `model.ospml` and `main.ospml` has no module.
    let files = vec![
        source_at("src/main.ospml", MAIN),
        source_at("src/mid.ospml", MID_MARKED),
        source_at("src/model.ospml", MODEL),
        source_at("src/low.ospml", LOW),
    ];
    let (_, requests) = check_all("ns-sibling-hm", files);
    assert_eq!(requests.len(), 1);
    let imports = requests[0]["imports"].as_array().expect("imports");
    assert_eq!(imports.len(), 1, "Mid receives sibling Low's signature");
    assert_eq!(imports[0]["name"], "trial::Low");
}

#[test]
fn redundant_self_namespace_import_does_not_infer_moduleless_main_early() {
    let mid = MID_MARKED.replace("namespace trial\n", "namespace trial\nimport trial\n");
    let files = vec![
        source_at("src/main.ospml", MAIN),
        source_at("src/mid.ospml", &mid),
        source_at("src/model.ospml", MODEL),
        source_at("src/low.ospml", LOW),
    ];
    let (checked, requests) = check_all("ns-self-import", files);
    assert_eq!(checked.len(), 4);
    assert_eq!(requests.len(), 1);
}

#[test]
fn compiler_signed_module_sees_later_same_namespace_disciplined_sibling() {
    let main = "namespace trial\n\nprint \"${toString (Alpha::call 3).low}\"\n";
    let files = vec![
        source_at("src/alpha.ospml", ALPHA_MARKED),
        source_at("src/main.ospml", main),
        source_at("src/model.ospml", MODEL),
        source_at("src/zeta.ospml", ZETA_MARKED),
    ];
    let (checked, requests) = check_all("ns-sibling-disciplined", files);
    assert_eq!(checked.len(), 4);
    assert_eq!(requests.len(), 2);
}

fn default_source(path: &str, text: &str) -> SourceFile {
    let parsed = osprey_syntax::parse_program_with_flavor(text, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    SourceFile {
        path: PathBuf::from(path),
        flavor: Flavor::Default,
        source: text.to_string(),
        program: parsed.program,
        discipline: None,
    }
}

#[test]
fn record_only_export_and_annotated_adt_return_sign_with_source_type_names() {
    let record_only =
        "// osprey: types=bounded\nnamespace trial\n\nmodule Mid\n    export f n = Pair(low = n)\n";
    let annotated_adt = "// osprey: types=bounded\nnamespace trial;\n\nmodule Tagged {\n    export fn wrap(n: int) -> Shape = Line(n)\n}\n";
    let main =
        "namespace trial\n\nprint \"${toString (Mid::f 3).low}|${toString (Tagged::wrap 4)}\"\n";
    let files = vec![
        source_at("src/main.ospml", main),
        source_at("src/mid.ospml", record_only),
        source_at("src/model.ospml", MODEL),
        default_source("src/tagged.osp", annotated_adt),
    ];
    let (checked, requests) = check_all("ns-record-and-adt", files);
    assert_eq!(checked.len(), 4);
    assert_eq!(requests.len(), 2);
}

/// [TYPES-DISCIPLINE-SEAM]: a checker receives the signature of every import. A parameter that shares its name with
/// a sibling's declaration is no use of that sibling, so it never holds the module's signature back.
#[test]
fn an_importer_gets_the_signature_of_a_module_whose_parameter_is_named_like_a_later_sibling() {
    let alpha = "// osprey: types=bounded\nnamespace trial\n\nmodule Alpha\n    export call total = satAdd total 1\n";
    let beta = "// osprey: types=bounded\nnamespace other\nimport trial::Alpha\n\nmodule Beta\n    export go n = Alpha::call n\n";
    let zeta = "// osprey: types=bounded\nnamespace trial\n\ntotal = 3\n";
    let files = vec![
        source_at("src/alpha.ospml", alpha),
        source_at("src/beta.ospml", beta),
        source_at("src/zeta.ospml", zeta),
        source_at("src/main.ospml", "namespace trial\n\nprint \"ok\"\n"),
    ];
    let (_, requests) = check_all("ns-shadowed-name", files);
    let beta = requests
        .iter()
        .find(|request| request["module"]["path"].as_str().is_some_and(|path| path.contains("beta")))
        .expect("beta is checked");
    assert_eq!(beta["imports"][0]["name"], "trial::Alpha", "{beta}");
}
