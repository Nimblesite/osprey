// The process table's and spawnArgv's pure decisions [BUILTIN-PROCESS-KILL]
// [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-ARGV]
// [BUILTIN-PROCESS-STATUS] [BUILTIN-PROCESS-TREE] [BUILTIN-PROCESS-ORPHANS] [MATH-CODE-C].
//
// Nothing here is written by hand: the build writes `process_rules_gen.h` from
// `process_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `ProcessRulesProofs.lean` proves those definitions.
#ifndef OSPREY_PROCESS_RULES_H
#define OSPREY_PROCESS_RULES_H

#include <stdbool.h>
#include <stdint.h>

// The archive copies each rule into its callers.
#define OSP_PROCESS_RULE static inline __attribute__((always_inline))

#include "process_rules_gen.h"

#endif // OSPREY_PROCESS_RULES_H
