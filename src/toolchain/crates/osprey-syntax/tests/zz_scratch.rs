//! Scratch probe for the Dart CST frontier (never committed).
use osprey_syntax::{parse_program_with_flavor, Flavor};

#[test]
fn zz_scratch() {
    let Ok(path) = std::env::var("SCRATCH") else {
        return;
    };
    let src = std::fs::read_to_string(&path).unwrap_or_default();
    let parsed = parse_program_with_flavor(&src, Flavor::Dart);
    for e in &parsed.errors {
        println!("ERR {:?} {}", e.position, e.message);
    }
    println!("SCRATCH errors={}", parsed.errors.len());
}
