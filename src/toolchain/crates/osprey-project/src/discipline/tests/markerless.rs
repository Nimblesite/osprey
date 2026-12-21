//! [TYPES-DISCIPLINE-NO-HARM] Compare the direct script path with the
//! project discipline seam. Running the standalone CLI twice bypasses it.
use super::{apply, marker, scripted, Path, PathBuf, ProjectConfig, SourceFile};
use crate::source::Rules;

#[test]
fn markerless_corpus_preserves_ir_and_diagnostics() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../osprey/tests");
    let config = ProjectConfig::for_root(&root);
    let mut checked = 0;
    for path in corpus(&root) {
        let text = std::fs::read_to_string(&path).expect("read corpus program");
        if marker(&text).is_none()
            && (path.extension().is_none_or(|e| e != "py")
                || osprey_syntax::flavor_marker(&text) == Some("python"))
        {
            compare(&config, &path, text);
            checked += 1;
        }
    }
    assert!(checked >= 431, "only {checked} markerless programs");
    eprintln!("Compared {checked} markerless programs");
}

fn corpus(root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    Rules {
        keep: &corpus_program,
        skip: &|_| false,
    }
    .visit(root, &mut paths, &crate::ProjectError::io)
    .expect("read differential corpus");
    paths.sort();
    paths
}

// Match corpus_files.sh, including standalone TypeScript and Python suites.
fn corpus_program(path: &Path) -> bool {
    path.with_extension("")
        .extension()
        .is_some_and(|e| e == "test")
        && matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("osp" | "ospml" | "py" | "ts")
        )
}

fn compare(config: &ProjectConfig, path: &Path, text: String) {
    let input = crate::parse_text(path.to_owned(), text, None).expect("parse corpus program");
    let runner = scripted(Err("markerless program ran a checker"));
    let out = apply(config, vec![input.clone()], &runner).expect("markerless seam");
    assert_eq!(runner.calls.get(), 0, "{}", path.display());
    let [output]: [SourceFile; 1] = out.try_into().expect("one source");
    assert_eq!(input.source, output.source, "{}", path.display());
    assert_eq!(output.discipline, None, "{}", path.display());
    assert_eq!(input.path, output.path);
    assert_eq!(input.flavor, output.flavor);
    assert_eq!(input.program, output.program, "{}", path.display());
    let (before, diagnostics) = compile(input);
    let (after, actual) = compile(output);
    assert_eq!(diagnostics, actual, "{}", path.display());
    assert!(before == after, "IR changed for {}", path.display());
}

fn compile(
    file: SourceFile,
) -> (
    String,
    (Vec<osprey_types::TypeWarning>, Vec<crate::ProjectWarning>),
) {
    let mut warnings =
        osprey_types::source_warnings(&file.program, &file.source, file.flavor, &file.path);
    let (program, advice) = if crate::needs_assembly(&file.program) {
        let project = crate::assemble_one(file).expect("assemble corpus program");
        (project.backend_program().clone(), project.warnings)
    } else {
        (file.program, Vec::new())
    };
    let checked = osprey_types::check_and_publish(&program).expect("type check corpus program");
    warnings.extend_from_slice(checked.implicit_failures());
    warnings.extend(osprey_types::memory_safety_warnings(&program, "gc"));
    osprey_codegen::set_reused_check(Some(checked));
    let ir = osprey_codegen::compile_program(&program).expect("compile corpus program");
    (ir, (warnings, advice))
}
