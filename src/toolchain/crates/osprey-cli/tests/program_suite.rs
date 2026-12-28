//! Random programs compared with a model written here, as in `model_suite`:
//! which region answers an exit, and what values the memory managers keep.
#![cfg(unix)]

#[path = "common/bounded.rs"]
mod bounded;
#[path = "common/bounded_program.rs"]
mod bounded_program;
#[path = "model_suite/dice.rs"]
mod dice;
#[path = "model_suite/fault.rs"]
mod fault;
#[path = "program_suite/lists.rs"]
mod lists;
#[path = "program_suite/messages.rs"]
mod messages;
#[path = "model_suite/prints.rs"]
mod prints;
#[path = "program_suite/scope.rs"]
mod scope;
#[path = "program_suite/work.rs"]
mod work;
