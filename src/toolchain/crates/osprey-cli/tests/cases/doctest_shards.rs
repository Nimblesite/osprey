//! `OSPREY_DOCTEST_SHARD` splits one source's documented declarations over
//! jobs: every shard runs its own, together they run each exactly once, and a
//! malformed shard is refused by name. [DOC-DOCTEST-HARNESS]

use super::{assert_refused, finished, osprey, Scratch};

/// One documented declaration whose example prints its own name, `NAME`.
const DOCUMENTED: &str = "/// Returns its argument.
/// # Examples
/// ```osprey
/// print(NAME(\"NAME\"))
/// ```
/// ```output
/// NAME
/// ```
fn NAME(n) = n

";

/// Five documented declarations, each printing its own name.
fn five_documented() -> String {
    ["alpha", "beta", "gamma", "delta", "epsilon"]
        .iter()
        .map(|name| DOCUMENTED.replace("NAME", name))
        .collect()
}

fn passed(source: &std::path::Path, shard: Option<&str>) -> usize {
    let mut command = osprey();
    let _ = command
        .arg(source)
        .arg("--doctests")
        .env("OSPREY_TEST_JOBS", "2");
    if let Some(shard) = shard {
        let _ = command.env("OSPREY_DOCTEST_SHARD", shard);
    }
    let (code, stdout, stderr) = finished(&mut command);
    assert_eq!(code, Some(0), "{shard:?}: {stdout}\n{stderr}");
    let count = stdout
        .strip_prefix("doctests: ")
        .and_then(|rest| rest.strip_suffix(" passed, 0 failed\n"))
        .and_then(|count| count.parse().ok());
    assert!(count.is_some(), "{shard:?}: {stdout}");
    count.unwrap_or_default()
}

#[test]
fn doctest_shards_split_declarations_and_refuse_malformed_parts() {
    let scratch = Scratch::new("doctest_shards");
    let source = scratch.write("source.osp", &five_documented());
    assert_eq!(passed(&source, None), 5);
    assert_eq!(passed(&source, Some("1/1")), 5);
    for (parts, expected) in [
        (2, [3, 2].as_slice()),
        (3, &[2, 2, 1]),
        (5, &[1; 5]),
        (7, &[1, 1, 1, 1, 1, 0, 0]),
    ] {
        let counts: Vec<usize> = (1..=parts)
            .map(|part| passed(&source, Some(&format!("{part}/{parts}"))))
            .collect();
        assert_eq!(counts, expected, "{parts} parts");
    }
    for shard in ["0/3", "4/3", "1/0", "3", "a/b", "", "1/2/3", "-1/2"] {
        assert_refused(
            osprey()
                .arg(&source)
                .arg("--doctests")
                .env("OSPREY_DOCTEST_SHARD", shard),
            2,
            &format!("osprey --doctests: OSPREY_DOCTEST_SHARD must be part/parts with 1 <= part <= parts, not `{shard}`"),
        );
    }
}
