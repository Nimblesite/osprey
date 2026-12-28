//! What each row program prints, worked out here from the program's meaning
//! and never from its output: `(row, variant, answer after n steps)`.

/// The sum of a 15-node tree numbered 1 to 15.
const TREE: i64 = 120;
/// The nodes each pass over the tree adds one to.
const NODES: i64 = 15;

fn twice(n: i64) -> String {
    (2 * n).to_string()
}

fn flipped(n: i64) -> String {
    // A circle of radius 0 and tag 7 becomes a square and back, one more each step.
    let size = if n % 2 == 0 { n + 7 } else { n * 1000 + 7 };
    size.to_string()
}

fn flipped_shared(n: i64) -> String {
    let before: i64 = (0..n)
        .map(|k| if k % 2 == 0 { k + 7 } else { k * 1000 + 7 })
        .sum();
    let last = if n % 2 == 0 { n + 7 } else { n * 1000 + 7 };
    (before + last).to_string()
}

fn tree_shared(n: i64) -> String {
    let before: i64 = (0..n).map(|k| TREE + NODES * k).sum();
    (before + TREE + NODES * n).to_string()
}

fn ends(n: i64) -> String {
    if n % 2 == 0 {
        "1000 0 999".to_owned()
    } else {
        "1000 999 0".to_owned()
    }
}

/// One variant of one row: its names and its answer after `n` steps.
pub(crate) type Case = (&'static str, &'static str, fn(i64) -> String);

/// Every variant of every row. A `shared` variant is the row's twin with a
/// second owner: it must copy, and its answer reads the old value back.
pub(crate) const CASES: &[Case] = &[
    ("record", "named", |n| format!("{n} 7")),
    ("record", "generic", |n| format!("{n} 7")),
    ("record", "inlined", |n| format!("{n} 7")),
    ("record", "rebuilt", |n| format!("{n} 7")),
    ("record", "matched", |n| format!("{n} {}", 7 + n.min(6))),
    ("record", "wide", |n| format!("{n} n 0.5 true 7 t")),
    ("record", "shared", twice),
    ("variant", "same", |n| (n + 7).to_string()),
    ("variant", "other", flipped),
    ("variant", "generic", |n| (n + 7).to_string()),
    ("variant", "inlined", flipped),
    ("variant", "shared", flipped_shared),
    ("recursive", "mapped", |n| (TREE + NODES * n).to_string()),
    ("recursive", "generic", |n| (TREE + NODES * n).to_string()),
    ("recursive", "mirrored", |n| (TREE + NODES * n).to_string()),
    ("recursive", "chained", |n| {
        (TREE + 60 + NODES * n).to_string()
    }),
    ("recursive", "shared", tree_shared),
    ("nested", "named", |n| format!("{n} in {n} out")),
    ("nested", "generic", |n| format!("{n} in {n} out")),
    ("nested", "rebuilt", |n| format!("{n} in {n} out")),
    ("nested", "inlined", |n| format!("{n} in {n} out")),
    ("nested", "shared", twice),
    ("field", "plain", |n| format!("{n} {n} {n}")),
    ("field", "called", |n| format!("{n} {n} {}", 2 * n)),
    ("field", "named", |n| format!("{n} {n} {n}")),
    ("field", "folded", |n| format!("{n} {n} 0")),
    ("field", "untouched", |n| format!("{n} {n} kept")),
    ("field", "mapped", |n| format!("{n} 1 1")),
    ("field", "shared", twice),
    ("result", "matched", |n| n.to_string()),
    ("result", "direct", |n| n.to_string()),
    ("result", "folded", |n| n.to_string()),
    ("result", "shared", twice),
    ("list", "mapped", |n| format!("1000 {n} {}", 999 + n)),
    ("list", "mappedInline", |n| format!("1000 {n} {}", 999 + n)),
    ("list", "filtered", |_| "1000 0 999".to_owned()),
    ("list", "reversed", ends),
    ("list", "sorted", |_| "1000 0 999".to_owned()),
    ("list", "sortedBy", |_| "1000 999 0".to_owned()),
    ("list", "joined", |_| "1000 0 999".to_owned()),
    ("list", "shared", twice),
    ("map", "fresh", |_| "3 1 2 -1".to_owned()),
    ("map", "kept", |_| "3 1 1 -1".to_owned()),
    ("map", "merged", |_| "3 1 9 -1".to_owned()),
    ("map", "shared", |_| "2".to_owned()),
];
