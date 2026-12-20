//! [OPT-LIST-FLAT-SPAN] (#565) Under conservative tracing GC, a counted
//! fast-span read loop derives an interior `slots` pointer from each invariant
//! `OspreyList*` header before entering the loop. If the last external root
//! drops mid-loop while the body allocates and triggers GC, the volatile root
//! spill keeps every fast-read header and its flat buffer or trie leaf alive
//! across every iteration until the loop exits.

use super::bounded;
use super::bounded_program;

use std::io;

const PROGRAM: &str = r#"effect Clear {
    clear: fn(int) -> int
}

fn churnLarge(k: int, acc: int) -> int = match k <= 0 {
    true => acc
    false => {
        let g = toList(range(900000, 902048))
        let s = listGet(g, 0) ?: 0
        churnLarge(satSub(k, 1), satAdd(acc, satSub(s, 900000)))
    }
}

fn churnSmall(k: int, acc: int) -> int = match k <= 0 {
    true => acc
    false => {
        let g = toList(range(700000, 700032))
        let b = toList(range(800000, 802000))
        let s = satAdd(listGet(g, 0) ?: 0, listGet(b, 0) ?: 0)
        churnSmall(satSub(k, 1), satAdd(acc, satSub(s, 1500000)))
    }
}

fn buildTrie(n: int, acc: List<int>) -> List<int> = match n > 0 {
    true => buildTrie(satSub(n, 1), listPrepend(acc, n))
    false => acc
}

fn sumDropLarge(xs: List<int>, i: int, end: int, acc: int) -> int = match i < end {
    true => {
        let _ = match i == 0 {
            true => perform Clear.clear(1)
            false => 0
        }
        let c = churnLarge(350, 0)
        sumDropLarge(xs, satAdd(i, 1), end, satAdd(acc, satAdd(listGet(xs, i) ?: -1000, c)))
    }
    false => acc
}

fn sumDropSmall(xs: List<int>, i: int, end: int, acc: int) -> int = match i < end {
    true => {
        let _ = match i == 0 {
            true => perform Clear.clear(2)
            false => 0
        }
        let c = churnSmall(300, 0)
        sumDropSmall(xs, satAdd(i, 1), end, satAdd(acc, satAdd(listGet(xs, i) ?: -1000, c)))
    }
    false => acc
}

fn sumTrieChunk(xs: List<int>, i: int, end: int, acc: int) -> int = match i < end {
    true => {
        let _ = match i == 0 {
            true => perform Clear.clear(3)
            false => 0
        }
        let c = churnSmall(200, 0)
        sumTrieChunk(xs, satAdd(i, 1), end, satAdd(acc, satAdd(listGet(xs, i) ?: -1000, c)))
    }
    false => acc
}

fn sumDualEarly(a: List<int>, b: List<int>, i: int, end: int, acc: int) -> int = match i < end {
    true => {
        let _ = match i == 0 {
            true => perform Clear.clear(4)
            false => 0
        }
        let c = churnLarge(200, 0)
        let va = listGet(a, i) ?: -1000
        let vb = listGet(b, i) ?: -1000
        match i == 10 {
            true => satAdd(acc, satAdd(va, satAdd(vb, c)))
            false => sumDualEarly(a, b, satAdd(i, 1), end, satAdd(acc, satAdd(va, satAdd(vb, c))))
        }
    }
    false => acc
}

fn makeDrop(n: int) -> List<int> = listDrop(toList(range(0, n)), 7)

fn main() = {
    mut large = makeDrop(2048)
    mut small = makeDrop(32)
    mut trie = buildTrie(32, [])
    mut left = makeDrop(2048)
    mut right = makeDrop(2048)
    handle Clear {
        clear which => match which {
            1 => {
                large = []
                0
            }
            2 => {
                small = []
                0
            }
            3 => {
                trie = []
                0
            }
            _ => {
                left = []
                right = []
                0
            }
        }
    }
    let r1 = sumDropLarge(large, 0, 20, 0)
    let r2 = sumDropSmall(small, 0, 20, 0)
    let r3 = sumTrieChunk(trie, 0, 30, 0)
    let r4 = sumDualEarly(left, right, 0, 20, 0)
    let r5 = sumDropLarge(makeDrop(100), 0, 10, 0)
    print("${r1} ${r2} ${r3} ${r4} ${r5}")
}
"#;

// r1 = sum(7..=26) = 330, r2 = 330, r3 = sum(1..=30) = 465,
// r4 = 2 * sum(7..=17) = 264, r5 = sum(7..=16) = 115.
const EXPECTED: &str = "330 330 465 264 115\n";

fn run(tag: &str, memory: &str, envs: &[(&str, &str)]) -> io::Result<bounded::Bounded> {
    let memory_flag = format!("--memory={memory}");
    let args = ["--run", "--quiet", "--no-warnings", memory_flag.as_str()];
    bounded_program::run_within_budget(tag, PROGRAM, &args, envs)
}

#[test]
fn fast_span_read_roots_survive_gc_collections() -> io::Result<()> {
    for (tag, envs) in [
        ("gc_fast_span_pages", &[("OSPREY_GC_DEBUG", "1")][..]),
        (
            "gc_fast_span_nopages",
            &[("OSPREY_GC_DEBUG", "1"), ("OSPREY_GC_PAGES", "0")][..],
        ),
    ] {
        let out = run(tag, "gc", envs)?;
        let stderr = out.stderr.as_str();
        assert_eq!(
            (out.stopped.as_deref(), out.code, out.stdout.as_str()),
            (None, Some(0), EXPECTED),
            "{tag}: {}: {stderr}",
            out.summary()
        );
        let collections = stderr.matches("[osp-gc] collect #").count();
        assert!(collections >= 10, "{tag}: only {collections} collections");
        assert!(!stderr.contains("collection disabled"), "{tag}: {stderr}");
    }
    Ok(())
}

#[test]
fn fast_span_read_roots_exact_under_arc() -> io::Result<()> {
    let out = run("arc_fast_span_roots", "arc", &[])?;
    assert_eq!(
        (out.stopped.as_deref(), out.code, out.stdout.as_str()),
        (None, Some(0), EXPECTED),
        "{}: {}",
        out.summary(),
        out.stderr
    );
    Ok(())
}
