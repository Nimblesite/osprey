//! The one table of compile targets and every question asked of it.
//! Implements [TARGET-MODEL-TABLE]: no code matches on a target's name.

#[expect(
    unreachable_pub,
    reason = "generated: the model is public where a library crate holds it"
)]
mod model;
mod table;

pub(crate) use model::{Artifact, Emitter, Memory, Platform, Sdk, Step, Target};
use std::sync::LazyLock;

/// Facilities a program may need and a target may lack [TARGET-CAPS].
pub(crate) mod capability {
    pub(crate) const FIBERS: &str = "fibers";
    pub(crate) const HTTP: &str = "http";
    pub(crate) const WEBSOCKET: &str = "websocket";
    pub(crate) const PROCESSES: &str = "processes";
    pub(crate) const TLS_AND_MEDIA: &str = "tls-and-media";
    pub(crate) const TERMINAL: &str = "terminal";
    pub(crate) const DIRECTORIES: &str = "directories";
    pub(crate) const FOREIGN_CALLS: &str = "foreign-calls";
    pub(crate) const ONE_SHOT_CONTINUATIONS: &str = "one-shot-continuations";
    pub(crate) const LINK_DIRECTIVES: &str = "link-directives";
    /// `FerroUI`'s C ABI (`ferro_*` externs) as imports the page supplies [FERROUI-WASM].
    pub(crate) const FERROUI_IMPORTS: &str = "ferroui-imports";
    pub(crate) const ALL: [&str; 11] = [
        FIBERS,
        HTTP,
        WEBSOCKET,
        PROCESSES,
        TLS_AND_MEDIA,
        TERMINAL,
        DIRECTORIES,
        FOREIGN_CALLS,
        ONE_SHOT_CONTINUATIONS,
        LINK_DIRECTIVES,
        FERROUI_IMPORTS,
    ];
}

static TABLE: LazyLock<[Target; table::ROWS]> = LazyLock::new(table::rows);

/// Every row, in the order usage and diagnostics list them.
pub(crate) fn all() -> &'static [Target] {
    &*TABLE
}

/// The row `--target` selects when the flag is absent: the table's first.
pub(crate) fn default() -> &'static Target {
    let [first, ..] = &*TABLE;
    first
}

/// The row `--target=<name>` selects [TARGET-MODEL-NAMES]; internal rows are not offered.
pub(crate) fn find(name: &str) -> Option<&'static Target> {
    offered().find(|target| target.name == name)
}

fn offered() -> impl Iterator<Item = &'static Target> {
    all().iter().filter(|target| !target.internal)
}

/// The offered names joined by `separator`, for usage and diagnostics.
pub(crate) fn names(separator: &str) -> String {
    let names: Vec<&str> = offered().map(|target| target.name.as_str()).collect();
    names.join(separator)
}

impl Memory {
    /// The `--memory` spelling.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Gc => "gc",
            Self::Arc => "arc",
            Self::Ownership => crate::invocation::OWNERSHIP,
        }
    }
}

impl Target {
    pub(crate) fn has(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|have| have == capability)
    }

    /// The backend used when neither the command line nor the manifest names one.
    pub(crate) fn default_memory(&self) -> &'static str {
        self.memory.first().map_or("gc", |memory| memory.name())
    }

    /// The row accepts the `--memory` backend named `memory`.
    pub(crate) fn accepts(&self, memory: &str) -> bool {
        self.memory.iter().any(|backend| backend.name() == memory)
    }

    /// The runtime archive for a memory backend [MEM-BACKENDS].
    pub(crate) fn runtime_archive(&self, memory: &str) -> String {
        crate::linking::runtime_name(&self.runtime, memory)
    }

    /// `--debug` works here: this machine's executables and the Apple archives.
    /// Implements [DEBUGGER-BUILD] [IOS-TARGET-DEBUG].
    pub(crate) fn debuggable(&self) -> bool {
        self.is_executable() || matches!(self.platform.sdk, Sdk::Xcode { .. })
    }

    /// The extension a default output path takes on this machine.
    pub(crate) fn extension(&self) -> &'static str {
        match self.artifact {
            Artifact::Executable => "",
            Artifact::HostArchive => ".a",
            Artifact::WasmModule => ".wasm",
            Artifact::PythonLibrary if cfg!(target_os = "macos") => ".dylib",
            Artifact::PythonLibrary => ".so",
        }
    }

    /// A host application links the output and supplies the executable entry.
    pub(crate) fn is_host_archive(&self) -> bool {
        self.artifact == Artifact::HostArchive
    }

    /// The output is a program this machine's operating system runs.
    pub(crate) fn is_executable(&self) -> bool {
        self.artifact == Artifact::Executable
    }

    pub(crate) fn is_wasm_module(&self) -> bool {
        self.artifact == Artifact::WasmModule
    }

    pub(crate) fn is_python_library(&self) -> bool {
        self.artifact == Artifact::PythonLibrary
    }

    /// A host loads the output: it has no entry of its own and no `--run`.
    pub(crate) fn is_library(&self) -> bool {
        self.is_host_archive() || self.is_python_library()
    }

    /// x86-64 has the caller zero-extend a C `bool`; `AArch64` leaves it to the callee.
    pub(crate) fn zero_extends_bool(&self) -> bool {
        self.platform.arch == "x86_64"
    }
}

/// The usage line's `--target=a|b|c` choice.
pub(crate) fn usage_flag() -> String {
    format!("[--target={}]", names("|"))
}

/// The error for a `--target` value no row has.
pub(crate) fn unknown(name: &str) -> String {
    format!("unknown target '{name}' (available: {})", names(", "))
}

/// A shipped row a test names.
#[cfg(test)]
pub(crate) fn row(name: &str) -> &'static Target {
    find(name).expect("a shipped target")
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
