//! Same-namespace siblings (modules, types, ADTs, and other disciplined
//! modules) visible to a compiler-signed disciplined module without explicit
//! imports ([TYPES-DISCIPLINE-SIGNED], #1017).

#![expect(
    clippy::expect_used,
    reason = "test assertions: a failed scratch write is a test failure, not a production panic"
)]

use super::{answer::answer, testkit};
use std::path::{Path, PathBuf};
use std::process::Command;

const CHECKER_MANIFEST: &str = "[package]\nname = \"@test/nsbound\"\n\n[discipline]\nname = \"nsbound\"\nchecker = \"checker.ospml\"\n";
const CHECKER_SRC: &str = r#"namespace nsbound

field (json, name) = jsonField (json, name) ?: JsonNull
textOf v = jsonText v ?: ""
enc s = (jsonEncode (JsonString s)) ?: "\"\""

answer line =
    doc = jsonDecode line ?: JsonNull
    mode = textOf (field (doc, "mode"))
    modObj = field (doc, "module")
    flavor = textOf (field (modObj, "flavor"))
    source = textOf (field (modObj, "source"))
    erased = replace (source, "types=nsbound", "types=hm") ?: source
    badCaller = mode == "caller" && contains (source, "99")
    match badCaller
        true => "{\"version\":3,\"result\":\"rejected\",\"signature\":\"\",\"erased\":null,\"diagnostics\":[{\"code\":\"range\",\"severity\":\"error\",\"line\":1,\"column\":0,\"message\":\"99 out of range\"}]}"
        false =>
            facts = match contains (source, "module Alpha")
                true => ",\"facts\":{\"Alpha\":\"0..9\"}"
                false => ""
            "{\"version\":3,\"result\":\"accepted\",\"signature\":\"\"" + facts + ",\"erased\":{\"flavor\":" + (enc flavor) + ",\"source\":" + (enc erased) + "},\"diagnostics\":[]}"

main () = match input ()
    None => cleanupProcess 0
    Some line => print (answer line)
"#;

const MODEL: &str =
    "namespace synth\n\ntype Pair =\n    low : int\n\ntype Shape = Dot | Line int\n";
const LOW: &str = "namespace synth\n\nmodule Low\n    export twice n = satMul n 2\n";
const ZETA: &str =
    "// osprey: types=nsbound\nnamespace synth\n\nmodule Zeta\n    export bump n = satAdd n 1\n";
const ALPHA: &str = "// osprey: types=nsbound\nnamespace synth\n\nmodule Alpha\n    export build n = Pair(low = satAdd (Low::twice n) (Zeta::bump n))\n    export tag n = Line n\n";
const DEFAULT_TAG: &str = "// osprey: types=nsbound\nnamespace synth;\n\nmodule Tagged {\n    export fn wrap(n: int) -> Shape = Line(n)\n}\n";
const MAIN: &str = "namespace synth\n\nprint \"${toString (Alpha::build 3).low}|${toString (Alpha::tag 2)}|${toString (Tagged::wrap 4)}\"\n";

fn write(dir: &Path, relative: &str, text: &str) {
    let path = dir.join(relative);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, text).expect("write fixture");
}

fn project(tag: &str) -> PathBuf {
    let dir = testkit::scratch_dir(&format!("discipline_ns_{tag}")).expect("scratch");
    write(&dir, "checker/osprey.toml", CHECKER_MANIFEST);
    write(&dir, "checker/checker.ospml", CHECKER_SRC);
    write(
        &dir,
        "app/osprey.toml",
        "[project]\nname = \"ns_app\"\nsource_roots = [\"src\"]\ndefault_namespace = \"synth\"\n\n[dependencies]\n\"@test/nsbound\" = { path = \"../checker\" }\n",
    );
    write(&dir, "app/src/alpha.ospml", ALPHA);
    write(&dir, "app/src/low.ospml", LOW);
    write(&dir, "app/src/main.ospml", MAIN);
    write(&dir, "app/src/model.ospml", MODEL);
    write(&dir, "app/src/tagged.osp", DEFAULT_TAG);
    write(&dir, "app/src/zeta.ospml", ZETA);
    dir
}

fn osprey(project: &Path, mode: &str) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(project)
        .args([mode, "--memory=gc"])
        .output()
        .expect("run osprey");
    answer(&output)
}

fn expect_run(app: &Path, label: &str) {
    let (code, stdout, stderr) = osprey(app, "--run");
    assert_eq!(code, Some(0), "{label}: {stderr}");
    assert_eq!(stdout, "10|Line(2)|Line(4)\n");
}

#[test]
fn disciplined_modules_see_same_namespace_types_siblings_and_enforce_facts() {
    let dir = project("full");
    let app = dir.join("app");
    expect_run(&app, "same-namespace project runs");
    let with_import = ALPHA.replace("namespace synth\n", "namespace synth\nimport synth\n");
    write(&app, "src/alpha.ospml", &with_import);
    expect_run(&app, "self-namespace import runs");
    write(
        &app,
        "src/main.ospml",
        "namespace synth\n\nprint \"${toString (Alpha::build 99).low}\"\n",
    );
    let (code, _, stderr) = osprey(&app, "--check");
    assert_ne!(code, Some(0), "out-of-range caller must still be refused");
    assert!(stderr.contains("nsbound/range"), "refusal: {stderr}");
    drop(std::fs::remove_dir_all(dir));
}
