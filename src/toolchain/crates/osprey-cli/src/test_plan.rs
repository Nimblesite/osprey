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
    if has_valid_epilogue(&text, finished) {
        return None;
    }
    if finished == 0 && declared.is_empty() {
        return None;
    }
    let plural = if finished == 1 { "" } else { "s" };
    Some(format!(
        "error: the suite ended after {finished} finished test{plural}, before the end of the suite. Find what exits the program early. If the program prints its own results, end them with `1..N` and `# tests=N passed=P failed=F skipped=S`"
    ))
}

/// Whether `text` ends with `osp_test_finalize`'s exact two-line epilogue:
/// `1..<N>` immediately followed by `# tests=<N> passed=<P> failed=<F> skipped=<S>`
/// with `P + F + S == N` and at least `N` reported TAP result lines.
fn has_valid_epilogue(text: &str, finished: usize) -> bool {
    let mut lines = text.lines();
    let Some(summary_line) = lines.next_back() else {
        return false;
    };
    let Some(plan_line) = lines.next_back() else {
        return false;
    };
    let Some(plan) = parse_plan(plan_line) else {
        return false;
    };
    let Some((total, passed, failed, skipped)) = parse_summary(summary_line) else {
        return false;
    };
    let outcomes = passed
        .checked_add(failed)
        .and_then(|count| count.checked_add(skipped));
    plan == total && outcomes == Some(total) && usize::try_from(plan).is_ok_and(|n| finished >= n)
}

/// `ok N - name` or `not ok N - name`.
fn is_result(line: &str) -> bool {
    line.strip_prefix("not ")
        .unwrap_or(line)
        .strip_prefix("ok ")
        .and_then(|rest| rest.split_once(" - "))
        .is_some_and(|(number, _)| parse_count(number).is_some())
}

/// The plan line, `1..N`.
fn parse_plan(line: &str) -> Option<u64> {
    line.strip_prefix("1..").and_then(parse_count)
}

/// The summary line, `# tests=T passed=P failed=F skipped=S`.
fn parse_summary(line: &str) -> Option<(u64, u64, u64, u64)> {
    let mut parts = line.strip_prefix("# ")?.split(' ');
    let total = parts.next()?.strip_prefix("tests=").and_then(parse_count)?;
    let passed = parts
        .next()?
        .strip_prefix("passed=")
        .and_then(parse_count)?;
    let failed = parts
        .next()?
        .strip_prefix("failed=")
        .and_then(parse_count)?;
    let skipped = parts
        .next()?
        .strip_prefix("skipped=")
        .and_then(parse_count)?;
    parts
        .next()
        .is_none()
        .then_some((total, passed, failed, skipped))
}

fn parse_count(text: &str) -> Option<u64> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse::<u64>().ok())
        .flatten()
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
            // A program that prints its own results learns which lines end them.
            assert!(
                reason.contains("`1..N` and `# tests=N passed=P failed=F skipped=S`"),
                "{short}: {reason}"
            );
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

    #[test]
    fn holdout_crlf_empty_skipped_overflow_and_trailing_garbage() {
        for valid in [
            "ok 1 - adds\r\n1..1\r\n# tests=1 passed=1 failed=0 skipped=0\r\n",
            "# diag\nok 1 - a\nnot ok 2 - b\nok 3 - c # SKIP\n1..3\n# tests=3 passed=1 failed=1 skipped=1\n",
            "1..0\r\n# tests=0 passed=0 failed=0 skipped=0\r\n",
        ] {
            assert_eq!(missing_plan(valid.as_bytes(), &declared()), None, "{valid:?}");
        }
        assert_eq!(
            missing_plan(b"1..0\n# tests=0 passed=0 failed=0 skipped=0\n", &[]),
            None
        );
        for invalid in [
            // u64::MAX overflow in outcome sum.
            "ok 1 - a\n1..1\n# tests=1 passed=18446744073709551615 failed=1 skipped=0\n",
            // Extra field or extra whitespace on summary.
            "ok 1 - a\n1..1\n# tests=1 passed=1 failed=0 skipped=0 extra=0\n",
            "ok 1 - a\n1..1\n# tests=1  passed=1 failed=0 skipped=0\n",
            // Trailing blank line after epilogue or trailing space on plan.
            "ok 1 - a\n1..1\n# tests=1 passed=1 failed=0 skipped=0\n\n",
            "ok 1 - a\n1..1 \n# tests=1 passed=1 failed=0 skipped=0\n",
            // Signed counts.
            "ok 1 - a\n1..+1\n# tests=1 passed=1 failed=0 skipped=0\n",
            "ok 1 - a\n1..1\n# tests=1 passed=+1 failed=0 skipped=0\n",
            // Valid child TAP followed by truncated parent plan with no summary.
            "ok 1 - child\n1..1\n# tests=1 passed=1 failed=0 skipped=0\nok 1 - p\n1..2\n",
        ] {
            assert!(
                missing_plan(invalid.as_bytes(), &declared()).is_some(),
                "epilogue check accepted invalid holdout stream: {invalid:?}"
            );
        }
    }
}
