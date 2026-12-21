use super::Linkage;
use osprey_debug::DebugSource;

/// The layer that converts an Osprey import to its C ABI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ImportAbi {
    #[default]
    Direct,
    HostAdapted,
}

/// Pointer width and abort-context storage of the generated module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TargetLayout {
    #[default]
    Native,
    Wasm,
    WasmDirect,
}

/// Code generation switches that alter the emitted module without changing
/// Osprey semantics.
#[derive(Debug, Clone, Default)]
pub(crate) struct CodegenOptions {
    /// Source file identity used for LLVM/DWARF debug metadata.
    pub debug_source: Option<DebugSource>,
    /// Record the last arithmetic fault raise site out-of-band in
    /// `@__osprey_last_arith_site` [ARITH-EFFECT-OPS].
    pub arith_trace_file: Option<String>,
    /// Instrument coverable lines with hit counters [TESTING-COVERAGE-CODEGEN].
    pub coverage: bool,
    /// Skip the second whole-program solve of [OPT-LOOP-RECORD-SPLIT] for
    /// interactive browser builds without changing program semantics.
    pub skip_loop_record_split: bool,
    /// Which lowering the GPU combinators use for their kernels
    /// [GPU-KERNEL-EXTRACT].
    pub gpu_kernels: crate::gpu_kernel::GpuKernelMode,
    /// Which functions the module exposes to the linker [CODEGEN-LINKAGE].
    pub linkage: Linkage,
    /// Emit for symbolic execution [SYMEX-CODEGEN]: fatal paths `abort`
    /// instead of `exit`, so the engine reports them as errors.
    pub symbolic: bool,
    pub target_layout: TargetLayout,
    /// Explicit C ABI override for cross-target IR verification tests; `None`
    /// selects [`crate::c_struct::CAbi::host`] from `target_layout`.
    pub c_abi: Option<crate::c_struct::CAbi>,
    /// Preserve the internal import ABI for the native host adapter.
    pub import_abi: ImportAbi,
}
