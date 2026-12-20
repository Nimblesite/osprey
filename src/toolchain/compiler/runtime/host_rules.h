// host_rules.h — the pure decisions behind the host builtins, defined once in
// file_runtime.c for every host. Each is proved on its compiled LLVM IR by
// scripts/proof/host-rules-ir-lean.sh and Osprey's proof kernel
// (src/toolchain/benchmarks/proof/tools/EmittedHostRules.lean). Implements
// [BUILTIN-FILE-RULES].
#ifndef OSPREY_HOST_RULES_H
#define OSPREY_HOST_RULES_H

#include <stdbool.h>
#include <stdint.h>

// The most bytes one secureRandomBytes call draws; a larger ask is refused.
#define OSP_RANDOM_BYTES_MAX 65536

// Whether errno `err` says the path is not there: absent, or a component is a file.
bool osp_path_absent(int64_t err);

// The mode Windows reports for a path, which has no permission bits: a read-only
// file is 0444, anything else 0666, and a directory adds the search bits 0111.
int64_t osp_win_mode_bits(bool readonly, bool directory);

// Whether secureRandomBytes may draw `count` bytes: 0 to OSP_RANDOM_BYTES_MAX.
bool osp_random_count_ok(int64_t count);

// [FFI-CHECKED-MEMORY] Keep the proved LLVM bodies intact at every call site.
#define OSP_PROVED __attribute__((noinline))
OSP_PROVED bool osp_ffi_positive(int64_t size);
OSP_PROVED bool osp_ffi_index_ok(int64_t index, int64_t count);
OSP_PROVED bool osp_ffi_span_ok(int64_t count, int64_t capacity);
OSP_PROVED bool osp_ffi_address_ok(uint64_t base, uint64_t limit);

#endif // OSPREY_HOST_RULES_H
