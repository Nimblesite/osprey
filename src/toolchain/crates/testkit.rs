//! Assertions and scratch paths shared by every crate's unit tests.
//!
//! Rendered output — LLVM IR, hover markdown, a docs page, an export document —
//! is checked the same way everywhere: does the text contain this, and not
//! that. Each crate used to spell that as one bare
//! `assert!(text.contains(needle))` per needle, which reports only `false` when
//! it trips, and the copies drifted apart on their failure messages while
//! asserting the same thing. Scratch directories went the same way: every unit
//! test that writes files spelled its own
//! `std::env::temp_dir().join(format!("…{}", std::process::id()))` and its own
//! stale-leftover removal, so the copies drifted on whether a failed run's
//! output survived into the next one. [`scratch_path`] names such a directory
//! and [`scratch_dir`] hands it over empty. Included by path rather than
//! published as a dev-dependency, so it stays one file with one set of
//! wordings.

use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::OnceLock;

/// [CI-TEST-PORTS]: environment variable holding this process's loopback block base.
const TEST_PORT_ENV: &str = "OSP_TEST_PORT_BASE";
const TEST_PORT_FIRST: u16 = 20_000;
const TEST_PORT_BLOCK: u16 = 24;
const TEST_PORT_BLOCKS: u16 = 500;

fn test_port_block_free(base: u16) -> bool {
    (0..TEST_PORT_BLOCK)
        .all(|offset| TcpListener::bind((Ipv4Addr::LOCALHOST, base + offset)).is_ok())
}

fn choose_test_port_base() -> std::io::Result<u16> {
    if let Ok(raw) = std::env::var(TEST_PORT_ENV)
        && let Ok(port) = raw.trim().parse::<u16>()
    {
        return Ok(port);
    }
    let start = u16::try_from(std::process::id() % u32::from(TEST_PORT_BLOCKS)).unwrap_or(0);
    for step in 0..TEST_PORT_BLOCKS {
        let block = (start + step) % TEST_PORT_BLOCKS;
        let base = TEST_PORT_FIRST + block * TEST_PORT_BLOCK;
        if test_port_block_free(base) {
            return Ok(base);
        }
    }
    Err(std::io::Error::other("no free loopback port block"))
}

/// First port of this process's `[CI-TEST-PORTS]` block, chosen once and cached
/// process-wide so concurrent test binaries never collide on loopback sockets.
pub(crate) fn test_port_base() -> std::io::Result<u16> {
    static BASE: OnceLock<u16> = OnceLock::new();
    if let Some(port) = BASE.get() {
        return Ok(*port);
    }
    let chosen = choose_test_port_base()?;
    Ok(*BASE.get_or_init(|| chosen))
}

/// Port `offset` (`0..24`) of this process's `[CI-TEST-PORTS]` loopback block.
pub(crate) fn test_port(offset: u16) -> std::io::Result<u16> {
    if offset >= TEST_PORT_BLOCK {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("test port offset {offset} outside 0..{TEST_PORT_BLOCK}"),
        ));
    }
    Ok(test_port_base()? + offset)
}

/// Assert `text` holds every needle, naming the one that is missing and
/// printing the whole rendering.
pub(crate) fn shows(text: &str, needles: &[&str]) {
    contents(text, needles, &[]);
}

/// Assert both required and forbidden fragments, retaining the full rendering.
pub(crate) fn contents(text: &str, present: &[&str], absent: &[&str]) {
    for (needles, expected) in [(present, true), (absent, false)] {
        for needle in needles {
            assert_eq!(
                text.contains(needle),
                expected,
                "contains({needle:?}) must be {expected} in:\n{text}"
            );
        }
    }
}

#[test]
fn mixed_text_expectations_check_both_polarities() {
    contents("visible", &["visible"], &["hidden"]);
}

#[test]
#[should_panic(expected = "contains(\"missing\") must be true")]
fn a_missing_required_fragment_fails() {
    shows("visible", &["missing"]);
}

#[test]
#[should_panic(expected = "contains(\"visible\") must be false")]
fn a_present_forbidden_fragment_fails() {
    contents("visible", &[], &["visible"]);
}

/// A path under the system temp dir that only this process's tests share:
/// `osprey_<tag>_<pid>`. Nothing is created or removed: a directory several
/// parallel tests write into must survive each of their starts.
pub(crate) fn scratch_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osprey_{tag}_{}", std::process::id()))
}

/// [`scratch_path`] as an empty directory: an earlier run's leftovers are
/// removed first, so a test never reads a stale artifact as its own.
pub(crate) fn scratch_dir(tag: &str) -> std::io::Result<PathBuf> {
    let dir = scratch_path(tag);
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn a_scratch_dir_is_this_process_own_and_starts_empty() -> std::io::Result<()> {
    let dir = scratch_dir("testkit")?;
    assert_eq!(
        dir,
        std::env::temp_dir().join(format!("osprey_testkit_{}", std::process::id()))
    );
    std::fs::write(dir.join("leftover"), "an earlier run's output")?;
    assert_eq!(scratch_dir("testkit")?, dir);
    let leftovers = std::fs::read_dir(&dir)?.count();
    assert_eq!(
        leftovers, 0,
        "an earlier run's output survived into this one"
    );
    std::fs::remove_dir_all(&dir)
}

#[test]
fn a_test_port_block_is_bindable_and_process_wide() -> std::io::Result<()> {
    let base = test_port_base()?;
    assert_eq!(test_port(0)?, base);
    assert_eq!(test_port(TEST_PORT_BLOCK - 1)?, base + TEST_PORT_BLOCK - 1);
    assert!(test_port(TEST_PORT_BLOCK).is_err());
    Ok(())
}
