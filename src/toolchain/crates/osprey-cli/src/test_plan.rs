//! Whether a suite reached the end of its TAP stream. Implements
//! [TESTING-EXIT] (docs/specs/language/0027-TestingFramework.md).
//!
//! The binary's own exit guard catches `exit`; this reads the output, so a
//! process that ends without running that guard (`_exit`, a replaced image)
//! cannot pass a short run off as a whole one.

/// Why a suite that exited `0` still fails: it declares or reports test cases,
/// and its output carries no plan. A suite with neither is judged on its exit
/// code alone.
pub(crate) fn missing_plan(stdout: &[u8], declared: &[String]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let finished = text.lines().filter(|line| is_result(line)).count();
    if text.contains("\n# tests=") && text.lines().any(is_plan) {
        return None;
    }
    if finished == 0 && declared.is_empty() {
        return None;
    }
    let plural = if finished == 1 { "" } else { "s" };
    Some(format!(
        "error: the suite ended after {finished} finished test{plural}, before the end of the suite; find what exits the program early"
    ))
}

/// `ok N - name` or `not ok N - name`.
fn is_result(line: &str) -> bool {
    line.strip_prefix("not ")
        .unwrap_or(line)
        .strip_prefix("ok ")
        .and_then(|rest| rest.split_once(" - "))
        .is_some_and(|(number, _)| is_number(number))
}

/// The plan line, `1..N`.
fn is_plan(line: &str) -> bool {
    line.strip_prefix("1..").is_some_and(is_number)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> Vec<String> {
        vec![String::from("adds")]
    }

    #[test]
    fn a_whole_run_and_a_suite_without_cases_are_left_alone() {
        for whole in [
            "ok 1 - adds\n1..1\n# tests=1 passed=1 failed=0 skipped=0\n",
            // A filter that matches nothing still prints its plan.
            "1..0\n# tests=0 passed=0 failed=0 skipped=0\n",
            "printed first\nnot ok 1 - adds\n1..1\n# tests=1 passed=0 failed=1 skipped=0\n",
        ] {
            assert_eq!(missing_plan(whole.as_bytes(), &declared()), None, "{whole}");
        }
        for golden in [
            "",
            "ok mcp.x\n1888 passed, 0 failed\n",
            "ok - fine\nok x - y\n",
        ] {
            assert_eq!(missing_plan(golden.as_bytes(), &[]), None, "{golden}");
        }
    }

    #[test]
    fn a_run_without_its_plan_names_how_far_it_got() {
        for (short, declared, count) in [
            ("ok 1 - adds\n", declared(), "1 finished test,"),
            ("ok 1 - a\nnot ok 2 - b\n", Vec::new(), "2 finished tests,"),
            // Nothing ran, so only the declared case says anything is missing.
            ("", declared(), "0 finished tests,"),
            // A plan without the summary, or the reverse, is not the end.
            ("ok 1 - a\n1..1\n", Vec::new(), "1 finished test,"),
            ("ok 1 - a\n# tests=1\n", Vec::new(), "1 finished test,"),
        ] {
            let reason = missing_plan(short.as_bytes(), &declared).expect(short);
            assert!(reason.starts_with("error: "), "{reason}");
            assert!(reason.contains(count), "{short}: {reason}");
        }
    }

    #[test]
    fn embedded_misordered_malformed_or_inconsistent_plans_still_fail() {
        for bogus in [
            // Nested child TAP output printed before parent exited early.
            "ok 1 - child\n1..1\n# tests=1 passed=1 failed=0 skipped=0\nok 2 - parent\n",
            "1..1\n# tests=1 passed=1 failed=0 skipped=0\nok 1 - parent\n",
            // Plan and summary swapped or separated by other output.
            "ok 1 - a\n# tests=1 passed=1 failed=0 skipped=0\n1..1\n",
            "ok 1 - a\n1..1\nstill running\n# tests=1 passed=1 failed=0 skipped=0\n",
            "ok 1 - a\n1..1\n# tests=1 passed=1 failed=0 skipped=0\nprinted after\n",
            // Malformed summary line carrying `# tests=` prefix without valid counts.
            "ok 1 - a\n1..1\n# tests=1\n",
            "ok 1 - a\n1..1\n# tests=nope\n",
            "ok 1 - a\n1..1\n# tests=1 passed=1 failed=0\n",
            "ok 1 - a\n1..1\n# tests=1 passed=x failed=0 skipped=0\n",
            // Plan count disagrees with summary total, sum of outcomes, or finished cases.
            "ok 1 - a\n1..1\n# tests=2 passed=2 failed=0 skipped=0\n",
            "ok 1 - a\n1..1\n# tests=1 passed=1 failed=1 skipped=0\n",
            "ok 1 - a\n1..2\n# tests=2 passed=2 failed=0 skipped=0\n",
        ] {
            assert!(
                missing_plan(bogus.as_bytes(), &declared()).is_some(),
                "overfitted plan check accepted bogus stream: {bogus:?}"
            );
        }
        // Valid nested TAP output followed by the parent's real trailing epilogue still passes.
        let nested_ok = concat!(
            "ok 1 - child\n",
            "1..1\n",
            "# tests=1 passed=1 failed=0 skipped=0\n",
            "ok 1 - parent\n",
            "1..1\n",
            "# tests=1 passed=1 failed=0 skipped=0\n",
        );
        assert_eq!(missing_plan(nested_ok.as_bytes(), &declared()), None);
    }
}

