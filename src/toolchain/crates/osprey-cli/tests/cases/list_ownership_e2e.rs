// [BUILTIN-LIST-APPEND] [BUILTIN-LIST-PREPEND] [BUILTIN-LIST-DROP] [BUILTIN-LIST-SORT]
// Spec-driven CLI E2E for #617: Default + ML twins under GC and ARC (0 live objects),
// pinning every element of every snapshot, branch, view, and managed string list.

use super::osprey;
use std::path::Path;

fn csv_ints(iter: impl IntoIterator<Item = i64>) -> String {
    iter.into_iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn csv_strs(iter: impl IntoIterator<Item = String>) -> String {
    iter.into_iter().collect::<Vec<_>>().join(",")
}

fn expected_output() -> String {
    let mut tco_a = Vec::with_capacity(70);
    for i in 0_i64..70 {
        let bonus = tco_a.last().copied().unwrap_or(0);
        tco_a.push(i + (bonus & 3));
    }
    let fl_copy: Vec<i64> = (0_i64..33).map(|x| x + 10).collect();
    let grown_single: Vec<i64> = std::iter::once(42).chain(100..140).collect();
    let pre70: Vec<i64> = (0_i64..70).rev().collect();
    let branch_pre: Vec<i64> = (100_i64..135).rev().chain(0..40).collect();
    let branch_app: Vec<i64> = (0_i64..40).chain(200..235).collect();
    let mut mixed = Vec::new();
    for i in 0_i64..40 {
        mixed.push(i);
        mixed.insert(0, -(i + 1));
    }
    let helper_out: Vec<i64> = (1_i64..33).chain(std::iter::once(999)).collect();
    let helper_more: Vec<i64> = (1_i64..40).collect();
    let str_seed = csv_strs((0..40).map(|i| format!("s{i}")));
    let str_view = csv_strs((31..40).map(|i| format!("s{i}")));
    let str_rest = csv_strs((31..40).map(|i| format!("s{i}!")));
    let str_grown = csv_strs((0..70).map(|i| format!("s{i}")));
    let str_one_more =
        csv_strs(std::iter::once("only".to_owned()).chain((0..35).map(|i| format!("x{i}"))));
    let lines = [
        csv_ints(0..0),
        csv_ints(0..1),
        csv_ints(0..31),
        csv_ints(0..32),
        csv_ints(0..33),
        csv_ints(0..64),
        csv_ints(0..1024),
        csv_ints(0..1057),
        csv_ints(tco_a),
        csv_ints(fl_copy),
        format!("42|42|{}", csv_ints(grown_single)),
        csv_ints(pre70),
        csv_ints(0..40),
        csv_ints(branch_pre),
        csv_ints(branch_app),
        csv_ints(mixed),
        format!("{}|{}", csv_ints(0..36), csv_ints(0..35)),
        format!("{}|{}", csv_ints(10..44), csv_ints(10..80)),
        format!(
            "{}|{}|{}",
            csv_ints(1..33),
            csv_ints(helper_out),
            csv_ints(helper_more)
        ),
        format!(
            "{}|{}|{}|",
            csv_ints(0..33),
            csv_ints(0..33),
            csv_ints(31..64)
        ),
        format!("{str_seed}|{str_view}|{str_rest}|{str_grown}|only|{str_one_more}"),
        format!(
            "0,0,1,2,2,4,3,6|0,0,1,2,2,4,3,6|{}|{}|{}|{}|{}|{}",
            csv_ints(0..5),
            csv_ints(0..6),
            csv_ints((0..5).rev()),
            csv_ints((0..6).rev()),
            csv_strs((0..35).map(|i| format!("s{i}"))),
            csv_strs((0..36).map(|i| format!("s{i}")))
        ),
    ];
    format!("{}\n", lines.join("\n"))
}

#[test]
fn list_ownership_sharing_preserves_every_snapshot_across_flavors_and_backends() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let expected = expected_output();
    for ext in ["osp", "ospml"] {
        let file = fixtures.join(format!("list_ownership_sharing.{ext}"));
        for mode in ["--memory=gc", "--memory=arc"] {
            let mut cmd = osprey();
            let _ = cmd.arg(&file).args(["--run", "--quiet", mode]);
            if mode == "--memory=arc" {
                let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
            }
            let out = super::finish(&mut cmd);
            assert_eq!(out.code, Some(0), "{ext} {mode} stderr:\n{}", out.stderr);
            assert_eq!(out.stdout, expected, "{ext} {mode}");
            if mode == "--memory=arc" {
                assert!(
                    out.stderr.contains("[osp-arc] exit: 0 live objects,"),
                    "ARC leak in {ext}:\n{}",
                    out.stderr
                );
            }
        }
    }
}
