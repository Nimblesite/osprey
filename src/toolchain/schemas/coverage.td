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
    # Every project by kind (`rust`, `c_runtime`, `editor`, `packages`,
    # `ferroui`, `emitted_ir`), then by name, and the two scores under `scores`.
    projects: Map<String, Map<String, Project>>
}

# One project's gates. Every project states `formal_verification`, or
# `formal_verification_exempt` with the reason heavy verification does not pay off.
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
    # Why heavy formal verification does not pay off for this project.
    #: attr serde(default)
    formal_verification_exempt: Option<String>
}

# A project's formal verification figures, in percent with at most two
# decimals. From 30% up each is held exactly; below it each is reported only.
# The two scores (`projects.scores`) are held exactly whatever they are.
#: derive serde::Deserialize
#: attr serde(deny_unknown_fields)
type FormalVerification {
    # The share of the project's own code that is proven. For a C library: its
    # lines that emitted IR proves for every input. The compiler score is one.
    #: attr serde(default)
    code: Option<Float>
    # The share of the project's emitted IR that is proven. For an example
    # program that is its own IR, which raises no score.
    #: attr serde(default)
    ir: Option<Float>
    # Each proved IR symbol, sorted; present exactly when `ir` is.
    #: attr serde(default)
    ir_proved: Option<List<String>>
}
