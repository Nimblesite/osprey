# Every project's coverage gates: its test coverage threshold and its formal
# verification figures, one node per project. Implements [COVERAGE-PER-PROJECT]
# and [PROOF-COVERAGE-RATCHET].
#
# `src/toolchain/schemas/coverage.td` is the only definition of these types; the data
# is `coverage-thresholds.json`. `make models` generates
# `src/toolchain/benchmarks/proof/osprey-proof-coverage/src/thresholds_model.rs` from
# it; never edit the Rust. The generator's conventions are listed at the top of
# `src/toolchain/schemas/ast.td`; `#: attr X` above a type puts `#[X]` on the type.
typeDiagram

# The whole file.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type Thresholds {
    # The `AgentPMO` revision the file follows.
    #: attr serde(rename = "_agent_pmo", default)
    agent_pmo: String
    # What the file holds.
    #: attr serde(rename = "_doc", default)
    doc: String
    # Why each gate is what it is, by topic.
    #: attr serde(default)
    policy: Map<String, List<String>>
    # Every project by kind, then by name, and the totals under `scores`. A kind
    # that ends in `_ungated` holds projects that no test coverage gate measures.
    projects: Map<String, Map<String, Project>>
    # What main recorded of the example programs before proofs were signed. No
    # measurement or score reads it [PROOF-COVERAGE-UNSIGNED-RECORD].
    #: attr serde(default)
    unsigned_example_proofs: Option<UnsignedRecord>
}

# An old record, kept unchanged for explanatory value only. Nobody signed the
# proofs behind it, so nothing in it is to be shown as proven.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type UnsignedRecord {
    # What the record is, and what it is not.
    #: attr serde(rename = "_doc")
    doc: String
    # Every example program by name.
    programs: Map<String, UnsignedProgram>
}

# What main recorded of one example program.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type UnsignedProgram {
    # The share of its emitted IR in percent.
    ir: Float
    # The functions, sorted.
    ir_proved: List<String>
}

# One project's gates. Every project states `formal_verification`, also with
# nothing proven.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type Project {
    # Minimum test line coverage in percent; only ever raised.
    #: attr serde(default)
    threshold: Option<Float>
    # Minimum Rust function coverage in percent.
    #: attr serde(default)
    functions: Option<U64>
    # The source language.
    #: attr serde(default)
    language: Option<String>
    # The only platform the project builds on (`darwin`, `wasm32`).
    #: attr serde(default)
    platform: Option<String>
    # The project's formal verification figures.
    #: attr serde(default)
    formal_verification: Option<FormalVerification>
}

# A project's formal verification figures, one for each kind of score it has.
# The tool writes them, never a person. No kind is ever added to another.
#: derive serde::Deserialize Default
#: attr serde(deny_unknown_fields)
type FormalVerification {
    # What is generated from a proven definition.
    #: attr serde(default)
    correct_by_construction: Option<Proven>
    # What a theorem about the IR really emitted proves for every input. An
    # example program's functions raise no total.
    #: attr serde(default)
    ir_to_lean: Option<Proven>
}

# How much of a project is proven, out of all of it.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type Proven {
    # How much is proven.
    proven: U64
    # All of it.
    total: U64
    # `proven / total`, rounded down to two decimals.
    percent: Float
    # What both counts count: lines, functions, features or instructions.
    of: String
    # Each proven function or feature, sorted. A total does not repeat them.
    #: attr serde(default)
    names: Option<List<String>>
}
