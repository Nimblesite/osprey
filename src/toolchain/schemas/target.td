# A compile target is a row of data. Implements [TARGET-MODEL].
#
# `src/toolchain/schemas/target.td` is the only definition of these types. `make models`
# generates `src/toolchain/crates/osprey-cli/src/target/model.rs` from it; never edit the Rust.
# The rows are in `src/toolchain/crates/osprey-cli/src/target/table.rs` [TARGET-MODEL-TABLE].
# The generator's conventions are listed at the top of `src/toolchain/schemas/ast.td`.
typeDiagram

# What writes the target's output [TARGET-EMIT].
#: derive Eq
union Emitter {
    # LLVM IR, lowered by clang.
    Llvm
    # WebAssembly the compiler writes itself, with no LLVM tool [WASM-TARGET-DIRECT].
    Wasm
}

# What a build of the target leaves on disk.
#: derive Copy Eq
union Artifact {
    # A program the system runs.
    Executable
    # A static archive with a C header, linked into a host application.
    HostArchive
    # One WebAssembly command module.
    WasmModule
    # A shared library a Python interpreter loads.
    PythonLibrary
}

# A tool run after the emitter, in the row's order.
#: derive Eq
union Step {
    Clang
    WasmLd
    Archive
}

# A memory backend [MEM-BACKENDS].
#: derive Copy Eq
union Memory {
    Gc
    Arc
    Ownership
}

# Where the platform's compiler, headers and libraries come from.
#: derive Eq
union Sdk {
    # The machine the compiler runs on.
    Host
    # An Xcode SDK, by the name `xcrun --sdk` takes.
    Xcode {
        name: String
    }
    # The Android NDK.
    Ndk
    # The WASI sysroot.
    Wasi
}

# The system the output runs on.
#: derive Eq
type Platform {
    # The name a diagnostic gives the platform (`iOS`, `Linux`).
    name: String
    # The LLVM triple; empty when the host's own triple is used.
    triple: String
    # The operating system, as Rust's `std::env::consts::OS` spells it.
    os: String
    # The architecture, as `std::env::consts::ARCH` spells it; empty for the host's own.
    arch: String
    pointer_bits: Int
    sdk: Sdk
}

# One row of the target table [TARGET-MODEL-TABLE].
#: derive Eq
type Target {
    # The `--target` value.
    name: String
    platform: Platform
    emitter: Emitter
    artifact: Artifact
    steps: List<Step>
    # The backends the target accepts; the first is its default.
    memory: List<Memory>
    # The facilities the target has [TARGET-CAPS].
    capabilities: List<String>
    # The runtime archive's file name before the memory backend is applied.
    runtime: String
    # A subcommand selects an internal row; `--target` does not offer it [TARGET-MODEL-INTERNAL].
    internal: Bool
}
