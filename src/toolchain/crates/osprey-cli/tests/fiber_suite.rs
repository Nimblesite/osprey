//! Consolidated `fiber_suite` integration tests for osprey-cli.

#[cfg(unix)]
#[path = "common/bounded.rs"]
mod bounded;
#[cfg(unix)]
#[path = "common/bounded_program.rs"]
mod bounded_program;
#[path = "common/repo_root.rs"]
mod repo_root;
#[cfg(unix)]
#[path = "../../testkit.rs"]
mod testkit;

#[cfg(unix)]
#[path = "fiber_suite/accepted_recursion_ends.rs"]
mod accepted_recursion_ends;
#[cfg(unix)]
#[path = "fiber_suite/children_die_with_parent.rs"]
mod children_die_with_parent;
#[cfg(unix)]
#[path = "fiber_suite/fiber_gc_memory.rs"]
mod fiber_gc_memory;
#[path = "fiber_suite/fiber_result_arc.rs"]
mod fiber_result_arc;
#[cfg(unix)]
#[path = "fiber_suite/group_kill.rs"]
mod group_kill;
#[cfg(unix)]
#[path = "fiber_suite/integer_walks.rs"]
mod integer_walks;
#[cfg(unix)]
#[path = "fiber_suite/run_parent_death.rs"]
mod run_parent_death;
#[cfg(unix)]
#[path = "fiber_suite/structural_descents.rs"]
mod structural_descents;
