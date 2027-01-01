//! The C compiler is the judge of the layouts that `osprey-codegen` holds the compiler to
//! ([FFI-STRUCT-VALUE]), on every kind of target that Osprey links C code for.

use super::run_cmd;
use std::fs;
use std::process::Command;

/// The layouts that `osprey-codegen` holds the compiler to, one record per line.
const LAYOUTS: &str = include_str!("../../../osprey-codegen/src/c_struct/c_layouts.txt");

/// A field type of the table in C, and how C reaches each number in it.
fn in_c(field: &str) -> Option<(&str, &[&str])> {
    Some(match field {
        "int8" => ("signed char", &[""]),
        "uint16" => ("unsigned short", &[""]),
        "uint32" => ("unsigned", &[""]),
        "int" => ("long long", &[""]),
        "float32" => ("float", &[""]),
        "float" => ("double", &[""]),
        "bool" => ("_Bool", &[""]),
        "Ptr" => ("void *", &[""]),
        "Pair" => ("struct Pair", &[".a", ".b"]),
        "Deep" => ("struct Deep", &[".a", ".b.a", ".b.b", ".c"]),
        _ => return None,
    })
}

/// The record of one line in C, with everything the line says about it as assertions.
fn asserted(at: usize, line: &str) -> Option<String> {
    let [_, fields, size, align, places] = line.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let known: Option<Vec<_>> = fields.split(',').map(in_c).collect();
    let known: Vec<_> = known?.into_iter().enumerate().collect();
    let member = |(index, (spelled, _)): &(usize, (&str, _))| format!("{spelled} f{index}; ");
    let record = known.iter().map(member).collect::<Vec<_>>().concat();
    let reached = |(index, (_, members)): &(usize, (_, &[&str]))| {
        let numbers = members.iter().map(|member| format!("f{index}{member}"));
        numbers.collect::<Vec<_>>()
    };
    let numbers: Vec<_> = known.iter().flat_map(reached).collect();
    let places: Vec<_> = places
        .split(',')
        .filter_map(|place| place.split_once(':'))
        .collect();
    let whole = format!("struct R{at} {{ {record}}};\n_Static_assert(sizeof(struct R{at}) == {size} && _Alignof(struct R{at}) == {align}, \"{line}\");\n");
    let each = numbers.iter().zip(&places).map(|(number, (offset, bytes))| {
        format!("_Static_assert(__builtin_offsetof(struct R{at}, {number}) == {offset} && sizeof(((struct R{at} *)0)->{number}) == {bytes}, \"{number} of {line}\");\n")
    });
    let claims = std::iter::once(whole).chain(each).collect();
    (numbers.len() == places.len()).then_some(claims)
}

/// Whether Clang lays the records of `table` out as it says on `target`.
fn clang_agrees(table: &str, pointer_bytes: &str, target: &str) -> Result<(), String> {
    let source = table
        .lines()
        .filter(|line| line.starts_with(pointer_bytes))
        .enumerate()
        .map(|(at, line)| asserted(at, line).ok_or_else(|| format!("unreadable layout: {line}")))
        .collect::<Result<String, _>>()?;
    let path =
        std::env::temp_dir().join(format!("osprey-layouts-{}-{target}.c", std::process::id()));
    let nested = "struct Pair { signed char a; unsigned b; };\nstruct Deep { signed char a; struct Pair b; long long c; };\n";
    fs::write(&path, format!("{nested}{source}")).map_err(|err| err.to_string())?;
    let checked = run_cmd(
        Command::new("clang")
            .args(["-std=c11", "-fsyntax-only", "-Werror"])
            .arg(format!("--target={target}"))
            .arg(&path),
    );
    drop(fs::remove_file(&path));
    checked
}

#[test]
fn clang_gives_every_record_the_layout_that_the_compiler_is_held_to() -> Result<(), String> {
    for target in [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "aarch64-apple-macosx",
        "x86_64-pc-windows-msvc",
    ] {
        clang_agrees(LAYOUTS, "8", target)?;
    }
    clang_agrees(LAYOUTS, "4", "wasm32-wasip1")?;
    let padded = LAYOUTS.replacen("8 int8 1 1 0:1", "8 int8 2 1 0:1", 1);
    assert_ne!(padded, LAYOUTS, "one size is off by a byte");
    assert!(clang_agrees(&padded, "8", "x86_64-unknown-linux-gnu").is_err());
    Ok(())
}
