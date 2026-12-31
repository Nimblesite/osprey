//! Lays a small repository beside its base and runs the built `code-rules` on it.

use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What the base owes: a long function, a skipped test and a hollow one, which may stay but not spread.
pub(crate) const BASE: [(&str, &str); 4] = [
    ("src/old.rs", "fn long() {\n1;\n2;\n3;\n4;\n5;\n6;\n7;\n8;\n9;\n10;\n11;\n12;\n13;\n14;\n15;\n16;\n17;\n18;\n19;\n}\n"),
    ("tests/old.rs", "#[test]\n#[ignore = \"slow\"]\nfn skipped() { assert_eq!(f(1), 2); }\n#[test]\nfn hollow() { f(1); }\n#[test]\nfn sound() { assert_eq!(f(1), 2); }\n"),
    ("test/old.test.ts", "it('adds', () => { assert.equal(add(1, 1), 2); });\nit('takes', () => { expect(take(2, 1)).toBe(1); });\n"),
    ("tests/old.test.osp", "test(\"adds\", fn() => expect(1 + 1, 2))\n"),
];

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("make the folder");
        std::fs::write(file, text).expect("write the file");
    }
}

pub(crate) fn listed(files: &[(&str, &str)]) -> String {
    let paths: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    paths.join("\n")
}

/// The report on `changed`, laid over the base, and whether it held. `moved` is what git says about moved files.
pub(crate) fn check(changed: &[(&str, &str)], gone: &[&str], moved: &str) -> (String, bool) {
    let kept = BASE
        .iter()
        .filter(|(path, _)| !gone.contains(path) && changed.iter().all(|(new, _)| new != path));
    let now: Vec<(&str, &str)> = kept.chain(changed).copied().collect();
    compare(&BASE, &now, moved)
}

/// The report on the tree `now` beside the tree `base`, and whether it held.
pub(crate) fn compare(base: &[(&str, &str)], now: &[(&str, &str)], moved: &str) -> (String, bool) {
    let output = beside(base, &listed(base), now, moved);
    let report = String::from_utf8_lossy(&output.stdout).into_owned();
    (report, output.status.success())
}

/// What the check does with the two trees. `files` is what git lists in the base.
pub(crate) fn beside(
    base: &[(&str, &str)],
    files: &str,
    now: &[(&str, &str)],
    moved: &str,
) -> Output {
    let at = NEXT.fetch_add(1, Ordering::SeqCst);
    let name = format!("code-rules-{}-{at}", std::process::id());
    let root = std::env::temp_dir().join(name);
    write(&root.join("base"), base);
    write(&root.join("now"), now);
    write(&root, &[("base.files", files), ("moved", moved)]);
    write(&root, &[("now.files", &listed(now))]);
    let output = code_rules(&root, &["base", "base.files", "now", "now.files", "moved"]);
    std::fs::remove_dir_all(&root).expect("take the fixture away");
    output
}

pub(crate) fn code_rules(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_code-rules"));
    command
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run code-rules")
}

/// Each source is refused, and the report has every one of its texts.
pub(crate) fn refused(file: &str, sources: &[(&str, &str)]) {
    each(sources, |(source, wanted)| {
        let (report, held) = check_one(file, source);
        let right = !held && report.contains(wanted) && !report.contains(", 0 failed");
        (!right).then(|| format!("{source}\nshould say `{wanted}`:\n{report}"))
    });
}

pub(crate) fn accepted(file: &str, sources: &[&str]) {
    each(sources, |source| {
        let (report, held) = check_one(file, source);
        let right = held && report.ends_with("code rules: 0 broken, 0 failed\n");
        (!right).then(|| format!("{source}\nwas refused:\n{report}"))
    });
}

/// Fails with everything that `wrong` says about the cases.
fn each<T>(cases: &[T], wrong: impl Fn(&T) -> Option<String>) {
    let wrong: Vec<String> = cases.iter().filter_map(wrong).collect();
    assert!(
        !cases.is_empty() && wrong.is_empty(),
        "{}",
        wrong.join("\n")
    );
}

pub(crate) fn check_one(file: &str, source: &str) -> (String, bool) {
    check(&[(file, source)], &[], "")
}
