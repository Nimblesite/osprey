//! Python-flavor ownership regressions run in every native memory backend.
//! The shared executor requires successful exit, exact output and one clean
//! ARC sentinel. Implements [GC-ARC-PERCEUS].

use super::effect_execution;

#[test]
fn a_captured_record_is_released_each_iteration_and_never_freed_by_an_inlined_body() {
    effect_execution::assert_flavored_output(
        "closure_captures_record",
        "py",
        include_str!("../../../../../osprey/tests/regressions/python/closure_captures_record.py"),
        "13\na 1 1 1 2\nb 3 3 3 6\ne 2 2 2 4\n",
    );
}

/// [FLAVOR-PYTHON-EXPRESSIONS] An escape decoding to a brace is that character:
/// it never pairs with its neighbour. The golden is the output of `CPython`.
#[test]
fn an_escaped_brace_in_an_f_string_stays_one_brace_per_escape() {
    effect_execution::assert_flavored_output(
        "fstring_brace_escapes",
        "py",
        include_str!("../../../../../osprey/tests/regressions/python/fstring_brace_escapes.py"),
        include_str!(
            "../../../../../osprey/tests/regressions/python/fstring_brace_escapes.expectedoutput"
        ),
    );
}

/// [FLAVOR-IR-EQUIV] The Playground's Python sample is the Default showcase's
/// third twin: effects, fibers, unions and tests print the Default golden.
#[test]
fn the_python_mega_showcase_prints_the_default_golden() {
    effect_execution::assert_flavored_output(
        "osprey_mega_showcase",
        "py",
        include_str!("../../../../../osprey/tests/regressions/basics/osprey_mega_showcase.test.py"),
        include_str!(
            "../../../../../osprey/tests/regressions/basics/osprey_mega_showcase.test.osp.expectedoutput"
        ),
    );
}

/// The Playground's install sample: the Python twin prints the Default golden.
#[test]
fn the_python_install_sample_prints_the_default_golden() {
    effect_execution::assert_flavored_output(
        "install",
        "py",
        include_str!("../../../../../osprey/tests/effects/install/install.test.py"),
        include_str!("../../../../../osprey/tests/effects/install/install.test.osp.expectedoutput"),
    );
}

/// [FLAVOR-PYTHON-FUNCTIONS] Keyword arguments run as they are written, and a
/// lambda binds them by name. The golden is the output of `CPython` (#913).
#[test]
fn keyword_arguments_run_as_written_and_bind_by_name() {
    effect_execution::assert_flavored_output(
        "keyword_arguments",
        "py",
        include_str!("../../../../../osprey/tests/regressions/python/keyword_arguments.py"),
        include_str!(
            "../../../../../osprey/tests/regressions/python/keyword_arguments.expectedoutput"
        ),
    );
}
