//! What the redundant-annotation proof of a large project may cost: nothing
//! before the errors are out, one proof for a burst of edits, and nothing once
//! it is done. Implements [LSP-PROOF-IDLE].

use super::*;
use std::time::{Duration, Instant};

/// A program too large to be proved with its check, ending in `last`.
fn large(last: &str) -> String {
    let functions = (0..600).map(|n| format!("fn f{n}(x) = x * 2 + {n}\n"));
    functions
        .chain([format!("{last}\n")])
        .collect::<Vec<_>>()
        .concat()
}

const ANNOTATED: &str = "fn last(x: int) -> int = x * 2";

async fn edit(h: &mut Harness, version: i32, text: &str) {
    let params = json!({
        "textDocument": { "uri": URI, "version": version },
        "contentChanges": [{ "text": text }]
    });
    h.notify("textDocument/didChange", params).await;
}

fn codes(report: &Message) -> Vec<String> {
    let params = report.params.as_ref().expect("diagnostics");
    let found = params["diagnostics"].as_array().expect("a list");
    let code = |d: &Value| d["code"].as_str().map(String::from);
    found.iter().filter_map(code).collect()
}

fn redundant(codes: &[String]) -> usize {
    codes
        .iter()
        .filter(|code| *code == "redundant-annotation")
        .count()
}

/// Reports until one satisfies `wanted`, with what came before it.
async fn until(h: &mut Harness, wanted: impl Fn(&[String]) -> bool) -> Vec<Vec<String>> {
    let read = async {
        let mut seen = Vec::new();
        loop {
            seen.push(codes(&h.next_report().await));
            if seen.last().is_some_and(|last| wanted(last)) {
                return seen;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(60), read)
        .await
        .expect("the awaited report")
}

/// The check answers first. The proof waits until the edits stop, runs once
/// for the text that is left, and nothing follows it.
#[tokio::test]
async fn a_burst_of_edits_is_answered_at_once_and_proved_once_when_it_ends() {
    let mut h = Harness::start();
    let opened = codes(&h.open(&large(ANNOTATED)).await);
    assert_eq!(redundant(&opened), 0, "the check waits for no proof");
    for version in 2..6 {
        edit(&mut h, version, &large("fn last(x: int) -> int = missing")).await;
        edit(&mut h, version + 10, &large(ANNOTATED)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let last_edit = Instant::now();
    let seen = until(&mut h, |codes| redundant(codes) > 0).await;
    assert!(
        last_edit.elapsed() >= Duration::from_secs(1),
        "a proof waits for quiet"
    );
    let proved = seen.last().expect("the proved report");
    assert_eq!(redundant(proved), 2, "{proved:?}");
    let more = tokio::time::timeout(Duration::from_secs(4), h.next_report()).await;
    assert!(
        more.is_err(),
        "an idle server has nothing left to say: {more:?}"
    );
    h.shutdown_and_exit().await;
}

/// The editor asks for actions at every cursor move, so that never starts a
/// proof; an author who asks gets one.
#[tokio::test]
async fn only_an_author_starts_a_proof_with_an_action_request() {
    let mut h = Harness::start();
    drop(h.open(&large(ANNOTATED)).await);
    let ask = |kind: u64| {
        json!({
            "textDocument": { "uri": URI },
            "range": { "start": { "line": 600, "character": 0 }, "end": { "line": 600, "character": 40 } },
            "context": { "diagnostics": [], "triggerKind": kind }
        })
    };
    let automatic = h.request(70, "textDocument/codeAction", ask(2)).await;
    assert_eq!(automatic.result, Some(json!([])));
    let invoked = h.request(71, "textDocument/codeAction", ask(1)).await;
    let actions = invoked.result.expect("actions");
    let title = "Remove redundant type annotation";
    let offered = actions.as_array().expect("a list").iter();
    assert_eq!(
        offered.filter(|action| action["title"] == title).count(),
        2,
        "{actions}"
    );
    h.shutdown_and_exit().await;
}
