//! Programs run for real and compared with a model written here, which works
//! the answers out without the compiler. Each file is one promise of the code
//! generator about numbers, tried on every edge value or on many random programs.
#![cfg(unix)]

#[path = "model_suite/arithmetic.rs"]
mod arithmetic;
#[path = "common/bounded.rs"]
mod bounded;
#[path = "common/bounded_program.rs"]
mod bounded_program;
#[path = "model_suite/dice.rs"]
mod dice;
#[path = "model_suite/fault.rs"]
mod fault;
#[path = "model_suite/first_fault.rs"]
mod first_fault;
#[path = "model_suite/integers.rs"]
mod integers;
#[path = "model_suite/prints.rs"]
mod prints;
