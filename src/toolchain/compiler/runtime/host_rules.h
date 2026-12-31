// host_rules.h — the pure decisions behind the host builtins and the checked FFI
// memory [BUILTIN-FILE-RULES] [FFI-CHECKED-MEMORY] [MATH-CODE-C].
//
// The build writes `host_rules_gen.h` from `host_rules.lean` (`make` remakes it
// whenever that file or the generator changes), and `HostRulesProofs.lean` is
// about those definitions. Written by hand here: only the lines that hand a rule
// the platform's own numbers, and `osp_ffi_address_ok`.
#ifndef OSPREY_HOST_RULES_H
#define OSPREY_HOST_RULES_H

#include <errno.h>
#include <stdbool.h>
#include <stdint.h>

// Never inlined: the runtime calls the very function body whose IR
// `host-rules-ir-lean` reads. `used` keeps the compiler from fitting a body to
// what its callers pass, and `static` lets two files include the rules.
#define OSP_HOST_RULE static __attribute__((noinline, used))

#include "host_rules_gen.h"

// Whether errno `err` says the path is not there: absent, or a component is a file.
OSP_HOST_RULE bool osp_path_absent(int64_t err) {
  return osp_path_absent_of(err, ENOENT, ENOTDIR);
}

// What a call that takes a missing path for done reports for errno `err`.
OSP_HOST_RULE int osp_path_failure(int err) {
  return (int)osp_path_failure_of(err, ENOENT, ENOTDIR);
}

// Not generated: it compares unsigned words, and a rules file has one integer type.
OSP_HOST_RULE bool osp_ffi_address_ok(uint64_t base, uint64_t limit) { return base <= limit; }

#endif // OSPREY_HOST_RULES_H
